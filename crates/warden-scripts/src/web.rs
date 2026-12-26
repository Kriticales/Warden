//! Cliente do servidor web local do KubeJS 7 (ARCHITECTURE §10.2; R5B §3.4).
//!
//! Com o KubeJS 7 e o jogo aberto, o KubeJS escuta em `127.0.0.1`, na porta de
//! `kubejs/config/web_server.json` (61423 por padrão, ou uma das 9 seguintes se ela estiver
//! ocupada). As rotas de recarga e de erros pedem `Authorization: Bearer <token>`, com o token do
//! mesmo arquivo (`auth`), gerado pelo jogo na primeira execução.
//!
//! **O token é segredo** (ADR-0037): é lido aqui, na hora, do arquivo **da instância de teste**,
//! fica num [`SecretString`], vai só no cabeçalho marcado como sensível e só para `127.0.0.1`,
//! e nunca sai desta crate (nada o devolve à interface, nenhum registro o escreve, nenhum erro o
//! carrega). Antes de mandar o token, o cliente confere que quem responde na porta é o KubeJS
//! (a página inicial começa com "KubeJS Local Web Server").

use std::fmt;
use std::path::Path;
use std::time::Duration;

use futures_util::{StreamExt as _, stream};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use warden_http::{HeaderName, HostPolicy, HttpClient, HttpConfig, Url};

use crate::detect::KubejsScriptType;
use crate::error::{Error, Result};
use crate::ids::IdGroup;
use crate::problems::{ProblemLevel, ScriptProblem};

/// Arquivo da configuração, relativo à pasta do jogo.
pub const WEB_SERVER_FILE: &str = "kubejs/config/web_server.json";
/// Porta padrão do KubeJS.
pub const DEFAULT_PORT: u16 = 61_423;
/// Portas tentadas a partir da configurada (o KubeJS tenta até `porta + 9`).
pub const PORT_ATTEMPTS: u16 = 10;
/// Tempo para uma porta mostrar a página inicial do KubeJS. Só uma porta que aceita a conexão e
/// fica calada gasta tudo isso; a fechada para no limite de conexão.
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
/// Origem dos IDs que vêm do jogo aberto (a interface mostra o nome traduzido).
pub const LIVE_SOURCE: &str = "kubejs-web";
/// Começo da página inicial do servidor do KubeJS.
const HOMEPAGE_PREFIX: &str = "KubeJS Local Web Server";

/// A configuração do servidor web lida da instância. O `Debug` não mostra o token.
pub struct WebServerConfig {
    /// Porta configurada.
    pub port: u16,
    token: SecretString,
}

impl fmt::Debug for WebServerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebServerConfig")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl WebServerConfig {
    /// Configuração com o token dado (testes e servidor simulado).
    #[must_use]
    pub fn new(port: u16, token: SecretString) -> Self {
        Self { port, token }
    }
}

#[derive(Deserialize)]
struct RawConfig {
    enabled: Option<bool>,
    port: Option<u16>,
    auth: Option<String>,
}

/// Lê `kubejs/config/web_server.json` da pasta do jogo. `None` se o arquivo não existe, não é
/// JSON, o servidor está desligado (`enabled = false`) ou não há token.
#[must_use]
pub fn read_web_server_config(game_dir: &Path) -> Option<WebServerConfig> {
    let path = warden_core::resolve_inside(game_dir, WEB_SERVER_FILE).ok()?;
    let bytes = std::fs::read(path).ok()?;
    let raw: RawConfig = serde_json::from_slice(&bytes).ok()?;
    if raw.enabled == Some(false) {
        return None;
    }
    let token = raw.auth.filter(|auth| !auth.trim().is_empty())?;
    Some(WebServerConfig {
        port: raw.port.filter(|&port| port > 0).unwrap_or(DEFAULT_PORT),
        token: SecretString::from(token),
    })
}

/// Cliente do servidor web do KubeJS numa instância.
pub struct KubejsWeb {
    http: HttpClient,
    config: WebServerConfig,
    probe_timeout: Duration,
}

impl fmt::Debug for KubejsWeb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KubejsWeb")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

/// Uma linha do console do KubeJS (`ConsoleLine.toJson`).
#[derive(Deserialize)]
struct ConsoleLineJson {
    #[serde(default)]
    message: String,
    #[serde(default)]
    script_source_lines: Vec<SourceLineJson>,
}

