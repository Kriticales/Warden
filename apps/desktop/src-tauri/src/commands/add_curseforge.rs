//! CurseForge em "Adicionar" (SPEC T08; ADR-0027; P1-10).
//!
//! - As fontes da CurseForge para a busca combinada e para o plano e a gravação, com a chave do
//!   usuário lida na hora do uso (cofre; nunca em log nem em erro). **Sem chave**, a fonte fica
//!   de fora com o aviso e nenhuma requisição sai (CA-T08-06). **Chave recusada** pela API: o
//!   aviso aparece e as buscas seguintes nem tentam, até a chave passar no **Testar**, ser
//!   gravada de novo ou removida (CA-T21-02).
//! - [`CurseforgeSession`]: o que todos os comandos da CurseForge dividem (conexões, limites,
//!   cache em memória e a chave recusada).
//! - `curseforge_link_resolve`: o link da CurseForge colado no campo único. Link de projeto:
//!   achado pela API. Link de arquivo: lido pelo packwiz numa cópia do pack (o pack de verdade
//!   não é tocado) e seguido pelo caminho normal (`add_plan` e `add_apply`).
//! - `curseforge_link_import`: o arquivo escolhido na pré-visualização de um link de projeto,
//!   lido pelo packwiz numa cópia do pack (`--addon-id`/`--file-id`) e seguido pelo mesmo
//!   caminho (ARCHITECTURE §6.1; CA-T08-03).
//!
//! Finos: leem a chave, pegam a trava do pack e chamam a `warden-project`.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use secrecy::{ExposeSecret as _, SecretString};
use tauri::State;
use warden_core::{CancellationToken, PackId};
use warden_curseforge::{CurseforgeClient, MemoryCache};
use warden_http::{HttpClient, HttpConfig, SystemTimer};
use warden_project::add::AddSource;
use warden_project::add::curseforge::CurseforgeAdd;
use warden_project::add::link_curseforge::{
    CurseforgeLink, LinkError, LinkStage, LinkTarget, parse_link, project_file,
    resolve_project,
};
use warden_project::search::curseforge::CurseforgeSearch;
use warden_project::search::{
    ActiveSource, ProjectPreview, SearchSource, SourceFailure, SourceId, SourcePage, SourceQuery,
    SourceWarningReason,
};
use warden_packwiz_cli::{CurseForgeTarget, Packwiz};
use warden_project::{ProjectErrorCode, Result as ProjectResult};
use warden_secrets::SecretKind;

use crate::commands::inventory::{pack_root, packwiz};
use crate::error::AppError;
use crate::operations::{OperationHandle, OperationKind};
use crate::state::AppState;

/// "Ler o link da CurseForge" (cópia do pack e `packwiz curseforge add`).
const LINK: OperationKind = OperationKind::new("add.curseforgeLink");

/// O que os comandos da CurseForge dividem enquanto o app está aberto. Fica no [`AppState`], e
/// não num `static`: os testes rodam vários apps no mesmo processo, cada um no seu runtime, e a
/// conexão aberta por um não serve ao outro.
#[derive(Debug)]
pub(crate) struct CurseforgeSession {
    /// Conexões, teto de pedidos ao mesmo tempo e espera do 429. Criado no primeiro uso.
    http: OnceLock<HttpClient>,
    /// Respostas da API, só em memória (termos da CurseForge).
    cache: MemoryCache,
    /// Impressão da chave que a API recusou, sem a chave.
    rejected: Mutex<Option<u64>>,
}

impl Default for CurseforgeSession {
    fn default() -> Self {
        Self {
            http: OnceLock::new(),
            cache: MemoryCache::new(Arc::new(SystemTimer::new())),
            rejected: Mutex::new(None),
        }
    }
}

impl CurseforgeSession {
    fn http(&self) -> Result<HttpClient, AppError> {
        if let Some(http) = self.http.get() {
            return Ok(http.clone());
        }
        let http = HttpClient::new(HttpConfig::for_version(env!("CARGO_PKG_VERSION")))
            .map_err(|error| AppError::from_domain(&error))?;
        Ok(self.http.get_or_init(|| http).clone())
    }

    /// O cache em memória da sessão.
    pub(crate) fn cache(&self) -> MemoryCache {
        self.cache.clone()
    }

    fn rejected(&self) -> MutexGuard<'_, Option<u64>> {
        self.rejected.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_rejected(&self, key: &SecretString) -> bool {
        *self.rejected() == Some(fingerprint(key))
    }

    /// A API recusou `key`: as fontes a deixam de fora sem pedir nada.
    pub(crate) fn remember_rejected(&self, key: &SecretString) {
        *self.rejected() = Some(fingerprint(key));
    }

    /// Volta a tentar a chave que a API tinha recusado: ela passou no **Testar**.
    pub(crate) fn forget_rejected(&self) {
        *self.rejected() = None;
    }

