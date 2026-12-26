//! Comandos do domínio `java` (ARCHITECTURE §4.1 e §7.3; T21 → Teste → Java; L-01).
//!
//! - `java_choice`: o Java automático de um pack, com o motivo (usado por Ajustes do teste,
//!   P1-08, e pelo Testar, L-04).
//! - `java_runtimes_list`: a tabela de Java de Configurações (cada Java, os packs que o usam e
//!   por quê; CA-T21-04).
//! - `java_runtimes_check_updates`: "Procurar atualizações do Java", operação longa com
//!   progresso e cancelamento (painel Tarefas).
//! - `java_runtime_remove` e `java_runtimes_remove_unused`.
//!
//! O app também procura as atualizações sozinho, em segundo plano ([`start_auto_updates`];
//! ADR-0121).
//!
//! Os packs da tabela vêm de [`JavaPackSources`]: o registro de packs (P1-07) registra quem
//! sabe listá-los com a versão do Minecraft, o loader e a escolha do usuário. Sem fonte
//! registrada, a tabela mostra só os Javas, sem packs.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{Manager as _, State};
use warden_core::CancellationToken;
use warden_java::{
    JavaChoice, JavaChoiceRequest, JavaOverview, JavaRuntimes, PackJavaInput, RuntimeId,
    UpdateReport,
};

use crate::commands::updates::interval_due;
use crate::error::AppError;
use crate::operations::OperationKind;
use crate::server_session::now_ms;
use crate::state::AppState;

/// Tipo da operação "Procurar atualizações do Java".
pub(crate) const CHECK_UPDATES: OperationKind = OperationKind::new("java.checkUpdates");

impl From<warden_java::Error> for AppError {
    fn from(error: warden_java::Error) -> Self {
        Self::from_domain(&error)
    }
}

/// Quem sabe listar os packs para a tabela de Java.
pub trait JavaPackSource: Send + Sync {
    /// Os packs, com o pedido de escolha do Java de cada um.
    fn packs(&self) -> Result<Vec<PackJavaInput>, AppError>;
}

/// A fonte de packs registrada (registro acréscimo-apenas: a P1-07 registra a sua).
/// As cópias dividem o mesmo registro, para levar a leitura dos packs a outra thread.
#[derive(Clone, Default)]
pub struct JavaPackSources {
    source: Arc<RwLock<Option<Arc<dyn JavaPackSource>>>>,
}

impl std::fmt::Debug for JavaPackSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let registered = self
            .source
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some();
        f.debug_struct("JavaPackSources")
            .field("registered", &registered)
            .finish()
    }
}

impl JavaPackSources {
    /// Registra (ou troca) a fonte de packs.
    pub fn register(&self, source: Arc<dyn JavaPackSource>) {
        *self.source.write().unwrap_or_else(PoisonError::into_inner) = Some(source);
    }

    /// Os packs da fonte registrada (vazio sem fonte). Lê o disco: chame dentro de `blocking`.
    pub fn packs(&self) -> Result<Vec<PackJavaInput>, AppError> {
        let source = self
            .source
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        source.map_or_else(|| Ok(Vec::new()), |source| source.packs())
    }
}

/// Roda trabalho de disco fora da thread do IPC.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| AppError::internal(format!("tarefa do Java interrompida: {error}")))?
}

/// O Java que o teste do pack vai usar e por quê (ADR-0029).
#[tauri::command]
#[specta::specta]
pub(crate) async fn java_choice(
    state: State<'_, AppState>,
    request: JavaChoiceRequest,
) -> Result<JavaChoice, AppError> {
    let java = state.java.clone();
    blocking(move || Ok(java.choose(&request)?)).await
}

/// A tabela de Java de Configurações.
#[tauri::command]
#[specta::specta]
pub(crate) async fn java_runtimes_list(
    state: State<'_, AppState>,
) -> Result<JavaOverview, AppError> {
    runtimes_list_impl(&state).await
}

async fn runtimes_list_impl(state: &AppState) -> Result<JavaOverview, AppError> {
    let sources = state.java_packs.clone();
    let java = state.java.clone();
    blocking(move || list_impl(&java, &sources.packs()?)).await
}

/// "Procurar atualizações do Java": instala a atualização mais nova de cada Java instalado e
/// remove as antigas que nenhum jogo usa.
#[tauri::command]
#[specta::specta]
pub(crate) async fn java_runtimes_check_updates(
    state: State<'_, AppState>,
) -> Result<UpdateReport, AppError> {
    let handle = state.operations.start(CHECK_UPDATES, None, true);
    let token = handle.token().clone();
    // O cancelamento vai pelo token até a `warden-java`, que para entre as etapas e apaga a
    // pasta temporária da instalação em andamento (descartar a tarefa no meio deixaria a
    // pasta para a limpeza da próxima abertura).
    let result = check_updates_impl(&state.java, &handle, &token).await;
    if result.as_ref().is_ok_and(source_answered) {
        state.java_updates.record(now_ms()).await;
    }
    handle.finish(result)
}