#[derive(Deserialize)]
struct SourceLineJson {
    #[serde(default)]
    source: String,
    #[serde(default)]
    line: u32,
}

impl KubejsWeb {
    /// Cliente com tempos curtos (o servidor é local) e sem novas tentativas.
    ///
    /// # Errors
    ///
    /// [`Error::Internal`] se o cliente HTTP não pôde ser montado.
    pub fn new(config: WebServerConfig, version: &str) -> Result<Self> {
        let mut http = HttpConfig::for_version(version);
        // O Windows pode insistir na porta fechada até o limite, em vez de recusar na hora.
        http.connect_timeout = Duration::from_millis(300);
        http.request_timeout = Duration::from_secs(10);
        http.read_timeout = Duration::from_secs(10);
        http.max_retries = 0;
        http.max_body_bytes = 16 * 1024 * 1024;
        // A sondagem usa todas as portas ao mesmo tempo; com menos vagas, as últimas esperariam.
        http.default_host = HostPolicy::concurrency(usize::from(PORT_ATTEMPTS));
        let http = HttpClient::new(http).map_err(|error| Error::Internal(error.to_string()))?;
        Ok(Self {
            http,
            config,
            probe_timeout: PROBE_TIMEOUT,
        })
    }

    fn url(port: u16, path: &str) -> Result<Url> {
        Url::parse(&format!("http://127.0.0.1:{port}{path}"))
            .map_err(|error| Error::Internal(error.to_string()))
    }

    /// A porta em que o KubeJS responde (a configurada ou uma das seguintes; a menor, se mais
    /// de uma responde). Sonda todas ao mesmo tempo: enquanto o jogo carrega nenhuma responde, e
    /// em série a espera de cada uma se somaria.
    async fn port(&self) -> Result<u16> {
        let first = self.config.port;
        let last = first.saturating_add(PORT_ATTEMPTS - 1);
        // `buffered` entrega na ordem das portas; as que sobram são canceladas na saída.
        let mut probes = stream::iter(first..=last)
            .map(|port| async move { self.is_kubejs(port).await.then_some(port) })
            .buffered(usize::from(PORT_ATTEMPTS));
        while let Some(found) = probes.next().await {
            if let Some(port) = found {
                return Ok(port);
            }
        }
        Err(Error::WebServerUnavailable { first, last })
    }

    /// Se quem responde na porta é o KubeJS (sem mandar o token).
    async fn is_kubejs(&self, port: u16) -> bool {
        let Ok(url) = Self::url(port, "/") else {
            return false;
        };
        let request = self
            .http
            .get(url)
            .idempotent(false)
            .total_timeout(Some(self.probe_timeout));
        let Ok(response) = request.send().await else {
            return false;
        };
        response
            .bytes_limited(4096)
            .await
            .is_ok_and(|body| body.starts_with(HOMEPAGE_PREFIX.as_bytes()))
    }

    fn bearer(&self) -> SecretString {
        SecretString::from(format!("Bearer {}", self.config.token.expose_secret()))
    }

    /// `POST /api/reload/<tipo>` (servidor ou startup). Os scripts de cliente não têm rota.
    ///
    /// # Errors
    ///
    /// [`Error::WebServerUnavailable`] se o KubeJS não responde e [`Error::WebServerRejected`]
    /// se a rota respondeu com erro (token recusado, por exemplo).
    pub async fn reload(&self, script_type: KubejsScriptType) -> Result<()> {
        let path = format!("/api/reload/{}", script_type.name());
        let port = self.port().await?;
        let request = self
            .http
            .post_json(Self::url(port, &path)?, &serde_json::json!({}))
            .map_err(|error| Error::Internal(error.to_string()))?
            .secret_header(HeaderName::from_static("authorization"), &self.bearer())
            .map_err(|error| Error::Internal(error.to_string()))?;
        request
            .send()
            .await
            .map_err(|error| rejected(&path, &error))?;
        Ok(())
    }