    /// A chave foi gravada ou removida: nada do que valia para a anterior continua.
    pub(crate) fn key_changed(&self) {
        self.forget_rejected();
        self.cache.clear();
    }
}

/// A chave da CurseForge guardada (`None`: sem chave).
fn stored_key(state: &AppState) -> Result<Option<SecretString>, AppError> {
    state
        .secrets
        .get(SecretKind::Curseforge)
        .map(|key| key.filter(|key| !key.expose_secret().trim().is_empty()))
        .map_err(|error| AppError::from_domain(&error))
}

/// Cliente da CurseForge sobre as conexões da sessão, com um cache próprio e vazio: cada
/// resposta vem da API na hora.
pub(crate) fn session_client(
    state: &AppState,
    key: Option<SecretString>,
) -> Result<CurseforgeClient, AppError> {
    let http = state.curseforge.http()?;
    // A CurseForge simulada dos testes (a mesma do Testar).
    #[cfg(test)]
    if let Some(base) = state.tests.curseforge_base.as_deref() {
        return CurseforgeClient::with_base_url(http, base, key)
            .map_err(|error| AppError::from_domain(&error));
    }
    CurseforgeClient::new(http, key).map_err(|error| AppError::from_domain(&error))
}

/// Cliente da CurseForge com a chave dada e o cache da sessão.
fn client(state: &AppState, key: SecretString) -> Result<CurseforgeClient, AppError> {
    session_client(state, Some(key)).map(|client| client.with_cache(state.curseforge.cache()))
}

/// Impressão curta da chave, para lembrar qual foi recusada sem guardar a chave.
fn fingerprint(key: &SecretString) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.expose_secret().hash(&mut hasher);
    hasher.finish()
}

/// A busca da CurseForge que lembra quando a API recusa a chave: as próximas buscas deixam a
/// fonte de fora sem pedir nada à API.
struct Watched {
    inner: CurseforgeSearch,
    key: SecretString,
    session: Arc<CurseforgeSession>,
}

#[async_trait::async_trait]
impl SearchSource for Watched {
    fn id(&self) -> SourceId {
        SourceId::Curseforge
    }

    async fn preview(
        &self,
        project_id: &str,
        cancel: &CancellationToken,
    ) -> ProjectResult<ProjectPreview> {
        self.inner.preview(project_id, cancel).await
    }

    async fn search(
        &self,
        query: &SourceQuery,
        cancel: &CancellationToken,
    ) -> Result<SourcePage, SourceFailure> {
        let result = self.inner.search(query, cancel).await;
        if matches!(&result, Err(failure) if failure.reason == SourceWarningReason::KeyRejected) {
            self.session.remember_rejected(&self.key);
        }
        result
    }
}

/// A CurseForge na busca combinada: consultada, ou de fora com o motivo (sem chave, chave
/// recusada). De fora nunca faz requisição.
pub(crate) fn search_source(state: &AppState) -> ActiveSource {
    let key = match stored_key(state) {
        Ok(Some(key)) => key,
        Ok(None) => {
            return ActiveSource::Off(SourceId::Curseforge, SourceWarningReason::KeyMissing);
        }
        Err(error) => {
            tracing::warn!(code = %error.code, "não foi possível ler a chave da CurseForge");
            return ActiveSource::Off(SourceId::Curseforge, SourceWarningReason::KeyMissing);
        }
    };
    if state.curseforge.is_rejected(&key) {
        return ActiveSource::Off(SourceId::Curseforge, SourceWarningReason::KeyRejected);
    }
    match client(state, key.clone()) {
        Ok(client) => ActiveSource::Ready(Arc::new(Watched {
            inner: CurseforgeSearch::new(client),
            key,
            session: Arc::clone(&state.curseforge),
        })),
        Err(error) => {
            tracing::warn!(code = %error.code, "cliente da CurseForge indisponível");
            ActiveSource::Off(SourceId::Curseforge, SourceWarningReason::Unavailable)
        }
    }
}

/// O cliente da CurseForge para quem só usa a fonte com chave que a API não recusou (plano,
/// gravação e detalhes da pré-visualização).
pub(crate) fn ready_client(state: &AppState) -> Option<CurseforgeClient> {
    ready_client_with_key(state)
        .ok()
        .flatten()
        .map(|(client, _)| client)
}

/// [`ready_client`] e a chave que ele usa, para quem lembra uma recusa
/// ([`CurseforgeSession::remember_rejected`]). `None` é só sem chave ou com a chave recusada: o
/// cofre que não pôde ser lido é erro, para quem guarda a resposta não o tomar por falta de chave.
pub(crate) fn ready_client_with_key(
    state: &AppState,
) -> Result<Option<(CurseforgeClient, SecretString)>, AppError> {
    let Some(key) = stored_key(state)?.filter(|key| !state.curseforge.is_rejected(key)) else {
        return Ok(None);
    };
    let client = client(state, key.clone())?;
    Ok(Some((client, key)))
}

