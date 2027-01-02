//! Imagens da CurseForge pelo protocolo `warden-img://` (SPEC T08; ARCHITECTURE §17.1).
//!
//! Os termos da CurseForge não deixam o app guardar dados da API em disco, e o cache do WebView
//! guarda tudo o que ele baixa. Por isso as imagens da CurseForge não vão direto para o
//! WebView: o Rust as baixa, mantém **só em memória** e as entrega com
//! `Cache-Control: no-store`. As do Modrinth continuam diretas (`img-src https:`).
//!
//! O endereço que a interface usa é `warden-img://localhost/<token>`, onde o token é o link
//! original em base64 seguro para URL. Antes de baixar, o link passa pela lista de servidores
//! permitidos (o proxy não é um navegador aberto), tempo-limite, tamanho máximo de
//! [`MAX_IMAGE_BYTES`] e só tipos de imagem.
//!
//! A tela só mostra o desenho no lugar da imagem que não veio; o motivo vai para o registro do
//! app, uma vez por motivo em cada sessão e sem o endereço ([`Refusal`]).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use url::Url;
use warden_core::CancellationToken;
use warden_http::HttpClient;

/// Nome do protocolo registrado no Tauri.
pub const SCHEME: &str = "warden-img";

/// Maior imagem aceita (5 MB).
pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;

/// Quanto da memória o cache de imagens pode ocupar (48 MB).
const CACHE_BYTES: usize = 48 * 1024 * 1024;

/// Servidores que o proxy aceita (o próprio e qualquer subdomínio): as imagens da CurseForge.
const ALLOWED_HOSTS: [&str; 2] = ["forgecdn.net", "curseforge.com"];

/// Tipos de imagem entregues (SVG fica de fora de propósito).
const IMAGE_TYPES: [&str; 5] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
];

/// Se o texto é um link `https:`.
#[must_use]
pub fn is_https(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some())
}

/// Se o link é `https:` de um dos servidores da CurseForge (o próprio ou um subdomínio), ou,
/// só em build de debug, do servidor de fixtures dos E2E ([`fixture_origin`]).
fn from_curseforge(original: &str) -> bool {
    Url::parse(original).is_ok_and(|url| {
        let official = url.scheme() == "https"
            && url.host_str().is_some_and(|host| {
                let host = host.to_ascii_lowercase();
                ALLOWED_HOSTS
                    .iter()
                    .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
            });
        official || fixture_origin().is_some_and(|origin| same_origin(&url, &origin))
    })
}

