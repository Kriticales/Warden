//! Cliente HTTP contra um servidor simulado (`wiremock`): User-Agent, 429, novas tentativas,
//! limitador por servidor, redirecionamentos, erros e cancelamento. As esperas passam pelo
//! `ManualTimer`, que anota quanto o cliente esperou sem dormir de verdade.

// Nos auxiliares dos testes, `unwrap`, `expect` e `panic!` são a forma idiomática de falhar
// (o `clippy.toml` só os libera dentro das funções `#[test]`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use warden_core::{CancellationToken, CoreErrorCode, DomainCode, DomainError, NoProgress};
use warden_http::{
    DownloadRequest, Error, HeaderName, HostPolicy, HttpClient, HttpConfig, HttpErrorCode,
    ManualTimer, Url, nonzero,
};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

fn client_with(config: HttpConfig) -> (HttpClient, ManualTimer) {
    let timer = ManualTimer::new();
    let client = HttpClient::with_timer(config, Arc::new(timer.clone())).unwrap();
    (client, timer)
}

fn client() -> (HttpClient, ManualTimer) {
    client_with(HttpConfig::for_version("9.9.9"))
}

fn url(server: &MockServer, rest: &str) -> Url {
    Url::parse(&format!("{}{rest}", server.uri())).unwrap()
}

#[tokio::test]
async fn manda_o_user_agent_do_warden() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ua"))
        .and(header(
            "user-agent",
            "Kriticales/Warden/9.9.9 (+https://github.com/Kriticales/Warden)",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
        .expect(1)
        .mount(&server)
        .await;
    let (client, _) = client();
    let body = client.get(url(&server, "/ua")).bytes().await.unwrap();
    assert_eq!(body, b"ok");
}

/// CA-1 da P1-03: 429 com `X-Ratelimit-Reset` é respeitado.
#[tokio::test]
async fn p1_03_ca1_429_com_x_ratelimit_reset_e_respeitado() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/projeto"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("x-ratelimit-limit", "300")
                .insert_header("x-ratelimit-remaining", "0")
                .insert_header("x-ratelimit-reset", "17")
                .set_body_json(json!({
                    "error": "ratelimit_error",
                    "description": "You are being rate-limited. Please wait 17000 milliseconds. 0/300 remaining."
                })),
        )
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/projeto"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "AANobbMI"})))
        .expect(1)
        .mount(&server)
        .await;
    let (client, timer) = client();
    let value: serde_json::Value = client.get(url(&server, "/projeto")).json().await.unwrap();
    assert_eq!(value["id"], "AANobbMI");
    // O cliente esperou exatamente o que o servidor mandou antes de repetir.
    assert_eq!(timer.sleeps(), vec![Duration::from_secs(17)]);

    // O bloqueio vale para o servidor inteiro: outra requisição logo depois não espera de novo
    // (a janela já passou no relógio), e nada foi pedido durante a espera.
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
}

#[tokio::test]
async fn retry_after_vale_mais_que_o_reset_menor() {
    let server = MockServer::start().await;
    Mock::given(path("/x"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "30")
                .insert_header("x-ratelimit-reset", "4"),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(path("/x"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let (client, timer) = client();
    client.get(url(&server, "/x")).send().await.unwrap();
    assert_eq!(timer.sleeps(), vec![Duration::from_secs(30)]);
}

#[tokio::test]
async fn espera_longa_demais_vira_erro_sem_repetir() {
    let server = MockServer::start().await;
    Mock::given(path("/x"))
        .respond_with(ResponseTemplate::new(429).insert_header("x-ratelimit-reset", "3600"))
        .expect(1)
        .mount(&server)
        .await;
    let (client, timer) = client();
    let error = client.get(url(&server, "/x")).send().await.unwrap_err();
    assert!(
        matches!(&error, Error::RateLimited { wait: Some(w), .. } if *w == Duration::from_secs(3600)),
        "{error}"
    );
    assert_eq!(error.code(), DomainCode::Domain(HttpErrorCode::RateLimited));
    assert_eq!(error.params()["seconds"], "3600");
    assert!(error.retryable());
    assert!(timer.sleeps().is_empty());
}

#[tokio::test]
async fn post_que_nao_e_consulta_nao_repete() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).insert_header("x-ratelimit-reset", "2"))
        .expect(1)
        .mount(&server)
        .await;
    let (client, _) = client();
    let error = client
        .post_json(url(&server, "/escrita"), &json!({"a": 1}))
        .unwrap()
        .send()
        .await
        .unwrap_err();
    assert!(matches!(error, Error::RateLimited { .. }), "{error}");
}