async fn check_updates_impl(
    java: &JavaRuntimes,
    progress: &dyn warden_core::ProgressSink,
    cancel: &warden_core::CancellationToken,
) -> Result<UpdateReport, AppError> {
    let report = java.check_updates(progress, cancel).await?;
    log_report(&report);
    Ok(report)
}

fn log_report(report: &UpdateReport) {
    tracing::info!(
        updated = report.updated.len(),
        removed = report.removed.len(),
        failed = report.failed.len(),
        "atualizações do Java conferidas"
    );
}

/// De quanto em quanto tempo o app aberto vê se a verificação automática venceu.
const AUTO_EXAM_INTERVAL: Duration = Duration::from_secs(3600);

/// A verificação automática das atualizações do Java (ADR-0121): a data da última, em
/// `java-updates.json` na pasta de configuração, e o aviso de que o app está fechando.
#[derive(Debug)]
pub(crate) struct JavaAutoUpdates {
    file: PathBuf,
    stop: CancellationToken,
}

/// O conteúdo de `java-updates.json`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LastCheck {
    /// Quando a fonte respondeu à última verificação (milissegundos desde 1970).
    last_check_ms: u64,
}

impl JavaAutoUpdates {
    /// Com a data da última verificação em `config_dir`.
    pub(crate) fn new(config_dir: &Path) -> Self {
        Self {
            file: config_dir.join("java-updates.json"),
            stop: CancellationToken::new(),
        }
    }

    /// O app está fechando: interrompe a rodada em andamento e não começa outra.
    pub(crate) fn stop(&self) {
        self.stop.cancel();
    }

    /// Há quanto tempo foi a última verificação. `None` se não houve, se o arquivo não dá para
    /// ler ou se a data está no futuro (o relógio do computador voltou).
    async fn age(&self, now_ms: u64) -> Option<Duration> {
        let file = self.file.clone();
        let last = blocking(move || {
            let bytes = match std::fs::read(&file) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(error) => {
                    return Err(warden_core::CoreError::io("ler", &file, error).into());
                }
            };
            serde_json::from_slice::<LastCheck>(&bytes)
                .map(Some)
                .map_err(|error| AppError::internal(format!("java-updates.json: {error}")))
        })
        .await;
        match last {
            Ok(last) => now_ms
                .checked_sub(last?.last_check_ms)
                .map(Duration::from_millis),
            Err(error) => {
                tracing::warn!(?error, "data da última verificação do Java não lida");
                None
            }
        }
    }

    /// Grava a data de uma verificação que a fonte respondeu. Se não der, o próximo exame
    /// verifica de novo.
    async fn record(&self, now_ms: u64) {
        let file = self.file.clone();
        let saved = blocking(move || {
            let last = LastCheck {
                last_check_ms: now_ms,
            };
            let json = serde_json::to_vec_pretty(&last)
                .map_err(|error| AppError::internal(format!("java-updates.json: {error}")))?;
            Ok(warden_core::atomic_write(&file, &json)?)
        })
        .await;
        if let Err(error) = saved {
            tracing::warn!(?error, "data da verificação do Java não gravada");
        }
    }
}

/// Se a fonte respondeu por todos os Javas instalados (sem nenhum instalado, nada foi pedido).
fn source_answered(report: &UpdateReport) -> bool {
    report.failed.is_empty() && !(report.updated.is_empty() && report.up_to_date.is_empty())
}

/// Liga a verificação automática das atualizações do Java: ao abrir e a cada
/// [`AUTO_EXAM_INTERVAL`], até o app fechar.
pub(crate) fn start_auto_updates(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        keep_updated(&app.state::<AppState>()).await;
    });
}

async fn keep_updated(state: &AppState) {
    let stop = &state.java_updates.stop;
    while !stop.is_cancelled() {
        auto_update(state, now_ms()).await;
        let wait = tokio::time::sleep(AUTO_EXAM_INTERVAL);
        if stop.run_until_cancelled(wait).await.is_none() {
            return;
        }
    }
}