    /// Os erros e avisos dos scripts de servidor e de startup, ao vivo.
    ///
    /// # Errors
    ///
    /// Os mesmos de [`KubejsWeb::reload`].
    pub async fn problems(&self) -> Result<Vec<ScriptProblem>> {
        let port = self.port().await?;
        let mut problems = Vec::new();
        for script_type in [KubejsScriptType::Startup, KubejsScriptType::Server] {
            for (kind, level) in [
                ("errors", ProblemLevel::Error),
                ("warnings", ProblemLevel::Warning),
            ] {
                let path = format!("/api/console/{}/{kind}", script_type.name());
                let request = self
                    .http
                    .get(Self::url(port, &path)?)
                    .secret_header(HeaderName::from_static("authorization"), &self.bearer())
                    .map_err(|error| Error::Internal(error.to_string()))?;
                let lines: Vec<ConsoleLineJson> = request
                    .json()
                    .await
                    .map_err(|error| rejected(&path, &error))?;
                problems.extend(
                    lines
                        .into_iter()
                        .map(|line| live_problem(line, script_type, level)),
                );
            }
        }
        Ok(problems)
    }

    /// Os IDs de itens, blocos e tags do jogo aberto (rotas sem token).
    ///
    /// # Errors
    ///
    /// Os mesmos de [`KubejsWeb::reload`].
    pub async fn ids(&self) -> Result<IdGroup> {
        let port = self.port().await?;
        let fetch = |path: &'static str| async move {
            self.http
                .get(Self::url(port, path)?)
                .json::<Vec<String>>()
                .await
                .map_err(|error| rejected(path, &error))
        };
        let mut group = IdGroup {
            source: LIVE_SOURCE.to_owned(),
            items: fetch("/api/registries/minecraft/item/keys").await?,
            blocks: fetch("/api/registries/minecraft/block/keys").await?,
            item_tags: fetch("/api/tags/minecraft/item").await?,
            block_tags: fetch("/api/tags/minecraft/block").await?,
            fluid_tags: fetch("/api/tags/minecraft/fluid").await.unwrap_or_default(),
            recipes: Vec::new(),
        };
        for list in [
            &mut group.items,
            &mut group.blocks,
            &mut group.item_tags,
            &mut group.block_tags,
            &mut group.fluid_tags,
        ] {
            list.sort();
            list.dedup();
        }
        Ok(group)
    }
}

/// O erro HTTP sem nada do pedido além da rota (status 0: sem resposta ou resposta ilegível).
fn rejected(path: &str, error: &warden_http::Error) -> Error {
    let status = match error {
        warden_http::Error::UnexpectedStatus { status, .. }
        | warden_http::Error::NotFound { status, .. }
        | warden_http::Error::ServerError { status, .. } => *status,
        _ => 0,
    };
    Error::WebServerRejected {
        path: path.to_owned(),
        status,
    }
}