/// A CurseForge no plano e na gravação: ligada só com chave que a API não recusou.
pub(crate) fn add_source(state: &AppState) -> Option<Arc<dyn AddSource>> {
    let client = ready_client(state)?;
    Some(Arc::new(CurseforgeAdd::new(client)))
}

/// O cliente da CurseForge para identificar arquivos pela impressão digital (P1-11): só com
/// chave que a API não recusou; sem ela, nenhuma requisição vai para a CurseForge.
pub(crate) fn lookup_client(state: &AppState) -> Option<CurseforgeClient> {
    let key = stored_key(state).ok().flatten()?;
    if state.curseforge.is_rejected(&key) {
        return None;
    }
    client(state, key).ok()
}

fn domain(error: warden_project::Error) -> AppError {
    AppError::from_domain(&error)
}

/// O packwiz do link. Em build de debug, aponta a CurseForge dele para o mesmo endereço de
/// `WARDEN_API_BASE_CURSEFORGE` que o app usa (servidor de fixtures dos E2E; ARCHITECTURE
/// §17.1); em release, sempre a API oficial.
pub(crate) fn link_packwiz(state: &AppState) -> Result<Packwiz, AppError> {
    let packwiz = packwiz(state)?;
    // A CurseForge simulada dos testes, como em [`client`].
    #[cfg(test)]
    if let Some(base) = state.tests.curseforge_base.as_deref() {
        return Ok(packwiz.with_curseforge_api(base.trim_end_matches('/')));
    }
    #[cfg(debug_assertions)]
    if let Some(base) = std::env::var(warden_curseforge::BASE_URL_ENV)
        .ok()
        .filter(|base| !base.trim().is_empty())
    {
        return Ok(packwiz.with_curseforge_api(base));
    }
    Ok(packwiz)
}

fn link_error(error: LinkError) -> AppError {
    match error {
        LinkError::Project(error) => domain(error),
        LinkError::Packwiz(error) => AppError::from_domain(&error),
    }
}

/// Lê o arquivo pelo packwiz numa cópia do pack. A trava só cobre a cópia: o packwiz usa a rede.
async fn read_link(
    state: &AppState,
    pack_id: PackId,
    key: &SecretString,
    target: &CurseForgeTarget,
    operation: &OperationHandle,
) -> Result<LinkTarget, AppError> {
    let packwiz = link_packwiz(state)?;
    let copied = {
        let _lock = state.locks.read_cancellable(pack_id, operation).await?;
        let root = pack_root(state, pack_id)?;
        let staging = state.paths.staging_dir(operation.id());
        LinkStage::copy(&root, &staging, operation.token())
            .await
            .map_err(link_error)?
    };
    copied
        .import(&packwiz, Some(key), target, operation.token())
        .await
        .map(|imported| imported.target())
        .map_err(link_error)
}

/// Lê o link da CurseForge colado no campo único e diz o que ele aponta.
///
/// - Link de **projeto**: o projeto, achado pela API; a tela abre a pré-visualização com o
///   seletor de versão.
/// - Link de **arquivo**: o packwiz lê o link numa cópia do pack (responde `n` à pergunta das
///   dependências); a tela abre o diálogo de dependências com aquele arquivo exato. Nada é
///   gravado no pack.
///
/// Sem chave da CurseForge: erro `CURSEFORGE_KEY_MISSING`, sem nenhuma requisição.
#[tauri::command]
#[specta::specta]
pub(crate) async fn curseforge_link_resolve(
    state: State<'_, AppState>,
    pack_id: PackId,
    url: String,
) -> Result<LinkTarget, AppError> {
    resolve_impl(&state, pack_id, &url).await
}

/// O corpo de [`curseforge_link_resolve`].
pub(crate) async fn resolve_impl(
    state: &AppState,
    pack_id: PackId,
    url: &str,
) -> Result<LinkTarget, AppError> {
    let link = parse_link(url).ok_or_else(|| {
        domain(
            warden_project::Error::new(
                ProjectErrorCode::InvalidInput,
                "não é um link de mod, resource pack ou shader da CurseForge",
            )
            .param("field", "link"),
        )
    })?;
    let key = stored_key(state)?.ok_or_else(|| {
        AppError::from_domain(&warden_curseforge::Error::KeyMissing)
    })?;
    let operation = state.operations.start(LINK, Some(pack_id), true);
    let result = async {
        match &link {
            CurseforgeLink::Project { .. } => {
                resolve_project(&client(state, key)?, &link, operation.token())
                    .await
                    .map_err(domain)
            }
            CurseforgeLink::File { .. } => {
                let target = CurseForgeTarget::Url(url.trim().to_owned());
                read_link(state, pack_id, &key, &target, &operation).await
            }
        }
    }
    .await;
    let result = if operation.is_cancelled() {
        Err(AppError::cancelled())
    } else {
        result
    };
    operation.finish(result)
}