#[tokio::test]
async fn sem_conferir_o_codigo_devolve_429_e_503_com_o_corpo_sem_repetir() {
    // A IA (D-04) lê o corpo do 429 do Gemini (por minuto ou por dia) e faz as próprias novas
    // tentativas, com a espera na tela.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/limite"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("retry-after", "2")
                .set_body_json(json!({"error": {"code": 429}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/ocupado"))
        .respond_with(ResponseTemplate::new(503).set_body_string("ocupado"))
        .expect(1)
        .mount(&server)
        .await;
    let (client, timer) = client();
    for (rota, status, corpo) in [
        ("/limite", 429, r#"{"error":{"code":429}}"#),
        ("/ocupado", 503, "ocupado"),
    ] {
        let response = client
            .post_json(url(&server, rota), &json!({"a": 1}))
            .unwrap()
            .idempotent(true)
            .send_unchecked()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status);
        assert_eq!(
            response.bytes_limited(1024).await.unwrap(),
            corpo.as_bytes()
        );
    }
    assert!(timer.sleeps().is_empty());
}

#[tokio::test]
async fn post_de_consulta_repete_e_manda_o_corpo_de_novo() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(header("content-type", "application/json"))
        .respond_with(|request: &Request| {
            ResponseTemplate::new(200).set_body_bytes(request.body.clone())
        })
        .mount(&server)
        .await;
    let (client, timer) = client();
    let echoed: serde_json::Value = client
        .post_json(url(&server, "/consulta"), &json!({"hashes": ["a"]}))
        .unwrap()
        .idempotent(true)
        .json()
        .await
        .unwrap();
    assert_eq!(echoed, json!({"hashes": ["a"]}));
    assert_eq!(timer.sleeps(), vec![Duration::from_millis(500)]);
}

#[tokio::test]
async fn erro_5xx_repete_tres_vezes_com_espera_exponencial() {
    let server = MockServer::start().await;
    Mock::given(path("/x"))
        .respond_with(ResponseTemplate::new(502))
        .expect(4)
        .mount(&server)
        .await;
    let (client, timer) = client();
    let error = client.get(url(&server, "/x")).send().await.unwrap_err();
    assert!(
        matches!(error, Error::ServerError { status: 502, .. }),
        "{error}"
    );
    assert_eq!(
        timer.sleeps(),
        vec![
            Duration::from_millis(500),
            Duration::from_secs(1),
            Duration::from_secs(2)
        ]
    );
}

#[tokio::test]
async fn erro_5xx_que_passa_na_segunda() {
    let server = MockServer::start().await;
    Mock::given(path("/x"))
        .respond_with(ResponseTemplate::new(500).insert_header("retry-after", "3"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(path("/x"))
        .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
        .mount(&server)
        .await;
    let (client, timer) = client();
    assert_eq!(client.get(url(&server, "/x")).bytes().await.unwrap(), b"ok");
    // O `Retry-After` do 5xx substitui a espera exponencial.
    assert_eq!(timer.sleeps(), vec![Duration::from_secs(3)]);
}

#[tokio::test]
async fn limitador_por_servidor_espaca_as_requisicoes() {
    let server = MockServer::start().await;
    Mock::given(path("/x"))
        .respond_with(ResponseTemplate::new(200))
        .expect(4)
        .mount(&server)
        .await;
    let config = HttpConfig::for_version("1")
        .with_host("127.0.0.1", HostPolicy::rate(nonzero(30), nonzero(1)));
    let (client, timer) = client_with(config);
    for _ in 0..4 {
        client.get(url(&server, "/x")).send().await.unwrap();
    }
    // 30 por minuto, sem rajada: uma a cada 2 s depois da primeira.
    assert_eq!(timer.total_slept(), Duration::from_secs(6));
}

#[tokio::test]
async fn janela_esgotada_bloqueia_a_proxima_requisicao() {
    let server = MockServer::start().await;
    Mock::given(path("/x"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-ratelimit-remaining", "0")
                .insert_header("x-ratelimit-reset", "9"),
        )
        .expect(2)
        .mount(&server)
        .await;
    let (client, timer) = client();
    client.get(url(&server, "/x")).send().await.unwrap();
    assert!(timer.sleeps().is_empty());
    client.get(url(&server, "/x")).send().await.unwrap();
    assert_eq!(timer.sleeps(), vec![Duration::from_secs(9)]);
}

#[tokio::test]
async fn falha_de_conexao_repete_e_vira_rede_indisponivel() {
    // Porta fechada: reservada e solta antes do pedido (o `MockServer` não serve: o wiremock
    // reaproveita servidores e a porta continuaria aberta).
    let address = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    // Uma nova tentativa só: no Windows, cada conexão recusada leva cerca de 2 s.
    let mut config = HttpConfig::for_version("1");
    config.max_retries = 1;
    let (client, timer) = client_with(config);
    let error = client
        .get(Url::parse(&format!("{address}/x")).unwrap())
        .send()
        .await
        .unwrap_err();
    assert_eq!(
        error.code(),
        DomainCode::Core(CoreErrorCode::NetworkUnavailable),
        "{error}"
    );
    assert!(error.retryable());
    assert_eq!(timer.sleeps(), vec![Duration::from_millis(500)]);
}

#[tokio::test]
async fn codigos_de_erro_e_corpo_nos_detalhes() {
    let server = MockServer::start().await;
    Mock::given(path("/nao-existe"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    Mock::given(path("/sumiu"))
        .respond_with(ResponseTemplate::new(410))
        .mount(&server)
        .await;
    Mock::given(path("/ruim"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_string(r#"{"error":"invalid_input","description":"facets"}"#),
        )
        .mount(&server)
        .await;
    Mock::given(path("/json"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>"))
        .mount(&server)
        .await;
    Mock::given(path("/grande"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b'a'; 2048]))
        .mount(&server)
        .await;
    let (client, timer) = client();

    let error = client
        .get(url(&server, "/nao-existe"))
        .send()
        .await
        .unwrap_err();
    assert!(
        matches!(error, Error::NotFound { status: 404, .. }),
        "{error}"
    );
    assert_eq!(error.params()["host"], "127.0.0.1");
    let error = client.get(url(&server, "/sumiu")).send().await.unwrap_err();
    assert_eq!(error.code(), DomainCode::Domain(HttpErrorCode::NotFound));

    let error = client.get(url(&server, "/ruim")).send().await.unwrap_err();
    assert!(
        matches!(error, Error::UnexpectedStatus { status: 400, .. }),
        "{error}"
    );
    assert!(error.detail().unwrap().contains("invalid_input"));
    assert!(!error.retryable());

    let error = client
        .get(url(&server, "/json"))
        .json::<serde_json::Value>()
        .await
        .unwrap_err();
    assert_eq!(
        error.code(),
        DomainCode::Domain(HttpErrorCode::InvalidResponse)
    );

    let error = client
        .get(url(&server, "/grande"))
        .max_body(1024)
        .bytes()
        .await
        .unwrap_err();
    assert_eq!(
        error.code(),
        DomainCode::Domain(HttpErrorCode::ResponseTooLarge)
    );
    // Nenhum desses erros é repetido.
    assert!(timer.sleeps().is_empty());
}

#[tokio::test]
async fn redirecionamento_seguido_e_chave_so_para_o_mesmo_site() {
    let origin = MockServer::start().await;
    let other = MockServer::start().await;
    // `localhost` é outro site para o Warden (o original é o IP 127.0.0.1).
    let other_url = other.uri().replace("127.0.0.1", "localhost");
    Mock::given(path("/mesmo"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/final"))
        .mount(&origin)
        .await;
    Mock::given(path("/final"))
        .respond_with(ResponseTemplate::new(200).set_body_string("final"))
        .mount(&origin)
        .await;
    Mock::given(path("/fora"))
        .respond_with(
            ResponseTemplate::new(301).insert_header("location", format!("{other_url}/destino")),
        )
        .mount(&origin)
        .await;
    Mock::given(path("/destino"))
        .respond_with(ResponseTemplate::new(200).set_body_string("destino"))
        .mount(&other)
        .await;
    let (client, _) = client();
    let key = secrecy::SecretString::from("$2a$10$chave-de-teste");
    let api_key = HeaderName::from_static("x-api-key");

    let response = client
        .get(url(&origin, "/mesmo"))
        .secret_header(api_key.clone(), &key)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert!(response.final_url().path().ends_with("/final"));
    let requests = origin.received_requests().await.unwrap();
    assert!(requests.iter().all(|r| r.headers.contains_key("x-api-key")));

    let body = client
        .get(url(&origin, "/fora"))
        .secret_header(api_key, &key)
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(body, b"destino");
    let requests = other.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(!requests[0].headers.contains_key("x-api-key"));
}

#[tokio::test]
async fn redirecionamentos_demais() {
    let server = MockServer::start().await;
    Mock::given(path("/laco"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/laco"))
        .mount(&server)
        .await;
    let (client, _) = client();
    let error = client.get(url(&server, "/laco")).send().await.unwrap_err();
    assert_eq!(
        error.code(),
        DomainCode::Domain(HttpErrorCode::TooManyRedirects)
    );
    // 1 pedido + 10 redirecionamentos.
    assert_eq!(server.received_requests().await.unwrap().len(), 11);
}

#[tokio::test]
async fn redirecionamento_para_outro_esquema_e_recusado() {
    let server = MockServer::start().await;
    Mock::given(path("/x"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "file:///C:/Windows"))
        .mount(&server)
        .await;
    let (client, _) = client();
    let error = client.get(url(&server, "/x")).send().await.unwrap_err();
    assert_eq!(error.code(), DomainCode::Domain(HttpErrorCode::InvalidUrl));
}

#[tokio::test]
async fn resolve_redirecionamento_com_head_e_sem_range() {
    let server = MockServer::start().await;
    Mock::given(method("HEAD"))
        .and(path("/edge/a.jar"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/media/a.jar"))
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(path("/media/a.jar"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    Mock::given(method("HEAD"))
        .and(path("/sem-head"))
        .respond_with(ResponseTemplate::new(405))
        .mount(&server)
        .await;
    let (client, _) = client();
    let mut headers = warden_http::HeaderMap::new();
    headers.insert("range", "bytes=10-".parse().unwrap());
    let resolved = client
        .resolve_redirects(url(&server, "/edge/a.jar"), &headers, None)
        .await
        .unwrap();
    assert_eq!(resolved.path(), "/media/a.jar");
    let requests = server.received_requests().await.unwrap();
    assert!(requests.iter().all(|r| !r.headers.contains_key("range")));
    let same = client
        .resolve_redirects(url(&server, "/sem-head"), &headers, None)
        .await
        .unwrap();
    assert_eq!(same.path(), "/sem-head");
}

#[tokio::test]
async fn cancelamento_interrompe_a_espera_e_a_requisicao() {
    let server = MockServer::start().await;
    Mock::given(path("/lento"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(30)))
        .mount(&server)
        .await;
    let (client, _) = client();
    let cancel = CancellationToken::new();
    let request = client.get(url(&server, "/lento")).cancel(&cancel);
    let task = tokio::spawn(request.send());
    cancel.cancel();
    let error = task.await.unwrap().unwrap_err();
    assert_eq!(error.code(), DomainCode::Core(CoreErrorCode::Cancelled));
    assert_eq!(error.detail(), None);
}

#[tokio::test]
async fn tempo_esgotado_vira_timeout() {
    let server = MockServer::start().await;
    Mock::given(path("/lento"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(5)))
        .mount(&server)
        .await;
    let mut config = HttpConfig::for_version("1");
    config.request_timeout = Duration::from_millis(200);
    config.max_retries = 0;
    let (client, _) = client_with(config);
    let error = client.get(url(&server, "/lento")).send().await.unwrap_err();
    assert_eq!(
        error.code(),
        DomainCode::Core(CoreErrorCode::Timeout),
        "{error}"
    );
}

#[tokio::test]
async fn post_binario_manda_o_corpo_e_o_tipo_e_nao_repete() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/git-receive-pack"))
        .and(header(
            "content-type",
            "application/x-git-receive-pack-request",
        ))
        .respond_with(|request: &Request| {
            ResponseTemplate::new(200).set_body_bytes(request.body.clone())
        })
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/falha"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&server)
        .await;
    let (client, timer) = client();
    let body = client
        .post_bytes(
            url(&server, "/git-receive-pack"),
            "application/x-git-receive-pack-request",
            b"0000PACK\x00\x01".to_vec(),
        )
        .total_timeout(Some(Duration::from_secs(600)))
        .bytes()
        .await
        .unwrap();
    assert_eq!(body, b"0000PACK\x00\x01");
    let error = client
        .post_bytes(url(&server, "/falha"), "application/octet-stream", vec![1])
        .total_timeout(None)
        .send()
        .await
        .unwrap_err();
    assert!(matches!(error, Error::ServerError { .. }), "{error}");
    assert!(timer.sleeps().is_empty(), "envio não é repetido sozinho");
}

/// Servidor HTTP mínimo: a n-ésima conexão recebe a n-ésima resposta crua (a última se repete)
/// e é fechada em seguida, mesmo com o corpo pela metade; com `hold`, fica aberta e parada.
/// Devolve o endereço e o contador de pedidos.
async fn scripted_server(responses: Vec<Vec<u8>>, hold: bool) -> (Url, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&requests);
    tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut raw = Vec::new();
            let mut buffer = [0_u8; 1024];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                let read = socket.read(&mut buffer).await.unwrap();
                if read == 0 {
                    break;
                }
                raw.extend_from_slice(&buffer[..read]);
            }
            let index = counter.fetch_add(1, Ordering::SeqCst);
            let response = &responses[index.min(responses.len() - 1)];
            socket.write_all(response).await.unwrap();
            socket.flush().await.unwrap();
            if hold {
                open.push(socket);
            }
        }
    });
    let url = Url::parse(&format!("http://{address}/x")).unwrap();
    (url, requests)
}

/// Resposta 200 que anuncia `announced` bytes e manda só os `sent` primeiros de `body`.
fn raw_ok(body: &[u8], announced: usize, sent: usize) -> Vec<u8> {
    let mut raw =
        format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {announced}\r\n\r\n")
            .into_bytes();
    raw.extend_from_slice(&body[..sent]);
    raw
}

/// http-catalog-1: a queda no meio do corpo é repetida como a queda na conexão.
#[tokio::test]
async fn conexao_que_cai_no_meio_do_corpo_e_repetida() {
    let body = format!("[{:>998}]", 7).into_bytes();
    let script = vec![raw_ok(&body, 1000, 300), raw_ok(&body, 1000, 1000)];
    // Uma vaga só: se a resposta cortada a segurasse, a nova tentativa nunca sairia.
    let config = HttpConfig::for_version("1").with_host("127.0.0.1", HostPolicy::concurrency(1));

    let (link, requests) = scripted_server(script.clone(), false).await;
    let (client, timer) = client_with(config.clone());
    assert_eq!(client.get(link).bytes().await.unwrap(), body);
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    assert_eq!(timer.sleeps(), vec![Duration::from_millis(500)]);

    let (link, requests) = scripted_server(script, false).await;
    let (client, _) = client_with(config);
    let value: serde_json::Value = client.get(link).json().await.unwrap();
    assert_eq!(value, json!([7]));
    assert_eq!(requests.load(Ordering::SeqCst), 2);
}

/// O limite de 3 novas tentativas vale para a requisição toda: 5xx e corpo cortado somam.
#[tokio::test]
async fn corpo_cortado_e_5xx_dividem_o_mesmo_contador_de_tentativas() {
    let cut = raw_ok(&[b'a'; 1000], 1000, 300);
    let unavailable =
        b"HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
            .to_vec();
    for script in [
        vec![cut.clone()],
        vec![unavailable.clone(), cut.clone(), unavailable, cut],
    ] {
        let (link, requests) = scripted_server(script, false).await;
        let (client, timer) = client();
        let error = client.get(link).bytes().await.unwrap_err();
        assert!(matches!(error, Error::Network { .. }), "{error}");
        assert_eq!(requests.load(Ordering::SeqCst), 4);
        assert_eq!(
            timer.sleeps(),
            vec![
                Duration::from_millis(500),
                Duration::from_secs(1),
                Duration::from_secs(2)
            ]
        );
    }
}

#[tokio::test]
async fn corpo_cortado_de_post_nao_idempotente_nao_e_repetido() {
    let (link, requests) = scripted_server(vec![raw_ok(&[b'a'; 1000], 1000, 300)], false).await;
    let (client, timer) = client();
    let error = client
        .post_json(link, &json!({}))
        .unwrap()
        .bytes()
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Network { .. }), "{error}");
    assert_eq!(requests.load(Ordering::SeqCst), 1);
    assert!(timer.sleeps().is_empty());
}

/// Cada tentativa pode gastar o tempo total inteiro: numa conexão lenta demais, repetir três
/// vezes só atrasaria o erro.
#[tokio::test]
async fn tempo_esgotado_no_corpo_e_repetido_uma_vez_so() {
    let (link, requests) = scripted_server(vec![raw_ok(&[b'a'; 1000], 1000, 300)], true).await;
    let mut config = HttpConfig::for_version("1");
    // Vale também para a conexão e os cabeçalhos: a folga é para máquina carregada.
    config.request_timeout = Duration::from_secs(3);
    let (client, timer) = client_with(config);
    let error = client.get(link).bytes().await.unwrap_err();
    assert!(matches!(error, Error::Timeout { .. }), "{error}");
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    assert_eq!(timer.sleeps(), vec![Duration::from_millis(500)]);
}

/// O estado de cada operação vai embutido no de quem a espera, até o comando do app; o clippy
/// (`large_futures`) recusa os que passam de 16 KB. O que é grande fica no heap, aqui na origem.
#[test]
fn leitura_e_download_ocupam_pouco_no_estado_de_quem_espera() {
    const LIMIT: usize = 1024;
    let (client, _) = client();
    let link = Url::parse("https://exemplo.invalid/a.jar").unwrap();
    let download = DownloadRequest::new(link.clone(), "a.jar");
    let sizes = [
        ("bytes", size_of_val(&client.get(link.clone()).bytes())),
        (
            "json",
            size_of_val(&client.get(link).json::<serde_json::Value>()),
        ),
        (
            "download",
            size_of_val(&client.download(&download, &NoProgress, None)),
        ),
    ];
    assert!(sizes.iter().all(|(_, size)| *size <= LIMIT), "{sizes:?}");
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// Servidor que só responde a quem aceita gzip, com `body` como corpo já comprimido.
async fn gzip_server(body: Vec<u8>) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(path("/x"))
        .and(header("accept-encoding", "gzip"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-encoding", "gzip")
                .set_body_bytes(body),
        )
        .mount(&server)
        .await;
    server
}

/// http-catalog-2: as consultas pedem gzip e leem a resposta comprimida.
#[tokio::test]
async fn consultas_pedem_gzip_e_descomprimem_a_resposta() {
    let value = json!({"versoes": vec!["1.21.1"; 5000]});
    let plain = serde_json::to_vec(&value).unwrap();
    let server = gzip_server(gzip(&plain)).await;
    let (client, _) = client();
    let read: serde_json::Value = client.get(url(&server, "/x")).json().await.unwrap();
    assert_eq!(read, value);
    assert_eq!(client.get(url(&server, "/x")).bytes().await.unwrap(), plain);
}

#[tokio::test]
async fn limite_do_corpo_vale_para_os_bytes_descomprimidos() {
    // 1 MB de zeros cabe em cerca de 1 KB comprimido.
    let bomb = gzip(&vec![0_u8; 1_000_000]);
    assert!(bomb.len() < 2048);
    let server = gzip_server(bomb).await;
    let (client, timer) = client();
    let request = client.get(url(&server, "/x"));
    let error = request.max_body(999_999).bytes().await.unwrap_err();
    assert!(
        matches!(error, Error::ResponseTooLarge { limit: 999_999, .. }),
        "{error}"
    );
    assert!(timer.sleeps().is_empty());
    let request = client.get(url(&server, "/x"));
    let body = request.max_body(1_000_000).bytes().await.unwrap();
    assert_eq!(body.len(), 1_000_000);

    // Conteúdo pequeno cresce ao ser comprimido: o tamanho comprimido não conta.
    let small = gzip(b"abc");
    assert!(small.len() > 3);
    let server = gzip_server(small).await;
    let request = client.get(url(&server, "/x"));
    assert_eq!(request.max_body(3).bytes().await.unwrap(), b"abc");
}

#[tokio::test]
async fn gzip_estragado_e_resposta_invalida_e_nao_se_repete() {
    let whole = gzip(&b"conteudo ".repeat(100));
    let truncated = whole[..whole.len() - 4].to_vec();
    let mut bad_crc = whole.clone();
    let crc = bad_crc.len() - 8;
    bad_crc[crc] ^= 0xff;
    for body in [b"nao e gzip".to_vec(), truncated, bad_crc] {
        let server = gzip_server(body).await;
        let (client, timer) = client();
        let error = client.get(url(&server, "/x")).bytes().await.unwrap_err();
        assert!(matches!(error, Error::InvalidResponse { .. }), "{error}");
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
        assert!(timer.sleeps().is_empty());
    }
    // Corpo vazio marcado como gzip (resposta sem conteúdo) é só um corpo vazio.
    let server = gzip_server(Vec::new()).await;
    let (client, _) = client();
    assert!(
        client
            .get(url(&server, "/x"))
            .bytes()
            .await
            .unwrap()
            .is_empty()
    );
}

/// O começo do corpo de erro vai para "Detalhes técnicos": comprimido, seria ilegível.
#[tokio::test]
async fn corpo_de_erro_comprimido_aparece_legivel() {
    // O segundo passa do trecho lido mesmo comprimido: o gzip chega cortado.
    let long: String = (0..20_000)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(gzip(long.as_bytes()).len() > 10_000);
    for text in ["facets inválidos", &long] {
        let server = MockServer::start().await;
        Mock::given(path("/x"))
            .respond_with(
                ResponseTemplate::new(400)
                    .insert_header("content-encoding", "gzip")
                    .set_body_bytes(gzip(text.as_bytes())),
            )
            .mount(&server)
            .await;
        let (client, _) = client();
        let error = client.get(url(&server, "/x")).bytes().await.unwrap_err();
        let Error::UnexpectedStatus {
            body: Some(body), ..
        } = error
        else {
            panic!("{error}");
        };
        assert!(!body.is_empty() && text.starts_with(&body), "{body}");
    }
}

/// Quem lê a resposta crua (`send`), pede um pedaço (`Range`) ou escolhe a codificação recebe
/// os bytes como o servidor mandou.
#[tokio::test]
async fn gzip_so_e_pedido_quando_o_warden_descomprime() {
    let server = MockServer::start().await;
    Mock::given(path("/x"))
        .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
        .mount(&server)
        .await;
    let (client, _) = client();
    client.get(url(&server, "/x")).send().await.unwrap();
    client
        .get(url(&server, "/x"))
        .header(
            HeaderName::from_static("range"),
            "bytes=0-1".parse().unwrap(),
        )
        .bytes()
        .await
        .unwrap();
    for request in server.received_requests().await.unwrap() {
        assert!(!request.headers.contains_key("accept-encoding"));
    }

    let compressed = gzip(b"cru");
    let server = gzip_server(compressed.clone()).await;
    let body = client
        .get(url(&server, "/x"))
        .header(
            HeaderName::from_static("accept-encoding"),
            "gzip".parse().unwrap(),
        )
        .bytes()
        .await
        .unwrap();
    assert_eq!(body, compressed);
}