/// Uma linha do console ao vivo como item do painel.
fn live_problem(
    line: ConsoleLineJson,
    script_type: KubejsScriptType,
    level: ProblemLevel,
) -> ScriptProblem {
    let source = line
        .script_source_lines
        .iter()
        .find(|source| !source.source.is_empty() && source.line > 0);
    let file =
        source.and_then(|source| crate::problems::kubejs_file_for(&source.source, script_type));
    let number = source.map(|source| source.line);
    // O texto do KubeJS já começa com `arquivo#linha: `.
    let message = source
        .map(|source| format!("{}#{}: ", source.source, source.line))
        .and_then(|prefix| line.message.strip_prefix(&prefix).map(ToOwned::to_owned))
        .unwrap_or_else(|| line.message.clone());
    ScriptProblem {
        level,
        file,
        line: number,
        column: None,
        message,
        log_line: line.message,
        log_file: None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::io::{ErrorKind, Write as _};
    use std::net::TcpListener as StdListener;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::watch;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    const TOKEN: &str = "c2VncmVkby1kby1rdWJlanMtcGFyYS10ZXN0ZXM_";
    /// Página inicial de quem não é o KubeJS.
    const OTHER_PROGRAM: &str = "outro programa";
    /// Começo das portas dinâmicas (IANA), a faixa de onde o Windows tira a porta 0.
    const FIRST_DYNAMIC_PORT: u16 = 49_152;
    /// Limite da busca de portas: o tamanho da faixa dinâmica, para sondá-la uma vez.
    const MAX_PORT_PROBES: usize = 16_384;

    fn port_of(server: &MockServer) -> u16 {
        server.address().port()
    }

    /// Servidor simulado na primeira das portas que o cliente sonda. As outras também são do
    /// teste e respondem como outro programa: a sondagem não alcança os testes vizinhos.
    async fn mock_server() -> MockServer {
        let (_, mut listeners) = consecutive_listeners();
        let first = listeners.remove(0);
        for listener in listeners {
            serve(listener, OTHER_PROGRAM);
        }
        MockServer::builder().listener(first).start().await
    }

    async fn kubejs_server() -> MockServer {
        let server = mock_server().await;
        Mock::given(method("GET"))
            .and(path("/"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string("KubeJS Local Web Server [Minecraft]\n2026-10-13\n"),
            )
            .mount(&server)
            .await;
        server
    }

    fn client(port: u16) -> KubejsWeb {
        KubejsWeb::new(
            WebServerConfig::new(port, SecretString::from(TOKEN.to_owned())),
            "0.0.0-teste",
        )
        .unwrap()
    }

    /// Ouvintes nas [`PORT_ATTEMPTS`] portas seguidas que o cliente sonda.
    fn consecutive_listeners() -> (u16, Vec<StdListener>) {
        consecutive_ports(|port| {
            let listener = StdListener::bind(("127.0.0.1", port))?;
            Ok((listener.local_addr()?.port(), listener))
        })
        .unwrap_or_else(|failure| panic!("{failure}"))
    }

    /// A primeira de [`PORT_ATTEMPTS`] portas seguidas que `open` abriu, e as aberturas. Só a porta
    /// inicial vem do sistema (porta 0). Dela a busca anda para a frente pelo número e, no fim da
    /// faixa, volta ao começo das portas dinâmicas: pedir outra porta 0 cairia na mesma vizinhança.
    /// Uma porta ocupada solta as que a busca segurava.
    fn consecutive_ports<T>(
        mut open: impl FnMut(u16) -> std::io::Result<(u16, T)>,
    ) -> Result<(u16, Vec<T>), String> {
        let (start, opened) =
            open(0).map_err(|error| format!("o sistema não deu nenhuma porta: {error}"))?;
        let mut port = start;
        let mut held = vec![opened];
        let mut last_error = None;
        for _ in 1..MAX_PORT_PROBES {
            port = port.checked_add(1).unwrap_or_else(|| {
                held.clear();
                FIRST_DYNAMIC_PORT
            });
            match open(port) {
                Ok((_, opened)) => held.push(opened),
                Err(error) => {
                    held.clear();
                    last_error = Some(error.kind());
                }
            }
            if held.len() == usize::from(PORT_ATTEMPTS) {
                return Ok((port - (PORT_ATTEMPTS - 1), held));
            }
        }
        Err(format!(
            "sem {PORT_ATTEMPTS} portas seguidas livres: {MAX_PORT_PROBES} portas sondadas, da \
             {start} à {port}; último erro: {last_error:?}"
        ))
    }

    fn into_async(listener: StdListener) -> TcpListener {
        listener.set_nonblocking(true).unwrap();
        TcpListener::from_std(listener).unwrap()
    }

    /// Responde `body` a toda conexão da porta, até o teste acabar: a de um estranho não gasta a
    /// resposta que o cliente espera.
    fn serve(listener: StdListener, body: &'static str) {
        let listener = into_async(listener);
        tokio::spawn(async move {
            loop {
                // A conexão desfeita pelo outro lado não fecha a porta para as próximas.
                if let Ok((stream, _)) = listener.accept().await {
                    tokio::spawn(answer(stream, body));
                }
            }
        });
    }

    /// Quem conectou pode ter desistido (a sondagem cancela o que sobra): não é erro da porta.
    async fn answer(mut stream: TcpStream, body: &str) {
        let mut request = [0; 1024];
        let _ = stream.read(&mut request).await;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
    }

    /// Cada porta só responde depois que todas receberam a sua conexão: em série, a primeira
    /// nunca responderia. O KubeJS está na última.
    #[tokio::test]
    async fn sonda_todas_as_portas_ao_mesmo_tempo() {
        let (first, listeners) = consecutive_listeners();
        let last = first + PORT_ATTEMPTS - 1;
        // As portas que já receberam uma conexão. Quem chega depois de todas não espera.
        let reached = Arc::new(watch::Sender::new(BTreeSet::new()));
        for (listener, port) in listeners.into_iter().zip(first..) {
            let listener = into_async(listener);
            let reached = Arc::clone(&reached);
            let body = if port == last {
                HOMEPAGE_PREFIX
            } else {
                OTHER_PROGRAM
            };
            tokio::spawn(async move {
                loop {
                    let Ok((stream, _)) = listener.accept().await else {
                        continue;
                    };
                    reached.send_modify(|ports| {
                        ports.insert(port);
                    });
                    let mut everyone = reached.subscribe();
                    tokio::spawn(async move {
                        everyone
                            .wait_for(|ports| ports.len() == usize::from(PORT_ATTEMPTS))
                            .await
                            .unwrap();
                        answer(stream, body).await;
                    });
                }
            });
        }
        let found = tokio::time::timeout(Duration::from_secs(8), client(first).port())
            .await
            .expect("a sondagem esperou uma porta de cada vez");
        assert_eq!(found.unwrap(), last);
    }

    /// Com o KubeJS em duas portas vale a menor, sem esperar as maiores, que aceitam a conexão e
    /// nunca respondem.
    #[tokio::test]
    async fn fica_com_a_menor_porta_sem_esperar_as_outras() {
        let (first, mut listeners) = consecutive_listeners();
        for listener in [listeners.remove(2), listeners.remove(0)] {
            serve(listener, HOMEPAGE_PREFIX);
        }
        let mut web = client(first);
        web.probe_timeout = Duration::from_secs(60);
        let found = tokio::time::timeout(Duration::from_secs(8), web.port())
            .await
            .expect("a sondagem esperou as portas maiores");
        assert_eq!(found.unwrap(), first);
        drop(listeners);
    }

    /// Portas que aceitam a conexão e ficam caladas só gastam o limite da sondagem, não os 10 s
    /// de leitura das rotas.
    #[tokio::test]
    async fn portas_caladas_param_no_limite_da_sondagem() {
        let (first, listeners) = consecutive_listeners();
        let mut web = client(first);
        web.probe_timeout = Duration::from_millis(50);
        let found = tokio::time::timeout(Duration::from_secs(8), web.port())
            .await
            .expect("a sondagem ignorou o próprio limite");
        assert!(matches!(found, Err(Error::WebServerUnavailable { .. })));
        drop(listeners);
    }

    /// Guarda tudo que os registros escreveram (para a varredura do token).
    #[derive(Clone, Default)]
    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
        type Writer = Self;
        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    #[test]
    fn le_a_configuracao_da_instancia() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_web_server_config(dir.path()).is_none());
        let file = dir.path().join(WEB_SERVER_FILE);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            format!(r#"{{"enabled":true,"port":61500,"public_address":"","auth":"{TOKEN}"}}"#),
        )
        .unwrap();
        let config = read_web_server_config(dir.path()).unwrap();
        assert_eq!(config.port, 61500);
        assert!(!format!("{config:?}").contains(TOKEN));
        std::fs::write(&file, format!(r#"{{"auth":"{TOKEN}"}}"#)).unwrap();
        assert_eq!(
            read_web_server_config(dir.path()).unwrap().port,
            DEFAULT_PORT
        );
        std::fs::write(&file, format!(r#"{{"enabled":false,"auth":"{TOKEN}"}}"#)).unwrap();
        assert!(read_web_server_config(dir.path()).is_none());
        std::fs::write(&file, r#"{"enabled":true}"#).unwrap();
        assert!(read_web_server_config(dir.path()).is_none());
        std::fs::write(&file, "{").unwrap();
        assert!(read_web_server_config(dir.path()).is_none());
    }

    #[tokio::test]
    async fn recarrega_com_o_token_e_sem_registrar_o_token() {
        let server = kubejs_server().await;
        Mock::given(method("POST"))
            .and(path("/api/reload/server"))
            .and(header("authorization", format!("Bearer {TOKEN}").as_str()))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;

        let captured = Captured::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(captured.clone())
            .with_ansi(false)
            .finish();
        let web = client(port_of(&server));
        let guard = tracing::subscriber::set_default(subscriber);
        web.reload(KubejsScriptType::Server).await.unwrap();
        tracing::debug!(?web, "cliente usado");
        drop(guard);

        let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        assert!(logs.contains("cliente usado"), "{logs}");
        assert!(!logs.contains(TOKEN), "o token apareceu nos registros");
        assert!(!format!("{web:?}").contains(TOKEN));
        server.verify().await;
    }

    #[tokio::test]
    async fn token_recusado_vira_erro_sem_o_token() {
        let server = kubejs_server().await;
        Mock::given(method("POST"))
            .and(path("/api/reload/startup"))
            .respond_with(
                ResponseTemplate::new(403).set_body_string("Authorization header does not match"),
            )
            .mount(&server)
            .await;
        let error = client(port_of(&server))
            .reload(KubejsScriptType::Startup)
            .await
            .unwrap_err();
        assert!(matches!(
            &error,
            Error::WebServerRejected { status: 403, path } if path == "/api/reload/startup"
        ));
        let text = format!("{error} {error:?} {}", warden_core::error_chain(&error));
        assert!(!text.contains(TOKEN));
    }

    #[tokio::test]
    async fn outro_programa_na_porta_nao_recebe_o_token() {
        let server = mock_server().await;
        Mock::given(method("GET"))
            .and(path("/"))
            .respond_with(ResponseTemplate::new(200).set_body_string(OTHER_PROGRAM))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        // Nas portas seguintes também responde outro programa.
        let error = client(port_of(&server))
            .reload(KubejsScriptType::Server)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::WebServerUnavailable { .. }));
        server.verify().await;
    }

    #[tokio::test]
    async fn erros_ao_vivo_e_ids_do_jogo() {
        let server = kubejs_server().await;
        let bearer = format!("Bearer {TOKEN}");
        Mock::given(method("GET"))
            .and(path("/api/console/server/errors"))
            .and(header("authorization", bearer.as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "type": "error",
                "message": "receitas.js#16: Failed to create recipe for type 'kubejs:shapeless': ItemStack 'result' can't be empty!",
                "timestamp": 1,
                "script_source_lines": [{"source": "receitas.js", "line": 16}],
                "all_source_lines": [{"source": "receitas.js", "line": 16}],
                "stack_trace": []
            }])))
            .mount(&server)
            .await;
        for route in [
            "/api/console/server/warnings",
            "/api/console/startup/errors",
            "/api/console/startup/warnings",
        ] {
            Mock::given(method("GET"))
                .and(path(route))
                .and(header("authorization", bearer.as_str()))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
                .mount(&server)
                .await;
        }
        let web = client(port_of(&server));
        let problems = web.problems().await.unwrap();
        assert_eq!(problems.len(), 1);
        assert_eq!(
            problems[0].file.as_deref(),
            Some("kubejs/server_scripts/receitas.js")
        );
        assert_eq!(problems[0].line, Some(16));
        assert!(problems[0].message.starts_with("Failed to create recipe"));
        assert_eq!(problems[0].log_file, None);

        for (route, body) in [
            (
                "/api/registries/minecraft/item/keys",
                serde_json::json!(["minecraft:stone", "minecraft:copper_ingot"]),
            ),
            (
                "/api/registries/minecraft/block/keys",
                serde_json::json!(["minecraft:stone"]),
            ),
            (
                "/api/tags/minecraft/item",
                serde_json::json!(["c:ingots/copper"]),
            ),
            (
                "/api/tags/minecraft/block",
                serde_json::json!(["minecraft:mineable/pickaxe"]),
            ),
        ] {
            Mock::given(method("GET"))
                .and(path(route))
                .respond_with(ResponseTemplate::new(200).set_body_json(body))
                .mount(&server)
                .await;
        }
        let ids = web.ids().await.unwrap();
        assert_eq!(ids.source, LIVE_SOURCE);
        assert_eq!(ids.items, ["minecraft:copper_ingot", "minecraft:stone"]);
        assert_eq!(ids.item_tags, ["c:ingots/copper"]);
        assert!(ids.fluid_tags.is_empty());
        let _ = std::io::stderr().flush();
    }

    /// Outro processo da máquina pode bater numa porta falsa antes do cliente do teste: ele não
    /// gasta a resposta que o cliente espera.
    #[tokio::test]
    async fn um_estranho_na_menor_porta_nao_atrapalha_a_sondagem() {
        let (first, mut listeners) = consecutive_listeners();
        serve(listeners.remove(0), HOMEPAGE_PREFIX);
        let stranger = tokio::time::timeout(Duration::from_secs(8), home_page(first))
            .await
            .expect("o ouvinte falso não respondeu ao estranho");
        assert_eq!(stranger, HOMEPAGE_PREFIX);

        let mut web = client(first);
        web.probe_timeout = Duration::from_secs(60);
        let found = tokio::time::timeout(Duration::from_secs(8), web.port())
            .await
            .expect("a sondagem esperou as portas maiores");
        assert_eq!(found.unwrap(), first);
        drop(listeners);
    }

    /// O cliente sonda também as portas seguintes à do servidor simulado: todas são do teste, que
    /// responde nelas como outro programa.
    #[tokio::test]
    async fn o_servidor_simulado_e_dono_das_portas_que_o_cliente_sonda() {
        let server = kubejs_server().await;
        let first = port_of(&server);
        for port in first + 1..first + PORT_ATTEMPTS {
            let page = tokio::time::timeout(Duration::from_secs(8), home_page(port))
                .await
                .expect("a porta vizinha não respondeu");
            assert_eq!(page, OTHER_PROGRAM, "porta {port}");
        }
    }

    /// O corpo da página inicial de uma porta, sem usar o cliente do Warden.
    async fn home_page(port: u16) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap_or_else(|error| panic!("a porta {port} não é do teste: {error}"));
        stream
            .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        let (_, body) = response.split_once("\r\n\r\n").unwrap();
        body.to_owned()
    }

    /// Portas de mentira. Como no Windows, a porta 0 entrega a próxima livre depois da última
    /// entregue. Conta as sondas e quantas portas a busca segura ao mesmo tempo.
    struct FakePorts<F> {
        is_free: F,
        next: u16,
        probes: usize,
        held: Rc<()>,
        most_held: usize,
    }

    impl<F: Fn(u16) -> bool> FakePorts<F> {
        fn new(next: u16, is_free: F) -> Self {
            Self {
                is_free,
                next,
                probes: 0,
                held: Rc::new(()),
                most_held: 0,
            }
        }

        fn open(&mut self, port: u16) -> std::io::Result<(u16, Rc<()>)> {
            self.probes += 1;
            let port = if port == 0 {
                let free = (self.next..=u16::MAX)
                    .chain(FIRST_DYNAMIC_PORT..self.next)
                    .find(|port| (self.is_free)(*port))
                    .ok_or(ErrorKind::AddrNotAvailable)?;
                self.next = free.checked_add(1).unwrap_or(FIRST_DYNAMIC_PORT);
                free
            } else {
                port
            };
            if !(self.is_free)(port) {
                return Err(ErrorKind::PermissionDenied.into());
            }
            let guard = Rc::clone(&self.held);
            self.most_held = self.most_held.max(Rc::strong_count(&self.held) - 1);
            Ok((port, guard))
        }
    }

    /// Perto da porta que o sistema entrega só há ilhas curtas entre blocos de 100 ocupadas, como
    /// as faixas que o Windows reserva: a busca passa por elas até o trecho livre.
    #[test]
    fn a_busca_de_portas_atravessa_as_faixas_ocupadas() {
        const OPEN_FROM: u16 = 53_370;
        let mut ports = FakePorts::new(50_000, |port| {
            port >= OPEN_FROM || port.checked_sub(50_000).is_some_and(|n| n % 109 >= 100)
        });
        let (first, held) = consecutive_ports(|port| ports.open(port)).unwrap();
        assert_eq!(first, OPEN_FROM);
        assert_eq!(held.len(), usize::from(PORT_ATTEMPTS));
        assert_eq!(ports.most_held, usize::from(PORT_ATTEMPTS));
    }

    /// As dez portas não atravessam o fim da faixa: a busca volta ao começo das portas dinâmicas.
    #[test]
    fn a_busca_de_portas_recomeca_no_fim_da_faixa() {
        let mut ports = FakePorts::new(u16::MAX - 5, |port| {
            port >= u16::MAX - 5 || (50_000..50_010).contains(&port)
        });
        let (first, held) = consecutive_ports(|port| ports.open(port)).unwrap();
        assert_eq!(first, 50_000);
        assert_eq!(held.len(), usize::from(PORT_ATTEMPTS));
    }

    /// Sem trecho livre a busca para no limite, não segura porta nenhuma e diz o que tentou.
    #[test]
    fn a_busca_de_portas_desiste_no_limite_e_explica() {
        let mut ports = FakePorts::new(60_000, |port| port % 10 != 9);
        let failure = consecutive_ports(|port| ports.open(port)).unwrap_err();
        assert_eq!(ports.probes, MAX_PORT_PROBES);
        assert_eq!(Rc::strong_count(&ports.held), 1);
        assert_eq!(
            failure,
            "sem 10 portas seguidas livres: 16384 portas sondadas, da 60000 à 59999; último erro: \
             Some(PermissionDenied)"
        );
    }
}