/// Lê pelo packwiz, numa cópia do pack, o arquivo escolhido na pré-visualização de um link de
/// projeto da CurseForge (`curseforge add --addon-id --file-id`; ARCHITECTURE §6.1). A tela
/// segue com o arquivo exato pelo caminho normal (diálogo de dependências, `add_plan` e
/// `add_apply`). Nada é gravado no pack.
///
/// Sem chave da CurseForge: erro `CURSEFORGE_KEY_MISSING`, sem nenhuma requisição.
#[tauri::command]
#[specta::specta]
pub(crate) async fn curseforge_link_import(
    state: State<'_, AppState>,
    pack_id: PackId,
    project_id: String,
    file_id: String,
) -> Result<LinkTarget, AppError> {
    import_impl(&state, pack_id, &project_id, &file_id).await
}

/// O corpo de [`curseforge_link_import`].
pub(crate) async fn import_impl(
    state: &AppState,
    pack_id: PackId,
    project_id: &str,
    file_id: &str,
) -> Result<LinkTarget, AppError> {
    let key = stored_key(state)?.ok_or_else(|| {
        AppError::from_domain(&warden_curseforge::Error::KeyMissing)
    })?;
    let operation = state.operations.start(LINK, Some(pack_id), true);
    let result = async {
        let target = project_file(project_id, file_id).map_err(domain)?;
        read_link(state, pack_id, &key, &target, &operation).await
    }
    .await;
    let result = if operation.is_cancelled() {
        Err(AppError::cancelled())
    } else {
        result
    };
    operation.finish(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock_rule_tests::gate::{Answer, NetGate};
    use crate::lock_rule_tests::support::{case_state, save_curseforge_key};

    #[test]
    fn a_chave_recusada_e_lembrada_sem_guardar_a_chave() {
        let key = SecretString::from("$2a$10$chave-recusada-do-teste".to_owned());
        let other = SecretString::from("$2a$10$outra-chave-do-teste".to_owned());
        let session = CurseforgeSession::default();
        assert!(!session.is_rejected(&key));
        session.remember_rejected(&key);
        assert!(session.is_rejected(&key));
        assert!(
            !session.is_rejected(&other),
            "outra chave é tentada de novo"
        );
        session.forget_rejected();
        assert!(!session.is_rejected(&key));
    }

    #[tokio::test]
    async fn adicionar_e_inventario_reutilizam_a_conexao_da_curseforge() {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1/", listener.local_addr().unwrap());
        // Cada conexão responde com seu próprio número a todos os GETs que receber.
        let server = tokio::spawn(async move {
            let mut connections = tokio::task::JoinSet::new();
            for number in 1_u32..=u32::MAX {
                let (stream, _) = listener.accept().await.unwrap();
                connections.spawn(async move {
                    let mut stream = BufReader::new(stream);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        if stream.read_line(&mut line).await.unwrap() == 0 {
                            break;
                        }
                        if line == "\r\n" {
                            let body = serde_json::json!({"data": number.to_string()}).to_string();
                            let response = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                                body.len()
                            );
                            stream.write_all(response.as_bytes()).await.unwrap();
                        }
                    }
                });
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let mut state = crate::state::tests::test_state(dir.path());
        state.tests = Arc::new(
            crate::test_session::TestSessions::new(&state.paths, &state.catalog)
                .with_curseforge_base(base),
        );
        save_curseforge_key(&state);
        let first = ready_client(&state)
            .unwrap()
            .description(7, None)
            .await
            .unwrap();
        let second = crate::commands::inventory::curseforge(&state)
            .unwrap()
            .description(8, None)
            .await
            .unwrap();
        server.abort();
        assert_eq!(first, second);
    }

    /// Com a CurseForge simulada, o cliente vai para o endereço dela e cada estado tem o seu
    /// cache: a resposta de um não aparece no outro.
    #[tokio::test]
    async fn o_cliente_usa_a_curseforge_simulada_sem_dividir_o_cache() {
        const PATH: &str = "/v1/mods/7/description";
        let dir = tempfile::tempdir().unwrap();
        for text in ["primeira", "segunda"] {
            let gate = NetGate::start().await;
            gate.answer("GET", PATH, Answer::json(&serde_json::json!({ "data": text })));
            let state = case_state(&dir.path().join(text), &gate);
            save_curseforge_key(&state);
            for client in [ready_client(&state), lookup_client(&state)] {
                let client = client.unwrap();
                assert_eq!(client.base_url().as_str(), gate.url("/v1/"));
                assert_eq!(client.description(7, None).await.unwrap(), text);
            }
        }
    }
}