/// A origem do servidor de fixtures dos E2E: a de `WARDEN_API_BASE_CURSEFORGE`, só em build de
/// debug (como a própria API da CurseForge simulada). Em release, nenhuma.
fn fixture_origin() -> Option<Url> {
    #[cfg(debug_assertions)]
    {
        std::env::var(warden_curseforge::BASE_URL_ENV)
            .ok()
            .and_then(|base| Url::parse(base.trim()).ok())
            .filter(|base| base.host_str().is_some())
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

fn same_origin(url: &Url, origin: &Url) -> bool {
    url.scheme() == origin.scheme()
        && url.host_str() == origin.host_str()
        && url.port_or_known_default() == origin.port_or_known_default()
}

/// O endereço `warden-img://` de uma imagem da CurseForge. `None` se o link não for `https:`
/// de um servidor da CurseForge (o proxy o recusaria).
#[must_use]
pub fn proxy_url(original: &str) -> Option<String> {
    from_curseforge(original)
        .then(|| format!("{SCHEME}://localhost/{}", URL_SAFE_NO_PAD.encode(original)))
}

/// O link original de um token do proxy.
fn decode(token: &str) -> Option<Url> {
    let bytes = URL_SAFE_NO_PAD.decode(token.trim_matches('/')).ok()?;
    Url::parse(std::str::from_utf8(&bytes).ok()?).ok()
}

/// Por que uma imagem não foi entregue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ImageError {
    /// Token ilegível, link sem `https:` ou servidor fora da lista.
    #[error("endereço de imagem não permitido")]
    Forbidden,
    /// Maior que [`MAX_IMAGE_BYTES`].
    #[error("imagem grande demais")]
    TooLarge,
    /// A resposta não é uma imagem de um dos tipos aceitos.
    #[error("a resposta não é uma imagem aceita")]
    NotAnImage,
    /// O servidor não respondeu ou deu erro.
    #[error("imagem indisponível")]
    Unavailable,
}

/// Uma imagem que não foi entregue e o motivo para o registro do app. O motivo é sempre um
/// texto fixo: o endereço, o token e a mensagem do erro HTTP (que traz o endereço) ficam de fora.
#[derive(Debug, Clone, Copy)]
struct Refusal {
    error: ImageError,
    reason: &'static str,
    /// Código HTTP, se o servidor respondeu com erro.
    status: Option<u16>,
}

impl Refusal {
    fn new(error: ImageError, reason: &'static str) -> Self {
        Self {
            error,
            reason,
            status: None,
        }
    }

    /// Falha do pedido ou da leitura da resposta.
    fn from_http(error: &warden_http::Error) -> Self {
        use warden_http::Error;
        let reason = match error {
            Error::ResponseTooLarge { .. } => {
                return Self::new(ImageError::TooLarge, "imagem grande demais");
            }
            Error::Network { .. } => "sem conexão com o servidor de imagens",
            Error::Timeout { .. } => "tempo esgotado",
            Error::RateLimited { .. }
            | Error::ServerError { .. }
            | Error::NotFound { .. }
            | Error::UnexpectedStatus { .. } => "o servidor de imagens respondeu com erro",
            Error::TooManyRedirects { .. } | Error::InsecureRedirect { .. } => {
                "redirecionamento recusado"
            }
            Error::Cancelled => "pedido cancelado",
            _ => "falha ao ler a resposta",
        };
        Self {
            status: error.status(),
            ..Self::new(ImageError::Unavailable, reason)
        }
    }
}

/// Uma imagem pronta para entregar ao WebView.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Tipo (`image/png`…).
    pub content_type: &'static str,
    /// Os bytes.
    pub bytes: Arc<[u8]>,
}

/// Cache só em memória, do mais antigo para o mais novo, com teto de bytes.
#[derive(Debug, Default)]
struct Memory {
    images: HashMap<String, Image>,
    order: VecDeque<String>,
    bytes: usize,
}

impl Memory {
    fn get(&self, key: &str) -> Option<Image> {
        self.images.get(key).cloned()
    }

    fn put(&mut self, key: String, image: Image) {
        let size = image.bytes.len();
        if size > CACHE_BYTES {
            return;
        }
        if let Some(old) = self.images.remove(&key) {
            self.bytes -= old.bytes.len();
            self.order.retain(|known| *known != key);
        }
        while self.bytes + size > CACHE_BYTES {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(old) = self.images.remove(&oldest) {
                self.bytes -= old.bytes.len();
            }
        }
        self.bytes += size;
        self.order.push_back(key.clone());
        self.images.insert(key, image);
    }
}

/// Um aviso já gravado: o motivo e o código HTTP, se houver.
type Reported = (&'static str, Option<u16>);

/// O proxy de imagens: baixa, confere e guarda na memória.
#[derive(Clone)]
pub struct ImageProxy {
    http: HttpClient,
    memory: Arc<Mutex<Memory>>,
    /// Motivos (e códigos HTTP) que já foram para o registro nesta sessão.
    reported: Arc<Mutex<HashSet<Reported>>>,
    hosts: Arc<Vec<String>>,
    https_only: bool,
}

impl std::fmt::Debug for ImageProxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageProxy").finish_non_exhaustive()
    }
}

impl ImageProxy {
    /// O proxy com a lista de servidores da CurseForge.
    #[must_use]
    pub fn new(http: HttpClient) -> Self {
        Self::with_policy(http, ALLOWED_HOSTS.map(str::to_owned).to_vec(), true)
    }

    /// Com outra lista de servidores e, nos testes, aceitando `http:`.
    #[must_use]
    pub(crate) fn with_policy(http: HttpClient, hosts: Vec<String>, https_only: bool) -> Self {
        Self {
            http,
            memory: Arc::new(Mutex::new(Memory::default())),
            reported: Arc::default(),
            hosts: Arc::new(hosts),
            https_only,
        }
    }