/// Um exame: se o intervalo das Configurações venceu, procura e instala as atualizações do Java.
/// As falhas vão só para os registros.
async fn auto_update(state: &AppState, now_ms: u64) {
    let updates = &state.java_updates;
    let interval_hours = state.settings.get().update_check_interval_hours;
    if !interval_due(interval_hours, updates.age(now_ms).await) {
        return;
    }
    match state.java.check_updates_in_background(&updates.stop).await {
        Ok(report) => {
            log_report(&report);
            if source_answered(&report) {
                updates.record(now_ms).await;
            }
        }
        // O app está fechando, ou um teste precisou instalar um Java: fica para o próximo exame.
        Err(warden_java::Error::Cancelled) => {
            tracing::info!("verificação automática do Java adiada");
        }
        // A falta de resposta da fonte vem no relatório; aqui, o pacote veio e não serviu. Conta
        // como verificação, para não baixar o mesmo pacote a cada exame.
        Err(error) => {
            tracing::warn!(%error, "atualização automática do Java não instalada");
            updates.record(now_ms).await;
        }
    }
}

/// Remove um Java e devolve a tabela atualizada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn java_runtime_remove(
    state: State<'_, AppState>,
    id: RuntimeId,
) -> Result<JavaOverview, AppError> {
    runtime_remove_impl(&state, id).await
}

async fn runtime_remove_impl(state: &AppState, id: RuntimeId) -> Result<JavaOverview, AppError> {
    let sources = state.java_packs.clone();
    let java = state.java.clone();
    blocking(move || {
        let packs = sources.packs()?;
        java.remove(&id)?;
        tracing::info!(%id, "Java removido");
        list_impl(&java, &packs)
    })
    .await
}

/// "Remover Javas sem uso" e devolve a tabela atualizada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn java_runtimes_remove_unused(
    state: State<'_, AppState>,
) -> Result<JavaOverview, AppError> {
    runtimes_remove_unused_impl(&state).await
}

async fn runtimes_remove_unused_impl(state: &AppState) -> Result<JavaOverview, AppError> {
    let sources = state.java_packs.clone();
    let java = state.java.clone();
    blocking(move || {
        let packs = sources.packs()?;
        let removed = java.remove_unused(&packs)?;
        tracing::info!(removed = removed.len(), "Javas sem uso removidos");
        list_impl(&java, &packs)
    })
    .await
}