    fn host_allowed(&self, url: &Url) -> bool {
        if fixture_origin().is_some_and(|origin| same_origin(url, &origin)) {
            return true;
        }
        let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
            return false;
        };
        (!self.https_only || url.scheme() == "https")
            && self
                .hosts
                .iter()
                .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
    }

    /// A imagem do token (o caminho do endereço `warden-img://`). Repetir o pedido usa a
    /// memória. Uma falha vai para o registro do app na primeira vez de cada motivo.
    pub async fn fetch(
        &self,
        token: &str,
        cancel: &CancellationToken,
    ) -> Result<Image, ImageError> {
        self.load(token, cancel).await.map_err(|refusal| {
            self.report(refusal);
            refusal.error
        })
    }

    /// Uma lista inteira costuma falhar pelo mesmo motivo: só o primeiro aviso é gravado.
    fn report(&self, refusal: Refusal) {
        let Refusal { reason, status, .. } = refusal;
        let first = self
            .reported
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((reason, status));
        if first {
            tracing::warn!(
                motivo = reason,
                status,
                "imagem da CurseForge não veio (aviso único por motivo nesta sessão)"
            );
        }
    }

    async fn load(&self, token: &str, cancel: &CancellationToken) -> Result<Image, Refusal> {
        let url = decode(token)
            .ok_or_else(|| Refusal::new(ImageError::Forbidden, "endereço ilegível"))?;
        if !self.host_allowed(&url) {
            return Err(Refusal::new(
                ImageError::Forbidden,
                "servidor fora da lista permitida",
            ));
        }
        let key = url.as_str().to_owned();
        if let Some(image) = self
            .memory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
        {
            return Ok(image);
        }
        let response = self
            .http
            .get(url)
            .max_body(MAX_IMAGE_BYTES)
            .cancel(cancel)
            .send()
            .await
            .map_err(|error| {
                tracing::debug!(%error, "imagem da CurseForge indisponível");
                Refusal::from_http(&error)
            })?;
        // Um redirecionamento não pode levar para fora da lista.
        if !self.host_allowed(response.final_url()) {
            return Err(Refusal::new(
                ImageError::Forbidden,
                "redirecionamento para fora da lista permitida",
            ));
        }
        let content_type = response
            .headers()
            .get(reqwest_content_type())
            .and_then(|value| value.to_str().ok())
            .map(|value| {
                value
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase()
            })
            .and_then(|value| IMAGE_TYPES.into_iter().find(|known| *known == value))
            .ok_or_else(|| {
                Refusal::new(
                    ImageError::NotAnImage,
                    "a resposta não é uma imagem de tipo aceito",
                )
            })?;
        let bytes = response
            .bytes_limited(MAX_IMAGE_BYTES)
            .await
            .map_err(|error| {
                tracing::debug!(%error, "imagem da CurseForge interrompida");
                Refusal::from_http(&error)
            })?;
        let image = Image {
            content_type,
            bytes: bytes.into(),
        };
        self.memory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .put(key, image.clone());
        Ok(image)
    }
}

fn reqwest_content_type() -> &'static str {
    "content-type"
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use warden_http::HttpConfig;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake";

    fn proxy() -> ImageProxy {
        let http = HttpClient::new(HttpConfig::for_version("0.0.0-teste")).unwrap();
        ImageProxy::with_policy(http, vec!["127.0.0.1".to_owned()], false)
    }

    fn token(server: &MockServer, file: &str) -> String {
        let url = format!("{}/{file}", server.uri());
        URL_SAFE_NO_PAD.encode(url)
    }

    #[test]
    fn endereco_do_proxy_so_para_https() {
        let url = proxy_url("https://media.forgecdn.net/a.png").unwrap();
        assert!(url.starts_with("warden-img://localhost/"));
        let token = url.rsplit('/').next().unwrap();
        assert_eq!(
            decode(token).unwrap().as_str(),
            "https://media.forgecdn.net/a.png"
        );
        assert!(proxy_url("http://media.forgecdn.net/a.png").is_none());
        assert!(proxy_url("javascript:alert(1)").is_none());
        // Só servidores da CurseForge; um nome parecido não engana.
        assert!(proxy_url("https://example.com/a.png").is_none());
        assert!(proxy_url("https://evil-forgecdn.net/a.png").is_none());
        assert!(proxy_url("https://forgecdn.net/a.png").is_some());
    }

    #[test]
    fn mesma_origem_confere_esquema_servidor_e_porta() {
        let origin = Url::parse("http://127.0.0.1:4000/curseforge/").unwrap();
        let ok = Url::parse("http://127.0.0.1:4000/curseforge-img/a.png").unwrap();
        assert!(same_origin(&ok, &origin));
        for other in [
            "http://127.0.0.1:4001/a.png",
            "https://127.0.0.1:4000/a.png",
            "http://localhost:4000/a.png",
        ] {
            assert!(
                !same_origin(&Url::parse(other).unwrap(), &origin),
                "{other}"
            );
        }
    }

    #[test]
    fn so_servidores_da_curseforge() {
        let http = HttpClient::new(HttpConfig::for_version("0.0.0-teste")).unwrap();
        let proxy = ImageProxy::new(http);
        let allowed = |text: &str| proxy.host_allowed(&Url::parse(text).unwrap());
        assert!(allowed("https://media.forgecdn.net/a.png"));
        assert!(allowed("https://forgecdn.net/a.png"));
        assert!(allowed("https://media.curseforge.com/a.png"));
        assert!(!allowed("http://media.forgecdn.net/a.png"));
        assert!(!allowed("https://evil-forgecdn.net/a.png"));
        assert!(!allowed("https://forgecdn.net.evil.com/a.png"));
        assert!(!allowed("https://example.com/a.png"));
    }

    #[tokio::test]
    async fn entrega_a_imagem_e_repete_pela_memoria() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/a.png"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(PNG, "image/png"))
            .expect(1)
            .mount(&server)
            .await;
        let proxy = proxy();
        let cancel = CancellationToken::new();
        let first = proxy
            .fetch(&token(&server, "a.png"), &cancel)
            .await
            .unwrap();
        let second = proxy
            .fetch(&token(&server, "a.png"), &cancel)
            .await
            .unwrap();
        assert_eq!(first.content_type, "image/png");
        assert_eq!(&*first.bytes, PNG);
        assert_eq!(first, second);
        // `expect(1)` confere ao encerrar o servidor: a segunda veio da memória.
    }

    #[tokio::test]
    async fn recusa_o_que_nao_e_imagem_o_grande_e_o_de_fora() {
        let server = MockServer::start().await;
        Mock::given(path("/page.html"))
            .respond_with(ResponseTemplate::new(200).set_body_raw("<script>", "text/html"))
            .mount(&server)
            .await;
        Mock::given(path("/drawing.svg"))
            .respond_with(ResponseTemplate::new(200).set_body_raw("<svg/>", "image/svg+xml"))
            .mount(&server)
            .await;
        let huge = vec![0u8; usize::try_from(MAX_IMAGE_BYTES).unwrap() + 1];
        Mock::given(path("/huge.png"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(huge, "image/png"))
            .mount(&server)
            .await;
        Mock::given(path("/gone.png"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let proxy = proxy();
        let cancel = CancellationToken::new();
        let fetch = async |file: &str| proxy.fetch(&token(&server, file), &cancel).await;
        assert_eq!(
            fetch("page.html").await.unwrap_err(),
            ImageError::NotAnImage
        );
        assert_eq!(
            fetch("drawing.svg").await.unwrap_err(),
            ImageError::NotAnImage
        );
        assert_eq!(fetch("huge.png").await.unwrap_err(), ImageError::TooLarge);
        assert_eq!(
            fetch("gone.png").await.unwrap_err(),
            ImageError::Unavailable
        );
        let outside = URL_SAFE_NO_PAD.encode("http://example.com/a.png");
        assert_eq!(
            proxy.fetch(&outside, &cancel).await.unwrap_err(),
            ImageError::Forbidden
        );
        assert_eq!(
            proxy.fetch("não é base64!", &cancel).await.unwrap_err(),
            ImageError::Forbidden
        );
    }

    /// Guarda as linhas que o app grava no nível normal (`info` ou mais grave).
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<String>>>);

    impl tracing::Subscriber for Log {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            *metadata.level() <= tracing::Level::INFO
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            let mut line = event.metadata().level().to_string();
            event.record(
                &mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                    let _ = write!(line, " {field}={value:?}");
                },
            );
            self.0.lock().unwrap().push(line);
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }

    /// O registro diz por que a imagem não veio, uma vez por motivo e sem o endereço dela.
    #[tokio::test]
    async fn registra_cada_motivo_uma_vez_e_sem_o_endereco() {
        let server = MockServer::start().await;
        let answers = [
            ("gone-1.png", ResponseTemplate::new(404)),
            ("gone-2.png", ResponseTemplate::new(404)),
            ("blocked.png", ResponseTemplate::new(403)),
            (
                "page.png",
                ResponseTemplate::new(200).set_body_raw("<html>", "text/html"),
            ),
            (
                "huge.png",
                ResponseTemplate::new(200).set_body_raw(
                    vec![0u8; usize::try_from(MAX_IMAGE_BYTES).unwrap() + 1],
                    "image/png",
                ),
            ),
            (
                "moved.png",
                ResponseTemplate::new(302).insert_header(
                    "location",
                    format!("http://localhost:{}/away.png", server.address().port()),
                ),
            ),
            ("away.png", ResponseTemplate::new(200)),
        ];
        for (file, answer) in answers {
            Mock::given(path(format!("/{file}")))
                .respond_with(answer)
                .mount(&server)
                .await;
        }
        let mut config = HttpConfig::for_version("0.0.0-teste");
        config.max_retries = 0;
        let http = HttpClient::new(config).unwrap();
        let proxy = ImageProxy::with_policy(http, vec!["127.0.0.1".to_owned()], false);
        // Uma porta que acabou de ser fechada: ninguém atende.
        let closed = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let mut tokens: Vec<String> = [
            "gone-1.png",
            "gone-2.png",
            "blocked.png",
            "page.png",
            "huge.png",
            "moved.png",
        ]
        .map(|file| token(&server, file))
        .to_vec();
        tokens.push(URL_SAFE_NO_PAD.encode(format!("http://{closed}/off.png")));
        tokens.push(URL_SAFE_NO_PAD.encode("http://example.com/outside.png"));
        tokens.push("ilegível!".to_owned());

        let log = Log::default();
        let guard = tracing::subscriber::set_default(log.clone());
        let cancel = CancellationToken::new();
        for _ in 0..2 {
            for token in &tokens {
                // Um clone é o mesmo proxy: o freio vale para os dois.
                proxy.clone().fetch(token, &cancel).await.unwrap_err();
            }
        }
        drop(guard);

        let lines = log.0.lock().unwrap().clone();
        let expected = [
            "motivo=\"o servidor de imagens respondeu com erro\" status=404",
            "motivo=\"o servidor de imagens respondeu com erro\" status=403",
            "motivo=\"a resposta não é uma imagem de tipo aceito\"",
            "motivo=\"imagem grande demais\"",
            "motivo=\"redirecionamento para fora da lista permitida\"",
            "motivo=\"sem conexão com o servidor de imagens\"",
            "motivo=\"servidor fora da lista permitida\"",
            "motivo=\"endereço ilegível\"",
        ];
        assert_eq!(lines.len(), expected.len(), "{lines:#?}");
        for (line, part) in lines.iter().zip(expected) {
            assert!(line.starts_with("WARN ") && line.ends_with(part), "{line}");
            for leak in ["http", "127.0.0.1", "localhost", "example.com", ".png"] {
                assert!(!line.contains(leak), "{leak} em {line}");
            }
            assert!(!tokens.iter().any(|token| line.contains(token)), "{line}");
        }
    }

    #[test]
    fn memoria_respeita_o_teto_e_descarta_o_mais_antigo() {
        let mut memory = Memory::default();
        let big = |n: u8| Image {
            content_type: "image/png",
            bytes: vec![n; CACHE_BYTES / 2 + 1].into(),
        };
        memory.put("a".into(), big(1));
        memory.put("b".into(), big(2));
        assert!(memory.get("a").is_none(), "a deveria ter saído");
        assert!(memory.get("b").is_some());
        assert!(memory.bytes <= CACHE_BYTES);
    }
}