fn list_impl(java: &JavaRuntimes, packs: &[PackJavaInput]) -> Result<JavaOverview, AppError> {
    Ok(java.overview(packs)?)
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write as _};
    use std::sync::Mutex;
    use std::thread::ThreadId;

    use sha2::{Digest as _, Sha256};
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::error::ErrorCode;
    use crate::state::tests::test_state;
    use crate::settings::SettingsPatch;
    use warden_core::PackId;
    use warden_http::{HttpClient, HttpConfig};
    use warden_java::adoptium::AdoptiumClient;
    use warden_java::mojang::MojangRuntimeClient;
    use warden_java::{
        InstalledRuntime, JavaChoiceReason, JavaErrorCode, JavaInfo, JavaProbe, JavaRequirement,
        JavaRuntimesConfig, JavaVersion, LoaderKind, Platform,
    };

    struct FixedPacks(Vec<PackJavaInput>);

    impl JavaPackSource for FixedPacks {
        fn packs(&self) -> Result<Vec<PackJavaInput>, AppError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn sem_fonte_registrada_a_tabela_nao_tem_packs() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        assert!(state.java_packs.packs().unwrap().is_empty());
        let overview = list_impl(&state.java, &[]).unwrap();
        assert!(overview.runtimes.is_empty());
        assert!(overview.packs_to_download.is_empty());
    }

    #[test]
    fn fonte_registrada_entra_na_tabela_com_o_motivo() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let pack = PackJavaInput {
            pack_id: PackId::new(),
            name: "GTNH".into(),
            request: JavaChoiceRequest::automatic(
                "1.7.10",
                LoaderKind::Forge,
                Some("10.13.4.1614"),
            ),
        };
        state.java_packs.register(Arc::new(FixedPacks(vec![pack])));
        let packs = state.java_packs.packs().unwrap();
        let overview = list_impl(&state.java, &packs).unwrap();
        assert_eq!(overview.packs_to_download.len(), 1);
        assert_eq!(
            overview.packs_to_download[0].choice.reason,
            JavaChoiceReason::ForgeLegacyJava8
        );
    }

    /// Anota em que thread os packs foram lidos.
    #[derive(Default)]
    struct WhereRead(Mutex<Vec<ThreadId>>);

    impl JavaPackSource for WhereRead {
        fn packs(&self) -> Result<Vec<PackJavaInput>, AppError> {
            self.0.lock().unwrap().push(std::thread::current().id());
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn os_packs_sao_lidos_fora_da_thread_do_comando() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let source = Arc::new(WhereRead::default());
        state.java_packs.register(source.clone());

        runtimes_list_impl(&state).await.unwrap();
        runtimes_remove_unused_impl(&state).await.unwrap();
        let id = RuntimeId::parse("temurin-21-jdk-21.0.12.1+1-x64").unwrap();
        let error = runtime_remove_impl(&state, id).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::Java(JavaErrorCode::RuntimeNotFound));

        let threads = source.0.lock().unwrap();
        assert_eq!(threads.len(), 3);
        assert!(!threads.contains(&std::thread::current().id()));
    }

    #[test]
    fn erro_do_java_vira_app_error_do_dominio() {
        let error = AppError::from(warden_java::Error::RuntimeInUse { id: "x".into() });
        assert_eq!(error.code, ErrorCode::Java(JavaErrorCode::RuntimeInUse));
        assert_eq!(error.params["id"], "x");
    }

    #[tokio::test]
    async fn procurar_atualizacoes_sem_javas_nao_pede_nada() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let report = check_updates_impl(
            &state.java,
            &warden_core::NoProgress,
            &warden_core::CancellationToken::new(),
        )
        .await
        .unwrap();
        assert!(report.updated.is_empty() && report.failed.is_empty());
    }

    #[test]
    fn remover_java_inexistente() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let id = RuntimeId::parse("temurin-21-jdk-21.0.12.1+1-x64").unwrap();
        let error = AppError::from(state.java.remove(&id).unwrap_err());
        assert_eq!(error.code, ErrorCode::Java(JavaErrorCode::RuntimeNotFound));
    }

    /// Lê a versão do arquivo `release` do Java falso, sem abrir nada.
    #[derive(Debug)]
    struct ReleaseProbe;

    #[async_trait::async_trait]
    impl JavaProbe for ReleaseProbe {
        async fn probe(&self, java: &Path) -> warden_java::Result<JavaInfo> {
            let release = java.parent().unwrap().with_file_name("release");
            let version = std::fs::read_to_string(release).unwrap();
            Ok(JavaInfo {
                version: JavaVersion::parse(&version).unwrap(),
                vendor: "Eclipse Adoptium".into(),
                vm_name: "OpenJDK 64-Bit Server VM".into(),
                arch: "amd64".into(),
                is_64bit: true,
            })
        }
    }

    /// O estado com o Java apontado para o servidor simulado.
    fn state_on(server: &MockServer, root: &Path) -> AppState {
        let mut state = test_state(root);
        let http = HttpClient::new(HttpConfig::for_version("teste")).unwrap();
        state.java = JavaRuntimes::with_clients(
            JavaRuntimesConfig::for_app(&state.paths).unwrap(),
            http.clone(),
            AdoptiumClient::with_base_url(http.clone(), &format!("{}/v3/", server.uri())).unwrap(),
            MojangRuntimeClient::with_index_url(http, &format!("{}/mojang.json", server.uri()))
                .unwrap(),
            Arc::new(ReleaseProbe),
        )
        .unwrap();
        state
    }

    /// Publica `17.0.<security>` como o Java 17 mais novo (só ele, depois de limpar o servidor).
    async fn publish_17(server: &MockServer, security: u32) {
        server.reset().await;
        let platform = Platform::current().unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        let home = Path::new("jre");
        for (path, content) in [
            (home.join("release"), format!("17.0.{security}")),
            (platform.java_in(home), "java".to_owned()),
            (platform.javaw_in(home), "javaw".to_owned()),
        ] {
            let name = path.to_string_lossy().replace('\\', "/");
            // No Linux, `java` e `javaw` são o mesmo programa.
            if zip.start_file(name, options).is_ok() {
                zip.write_all(content.as_bytes()).unwrap();
            }
        }
        let bytes = zip.finish().unwrap().into_inner();
        let name = format!("jre17-{security}.zip");
        let item = serde_json::json!([{
            "binary": {
                "architecture": platform.arch_key(),
                "image_type": "jre",
                "jvm_impl": "hotspot",
                "os": platform.adoptium_os(),
                "package": {
                    "checksum": hex::encode(Sha256::digest(&bytes)),
                    "link": format!("{}/dl/{name}", server.uri()),
                    "name": name,
                    "size": bytes.len(),
                },
            },
            "release_name": format!("jdk-17.0.{security}+1"),
            "version": {
                "build": 1, "major": 17, "minor": 0, "security": security,
                "openjdk_version": format!("17.0.{security}+1"),
                "semver": format!("17.0.{security}+1"),
            },
        }]);
        Mock::given(path("/v3/assets/latest/17/hotspot"))
            .respond_with(ResponseTemplate::new(200).set_body_json(item))
            .mount(server)
            .await;
        Mock::given(path(format!("/dl/{name}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes))
            .mount(server)
            .await;
    }

    async fn install_17(state: &AppState) -> InstalledRuntime {
        let requirement = JavaRequirement {
            major: 17,
            max_update: None,
        };
        let cancel = CancellationToken::new();
        let installed = state.java.install_latest(requirement, &cancel).await;
        installed.unwrap()
    }

    async fn requests(server: &MockServer) -> usize {
        server.received_requests().await.unwrap().len()
    }

    const HOUR_MS: u64 = 3_600_000;
    const NOW_MS: u64 = 1_000_000 * HOUR_MS;

    /// java-5: com o intervalo vencido, o Java novo é instalado sem ninguém clicar.
    #[tokio::test]
    async fn java_desatualizado_e_trocado_sozinho_uma_vez_por_intervalo() {
        let server = MockServer::start().await;
        publish_17(&server, 15).await;
        let dir = tempfile::tempdir().unwrap();
        let state = state_on(&server, dir.path());
        let old = install_17(&state).await;
        publish_17(&server, 20).await;

        auto_update(&state, NOW_MS).await;
        let installed = state.java.installed().unwrap();
        let [new, marked] = installed.as_slice() else {
            let versions: Vec<_> = installed.iter().map(|java| java.version).collect();
            panic!("o Java 17.0.20 não foi instalado: {versions:?}");
        };
        let (new, marked) = if new.id == old.id {
            (marked, new)
        } else {
            (new, marked)
        };
        assert_eq!(new.version.security, 20);
        assert_eq!(marked.id, old.id);
        assert_eq!(marked.superseded_by.as_ref(), Some(&new.id));

        // Dentro do intervalo (24 h), nenhuma requisição, nem depois de reabrir o app.
        publish_17(&server, 21).await;
        let reopened = state_on(&server, dir.path());
        auto_update(&reopened, NOW_MS + 23 * HOUR_MS).await;
        assert_eq!(requests(&server).await, 0);
        auto_update(&reopened, NOW_MS + 24 * HOUR_MS).await;
        assert!(requests(&server).await > 0, "o intervalo venceu");
        // O relógio do computador voltou: a data no futuro não desliga a verificação.
        publish_17(&server, 21).await;
        auto_update(&reopened, NOW_MS).await;
        assert!(requests(&server).await > 0, "a data no futuro travou");
    }

    #[tokio::test]
    async fn verificacao_automatica_desligada_ou_sem_java_nao_pede_nada() {
        let server = MockServer::start().await;
        publish_17(&server, 15).await;
        let dir = tempfile::tempdir().unwrap();
        let state = state_on(&server, dir.path());
        auto_update(&state, NOW_MS).await;
        assert_eq!(requests(&server).await, 0, "sem Java instalado");
        assert!(!state.java_updates.file.exists());

        install_17(&state).await;
        publish_17(&server, 20).await;
        let off = SettingsPatch {
            update_check_interval_hours: Some(0),
            ..SettingsPatch::default()
        };
        state.settings.update(off).unwrap();
        auto_update(&state, NOW_MS).await;
        assert_eq!(requests(&server).await, 0, "intervalo 0");
    }

    /// A data só avança com a resposta da fonte: sem internet, o exame seguinte tenta de novo.
    #[tokio::test]
    async fn fonte_fora_do_ar_nao_conta_como_verificacao() {
        let server = MockServer::start().await;
        publish_17(&server, 15).await;
        let dir = tempfile::tempdir().unwrap();
        let state = state_on(&server, dir.path());
        install_17(&state).await;
        server.reset().await;
        auto_update(&state, NOW_MS).await;
        assert!(requests(&server).await > 0, "não consultou");
        assert!(!state.java_updates.file.exists());

        publish_17(&server, 20).await;
        auto_update(&state, NOW_MS + HOUR_MS).await;
        assert_eq!(state.java.installed().unwrap().len(), 2);
        assert!(state.java_updates.file.exists());
    }

    /// Fechar o app encerra a verificação automática na hora, mesmo no meio da espera.
    #[tokio::test]
    async fn fechar_o_app_encerra_a_verificacao_automatica() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let checks = keep_updated(&state);
        tokio::pin!(checks);
        let early = tokio::time::timeout(Duration::from_millis(200), &mut checks).await;
        assert!(early.is_err(), "parou de examinar com o app aberto");
        state.java_updates.stop();
        tokio::time::timeout(Duration::from_secs(20), checks)
            .await
            .expect("a verificação continuou depois de fechar o app");
    }
}
