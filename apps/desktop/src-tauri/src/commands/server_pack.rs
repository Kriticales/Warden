//! Contrato IPC do pacote para servidor (E-03; ADR-0035; ARCHITECTURE §12.1; SPEC T19).
//!
//! - `server_pack_analyze`: o que cada variante vai levar (a com mods dentro, do estado atual;
//!   a pelo link, da última versão publicada), se a variante pelo link está disponível, a
//!   memória recomendada e se a EULA já foi aceita no Warden.
//! - `server_pack_run`: o diálogo nativo do destino, a geração (operação `export.serverPack`,
//!   com os downloads manuais da T20 quando a variante com mods dentro encontra mods
//!   bloqueados) e, com `validate`, a validação no servidor local da L-09 até "Done".
//! - `server_pack_reveal`: "Mostrar arquivo" de um pacote gerado nesta sessão.
//!
//! A validação (ARCHITECTURE §12.1 item 4) só roda com a EULA aceita no Warden: descompacta o
//! pacote em `cache/tmp/`, roda o bootstrap com `-s server` (pelo link), instala o servidor do
//! loader, abre com o `server.properties` controlado (só `127.0.0.1`) até "Done" e para com
//! `stop`. Se o servidor fechar antes, o resultado traz o "Por que travou" do servidor (o mod
//! apontado e o trecho do log, já redigido). A pasta temporária sai no fim, de qualquer jeito.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_opener::OpenerExt as _;
use warden_core::{CancellationToken, PackId, ProgressSink as _};
use warden_export::{
    ExportSource, JavaRange, LoaderDownload, ManualDownloads, ServerPackAnalysis,
    ServerPackDownloads, ServerPackOptions, ServerPackResult, ServerPackStageRequest,
    ServerPackVariant, WaitFuture,
};
use warden_http::Url;
use warden_instance::{BlockedFile, DownloadCache, InstanceDirs};
use warden_java::{CompatibilityTable, JavaChoiceRequest, RuntimeLease};
use warden_launcher::process::HelperProcess;
use warden_launcher::{GameSpec, JavaRuntime, LoaderSpec};
use warden_packwiz::PackManifest;
use warden_packwiz_cli::Packwiz;
use warden_server::{ServerCommand, ServerDownload};
use warden_versioning::PackRepo;
use warden_versioning::github::GithubEndpoints;

use super::inventory::{self, pack_root};
use crate::error::AppError;
use crate::operations::{OperationHandle, OperationKind};
use crate::server_session::{ServerCrash, diagnose_crash, eula_accepted_at};
use crate::state::AppState;

const SERVER_PACK_RUN: OperationKind = OperationKind::new("export.serverPack");

/// Etapa "Testando o pacote no servidor deste computador".
pub(crate) const STAGE_CHECK: &str = "serverPackCheck";
/// Texto da etapa.
const STAGE_CHECK_LABEL: &str = "pacoteServidor:etapa.testar";

/// Em build de debug, o E2E troca o diálogo nativo pelo caminho escrito neste arquivo (o mesmo
/// mecanismo de `export_run`).
#[cfg(debug_assertions)]
const E2E_PICK_FOLDER_ENV: &str = "WARDEN_E2E_PICK_FOLDER";

/// Pacotes gerados nesta sessão: "Mostrar arquivo" só abre um destes (ARCHITECTURE §20).
static GENERATED: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

/// A variante pelo link: a versão publicada e o link do `pack.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServerPackPublication {
    /// A última versão publicada.
    pub(crate) version: String,
    /// O link do pack (`…/main/pack.toml`).
    pub(crate) link: String,
    /// O que vai no pacote, lido dessa versão.
    pub(crate) analysis: ServerPackAnalysis,
}

/// Por que a variante pelo link não está disponível.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum LinkUnavailable {
    /// O pack nunca foi publicado.
    NotPublished,
    /// O repositório é privado ("só backup"): o link não abre para o servidor.
    PrivateRepo,
}

/// O que a tela mostra antes de gerar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServerPackInfo {
    /// O estado atual (a variante com mods dentro).
    pub(crate) current: ServerPackAnalysis,
    /// A publicação (a variante pelo link), quando há.
    pub(crate) published: Option<ServerPackPublication>,
    /// Sem publicação utilizável, o motivo.
    pub(crate) link_unavailable: Option<LinkUnavailable>,
    /// A memória recomendada do servidor, em MB.
    pub(crate) recommended_memory_mb: u32,
    /// Quando a EULA foi aceita no Warden (`None`: a validação pede o aceite antes).
    pub(crate) eula_accepted_at: Option<String>,
}

/// O que a pessoa pediu.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServerPackRunRequest {
    /// As escolhas da geração.
    pub(crate) options: ServerPackOptions,
    /// "Testar no servidor deste computador depois de gerar".
    pub(crate) validate: bool,
}

/// O resultado da validação no servidor local.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum ServerPackCheck {
    /// "Pacote para servidor testado: o servidor abriu em N s."
    Tested {
        /// Da abertura do processo ao "Done", em ms.
        #[specta(type = specta_typescript::Number)]
        ready_ms: u64,
    },
    /// O servidor fechou antes do "Done": o "Por que travou".
    Crashed {
        /// O mod apontado, a classe do cliente e o trecho do log.
        crash: ServerCrash,
    },
    /// A validação não chegou a abrir o servidor (download, instalação, tempo esgotado).
    Failed {
        /// O erro.
        error: AppError,
    },
}

/// O pacote gerado e, se pedida, a validação.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServerPackRun {
    /// O pacote.
    pub(crate) result: ServerPackResult,
    /// A validação (`None`: não pedida).
    pub(crate) check: Option<ServerPackCheck>,
}

/// A última versão publicada e o link, ou por que não há.
fn publication(
    state: &AppState,
    pack_id: PackId,
    root: &Path,
) -> Result<Result<(String, Url), LinkUnavailable>, AppError> {
    let Some(link) = crate::commands::github::stored_link(state, pack_id)? else {
        return Ok(Err(LinkUnavailable::NotPublished));
    };
    let version = match PackRepo::open(root) {
        Ok(repo) => repo
            .last_published()
            .map_err(|error| AppError::from_domain(&error))?,
        Err(_) => None,
    };
    let Some(version) = version else {
        return Ok(Err(LinkUnavailable::NotPublished));
    };
    if link.private {
        return Ok(Err(LinkUnavailable::PrivateRepo));
    }
    let text = GithubEndpoints::from_env().pack_link(&link.repo());
    let url = Url::parse(&text).map_err(|error| AppError::internal(format!("link do pack: {error}")))?;
    Ok(Ok((version.to_string(), url)))
}

/// O que a tela mostra antes de gerar. Só lê o pack (e confere na CurseForge os mods que vão
/// pedir o download manual).
#[tauri::command]
#[specta::specta]
pub(crate) async fn server_pack_analyze(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<ServerPackInfo, AppError> {
    analyze_impl(&state, pack_id).await
}

pub(crate) async fn analyze_impl(
    state: &AppState,
    pack_id: PackId,
) -> Result<ServerPackInfo, AppError> {
    // A trava só dura as leituras: a CurseForge vem depois (ADR-0078).
    let (current, published) = {
        let _lock = state.locks.read(pack_id).await;
        let root = pack_root(state, pack_id)?;
        let read = |source: &ExportSource| {
            warden_export::read_server_pack(&root, source)
                .map_err(|error| AppError::from_domain(&error))
        };
        let current = read(&ExportSource::Current)?;
        let published = match publication(state, pack_id, &root)? {
            Ok((version, link)) => {
                let files = read(&ExportSource::Saved {
                    version: version.clone(),
                })?;
                Ok((version, link, files))
            }
            Err(reason) => Err(reason),
        };
        (current, published)
    };
    let sources = crate::test_session::materialize_sources(state)?;
    let cancel = CancellationToken::new();
    let current = warden_export::analyze_server_pack_files(&current, Some(&sources), &cancel)
        .await
        .map_err(|error| AppError::from_domain(&error))?;
    let (published, link_unavailable) = match published {
        Ok((version, link, files)) => {
            let analysis = warden_export::analyze_server_pack_files(&files, None, &cancel)
                .await
                .map_err(|error| AppError::from_domain(&error))?;
            (
                Some(ServerPackPublication {
                    version,
                    link: link.to_string(),
                    analysis,
                }),
                None,
            )
        }
        Err(reason) => (None, Some(reason)),
    };
    Ok(ServerPackInfo {
        recommended_memory_mb: warden_server::server_memory_mb(current.embedded.server_items),
        current,
        published,
        link_unavailable,
        eula_accepted_at: eula_accepted_at(state),
    })
}

/// Abre o diálogo de destino, gera o pacote e, com `validate`, testa no servidor local.
/// `None` = a pessoa desistiu do diálogo.
#[tauri::command]
#[specta::specta]
pub(crate) async fn server_pack_run(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    pack_id: PackId,
    request: ServerPackRunRequest,
) -> Result<Option<ServerPackRun>, AppError> {
    let root = pack_root(&state, pack_id)?;
    // Pelo link, o pacote leva a última versão publicada: o nome sugerido também.
    let published = match request.options.variant {
        ServerPackVariant::Link => publication(&state, pack_id, &root)?
            .ok()
            .map(|(version, _)| version),
        ServerPackVariant::Embedded => None,
    };
    let file_name = default_name(&root, published.as_deref());
    let Some(destination) = pick_destination(&app, &window, &file_name).await? else {
        return Ok(None);
    };
    if !destination.is_absolute() {
        return Err(AppError::internal("o diálogo devolveu um caminho relativo"));
    }
    let packwiz = inventory::packwiz(&state)?;
    let operation = state.operations.start(SERVER_PACK_RUN, Some(pack_id), true);
    let result = run(
        &state,
        pack_id,
        &destination,
        &request,
        &packwiz,
        &operation,
    )
    .await
    .map_err(|error| redacted(&state, error));
    operation.finish(result.map(Some))
}

/// O detalhe técnico de um erro sem a pasta do usuário nem chaves (os erros de disco e de
/// download trazem caminhos absolutos do cache e da pasta temporária).
fn redacted(state: &AppState, mut error: AppError) -> AppError {
    if let Some(detail) = error.detail.take() {
        let redactor =
            crate::commands::report::redactor(&state.settings.get().player_name, &state.secrets);
        error.detail = Some(redactor.redact(&detail).text);
    }
    error
}

/// A geração e a validação, dentro da operação. Com a validação pedida e a EULA ainda não
/// aceita no Warden, nada é gerado (`server.EULA_NOT_ACCEPTED`: a interface pergunta antes).
///
/// A trava do pack só dura as conferências e a cópia dele: a rede, os downloads manuais e a
/// validação vêm depois, e o Minecraft, o loader e o Java são os da cópia (ADR-0078).
#[allow(clippy::too_many_lines)] // as etapas da geração, na ordem
pub(crate) async fn run(
    state: &AppState,
    pack_id: PackId,
    destination: &Path,
    request: &ServerPackRunRequest,
    packwiz: &Packwiz,
    operation: &OperationHandle,
) -> Result<ServerPackRun, AppError> {
    if request.validate && eula_accepted_at(state).is_none() {
        return Err(AppError::from_domain(&warden_server::Error::EulaNotAccepted));
    }
    let token = operation.token().clone();
    let failed = |error: warden_export::Error| {
        if token.is_cancelled() {
            AppError::cancelled()
        } else {
            AppError::from_domain(&error)
        }
    };
    let staging = state.paths.cache_dir().join("staging");
    let (staged, link) = {
        let _lock = state.locks.read_cancellable(pack_id, operation).await?;
        let root = pack_root(state, pack_id)?;
        let (source, link) = match request.options.variant {
            ServerPackVariant::Link => match publication(state, pack_id, &root)? {
                Ok((version, link)) => (ExportSource::Saved { version }, Some(link)),
                Err(_) => {
                    return Err(AppError::from_domain(&warden_export::Error::new(
                        warden_export::ExportErrorCode::ServerPackNotPublished,
                        "o pacote pelo link precisa do pack publicado",
                    )));
                }
            },
            ServerPackVariant::Embedded => (ExportSource::Current, None),
        };
        let staged = warden_export::stage_server_pack(
            &ServerPackStageRequest {
                root: &root,
                source: &source,
                destination,
                staging_parent: &staging,
                packwiz,
                options: &request.options,
                link: link.as_ref(),
            },
            &token,
        )
        .await
        .map_err(failed)?;
        (staged, link)
    };
    let spec = pack_spec(staged.manifest())?;
    let loader = loader_download(state, &spec, operation).await?;
    let sources = crate::test_session::materialize_sources(state)?;
    let jars = match request.options.variant {
        ServerPackVariant::Link => Some(
            operation
                .run_cancellable(async {
                    state
                        .tests
                        .installer_cache(&state.paths)
                        .ensure(&sources.http, operation, &token)
                        .await
                        .map_err(|error| AppError::from_domain(&error))
                })
                .await?,
        ),
        ServerPackVariant::Embedded => None,
    };
    let manual = HubDownloads {
        state,
        pack_id,
        cache: Arc::clone(&sources.cache),
        operation,
    };
    let result = warden_export::finish_server_pack(
        staged,
        &ServerPackDownloads {
            loader: &loader,
            java: java_range(&spec),
            installer: jars.as_ref(),
            sources: Some(&sources),
            manual: Some(&manual),
        },
        operation,
        &token,
    )
    .await
    .map_err(failed)?;
    GENERATED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(result.path.clone());
    tracing::info!(
        variant = ?result.variant,
        bytes = result.bytes,
        "pacote para servidor gerado"
    );
    let check = if request.validate {
        Some(check_package(state, pack_id, &result, &spec, link.as_ref(), operation).await?)
    } else {
        None
    };
    Ok(ServerPackRun { result, check })
}

/// O download manual da T20 durante a geração, com a mesma lista e a mesma tela do Testar.
struct HubDownloads<'a> {
    state: &'a AppState,
    pack_id: PackId,
    cache: Arc<DownloadCache>,
    operation: &'a OperationHandle,
}

impl ManualDownloads for HubDownloads<'_> {
    fn wait(&self, blocked: Vec<BlockedFile>) -> WaitFuture<'_> {
        Box::pin(async move {
            self.state
                .manual_downloads
                .wait(
                    self.pack_id,
                    blocked,
                    Arc::clone(&self.cache),
                    self.operation,
                )
                .await
                .map_err(|error| {
                    warden_export::Error::internal(format!("download manual: {}", error.code))
                })
        })
    }
}

/// O jogo do `pack.toml` da cópia (o da versão publicada, pelo link).
fn pack_spec(manifest: &PackManifest) -> Result<GameSpec, AppError> {
    let requirement = warden_instance::game_requirement(manifest)
        .map_err(|error| AppError::from_domain(&error))?;
    crate::test_session::game_spec(&requirement)
}

/// De onde os scripts baixam o servidor do loader (os mesmos endereços do servidor local). Com o
/// servidor simulado do E2E, um endereço local que nunca é usado.
async fn loader_download(
    state: &AppState,
    spec: &GameSpec,
    operation: &OperationHandle,
) -> Result<LoaderDownload, AppError> {
    if state.tests.fake_server().is_some() {
        let url = Url::parse("http://127.0.0.1:9/warden-e2e/servidor.jar")
            .map_err(|error| AppError::internal(error.to_string()))?;
        return Ok(match spec.loader {
            LoaderSpec::Vanilla => LoaderDownload::Vanilla { url, sha1: None },
            LoaderSpec::Fabric { .. } | LoaderSpec::Quilt { .. } => LoaderDownload::Fabric { url },
            LoaderSpec::Forge { .. } | LoaderSpec::NeoForge { .. } => {
                LoaderDownload::Installer { url, sha1: None }
            }
        });
    }
    let installer = crate::server_session::installer(state)?;
    let download = operation
        .run_cancellable(async {
            installer
                .server_download(spec, operation.token())
                .await
                .map_err(|error| AppError::from_domain(&error))
        })
        .await?;
    Ok(match download {
        ServerDownload::Vanilla { url, sha1 } => LoaderDownload::Vanilla { url, sha1 },
        ServerDownload::Fabric { url } => LoaderDownload::Fabric { url },
        ServerDownload::Installer { url, sha1 } => LoaderDownload::Installer { url, sha1 },
    })
}

/// A faixa do Java dos scripts: o Java da política do Warden como mínimo e, quando uma regra de
/// loader obriga um Java (Forge até a 1.12.2 só abre no 8), o mesmo como máximo.
fn java_range(spec: &GameSpec) -> JavaRange {
    let request = JavaChoiceRequest::automatic(
        spec.minecraft.as_str(),
        crate::test_session::loader_kind(&spec.loader),
        spec.loader.version(),
    );
    let Ok(table) = CompatibilityTable::builtin() else {
        return JavaRange { min: 8, max: None };
    };
    let Ok(decision) = warden_java::policy::decide(&request, table) else {
        return JavaRange { min: 8, max: None };
    };
    let major = decision.requirement.major;
    let fixed = warden_java::MinecraftVersion::parse(spec.minecraft.as_str())
        .and_then(|minecraft| {
            table.loader_rule_for(&minecraft, request.loader, request.loader_version.as_deref())
        })
        .is_some();
    JavaRange {
        min: major,
        max: fixed.then_some(major),
    }
}

/// O Java da validação: o do jogo simulado no E2E, senão o da política (baixado se faltar).
async fn check_java(
    state: &AppState,
    spec: &GameSpec,
    operation: &OperationHandle,
) -> Result<(JavaRuntime, Option<RuntimeLease>), AppError> {
    if let Some(java) = state.tests.fake_java() {
        return Ok((java, None));
    }
    let request = JavaChoiceRequest::automatic(
        spec.minecraft.as_str(),
        crate::test_session::loader_kind(&spec.loader),
        spec.loader.version(),
    );
    let java_service = state.java.clone();
    let choice = tokio::task::spawn_blocking(move || {
        java_service
            .choose(&request)
            .map_err(|error| AppError::from_domain(&error))
    })
    .await
    .map_err(|error| AppError::internal(format!("escolher o Java: {error}")))??;
    let runtime = operation
        .run_cancellable(async {
            state
                .java
                .ensure_choice(&choice, operation, operation.token())
                .await
                .map_err(|error| AppError::from_domain(&error))
        })
        .await?;
    let lease = state.java.lease(&runtime.id);
    Ok((JavaRuntime::from_installed(&runtime), Some(lease)))
}

/// Apaga a pasta temporária da validação ao sair, de qualquer jeito.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(kind = ?error.kind(), "pasta temporária do pacote não apagada");
        }
    }
}

/// A validação no servidor local (ver o módulo). Erros que impedem abrir o servidor viram
/// [`ServerPackCheck::Failed`]; só o cancelamento e o aceite da EULA que faltou saem como erro.
async fn check_package(
    state: &AppState,
    pack_id: PackId,
    result: &ServerPackResult,
    spec: &GameSpec,
    link: Option<&Url>,
    operation: &OperationHandle,
) -> Result<ServerPackCheck, AppError> {
    if eula_accepted_at(state).is_none() {
        return Err(AppError::from_domain(&warden_server::Error::EulaNotAccepted));
    }
    operation.ensure_not_cancelled()?;
    operation.stage(STAGE_CHECK, STAGE_CHECK_LABEL);
    // Um servidor por vez no Warden: espera o que estiver aberto.
    while state.servers.current().is_some() {
        operation.ensure_not_cancelled()?;
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    let guard = state.servers.begin(pack_id);
    let outcome = check_inside(state, pack_id, result, spec, link, operation).await;
    guard.finish().await;
    match outcome {
        Ok(check) => Ok(check),
        Err(error) if operation.is_cancelled() => Err(error),
        Err(error) => {
            tracing::warn!(code = %error.code, "a validação do pacote não abriu o servidor");
            Ok(ServerPackCheck::Failed {
                error: redacted(state, error),
            })
        }
    }
}

async fn check_inside(
    state: &AppState,
    pack_id: PackId,
    result: &ServerPackResult,
    spec: &GameSpec,
    link: Option<&Url>,
    operation: &OperationHandle,
) -> Result<ServerPackCheck, AppError> {
    let work = state
        .paths
        .tmp_dir()
        .join(format!("server-pack-{}", operation.id()));
    let temp = TempDir(work.clone());
    let dirs = InstanceDirs {
        game_dir: work.join("server"),
        state_dir: work.join("state"),
    };
    let zip_path = result.path.clone();
    let game_dir = dirs.game_dir.clone();
    tokio::task::spawn_blocking(move || warden_export::unpack_server_pack(&zip_path, &game_dir))
        .await
        .map_err(|error| AppError::internal(format!("descompactar o pacote: {error}")))?
        .map_err(|error| AppError::from_domain(&error))?;
    let (java, _lease) = check_java(state, spec, operation).await?;
    if let Some(link) = link {
        install_mods(&dirs.game_dir, &java, link, operation).await?;
    }
    // A pasta de agora: a da cópia pode ter mudado de lugar durante os downloads.
    let root = pack_root(state, pack_id)?;
    let installed =
        crate::server_session::install(state, &root, spec, &java, &dirs, operation).await?;
    operation.stage(STAGE_CHECK, STAGE_CHECK_LABEL);
    let record = state
        .packs
        .get(pack_id)
        .map_err(|error| AppError::from_domain(&error))?;
    let port = crate::server_session::configure(state, &dirs.game_dir, &record.name)?;
    let command = ServerCommand {
        java: java.clone(),
        memory_mb: result.memory_mb,
        extra_jvm_args: Vec::new(),
    }
    .build(&installed);
    let log_dir = work.join("log");
    let (running, mut events) = state
        .servers
        .spawn(&command, log_dir.join("output.log"), port)
        .await?;
    let handle = running.handle();
    let mut tail: Vec<String> = Vec::new();
    let token = operation.token().clone();
    let ready = tokio::select! {
        ready = warden_server::wait_ready(&mut events, crate::server_session::READY_TIMEOUT, |event| {
            if let warden_server::ServerEvent::Line(line) = event {
                tail.push(warden_server::markers::tail_line(line));
                if tail.len() > 400 {
                    tail.remove(0);
                }
            }
        }) => ready,
        () = token.cancelled() => {
            handle.kill().await;
            return Err(AppError::cancelled());
        }
    };
    let check = match ready {
        Ok(warden_server::ServerEvent::Ready { elapsed_ms, .. }) => {
            state.servers.update(|server| {
                server.phase = crate::commands::server::ServerPhase::Ready;
                server.ready_ms = Some(elapsed_ms);
            });
            state
                .servers
                .update(|server| server.phase = crate::commands::server::ServerPhase::Stopping);
            handle.stop().await;
            let _ = running.wait().await;
            ServerPackCheck::Tested {
                ready_ms: elapsed_ms,
            }
        }
        Ok(_) => return Err(AppError::internal("evento inesperado do servidor")),
        Err(warden_server::ReadyFailure::Exited(exit)) => {
            drop(running);
            let crash =
                diagnose_crash(state, pack_id, &root, &log_dir, &dirs.game_dir, &exit, &tail).await;
            ServerPackCheck::Crashed { crash }
        }
        Err(failure @ warden_server::ReadyFailure::Timeout) => {
            handle.kill().await;
            return Err(AppError::from_domain(
                &failure.error(crate::server_session::READY_TIMEOUT),
            ));
        }
    };
    drop(temp);
    Ok(check)
}

/// Pelo link: o bootstrap do pacote com `-s server`, como o script faz, e o `server-overrides/`
/// por cima.
async fn install_mods(
    game_dir: &Path,
    java: &JavaRuntime,
    link: &Url,
    operation: &OperationHandle,
) -> Result<(), AppError> {
    let mut command = tokio::process::Command::new(&java.java);
    command
        .args([
            "-Djava.awt.headless=true",
            "-jar",
            "packwiz-installer-bootstrap.jar",
            "--bootstrap-no-update",
            "--bootstrap-main-jar",
            "packwiz-installer.jar",
            "-g",
            "-s",
            "server",
        ])
        .arg(link.as_str())
        .current_dir(game_dir)
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("_JAVA_OPTIONS")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = HelperProcess::spawn(command).map_err(|error| {
        AppError::internal(format!("abrir o installer do pacote: {}", error.kind()))
    })?;
    let status = tokio::select! {
        status = child.wait() => status
            .map_err(|error| AppError::internal(format!("esperar o installer: {error}")))?,
        () = operation.token().cancelled() => {
            let _ = child.kill().await;
            return Err(AppError::cancelled());
        }
    };
    if !status.success() {
        return Err(AppError::from_domain(&warden_export::Error::new(
            warden_export::ExportErrorCode::ServerPackDownloadFailed,
            "o installer do pacote não baixou os mods pelo link",
        )));
    }
    let overrides = game_dir.join("server-overrides");
    let target = game_dir.to_path_buf();
    tokio::task::spawn_blocking(move || copy_overrides(&overrides, &target))
        .await
        .map_err(|error| AppError::internal(format!("copiar server-overrides: {error}")))?
}

fn copy_overrides(from: &Path, to: &Path) -> Result<(), AppError> {
    if !from.is_dir() {
        return Ok(());
    }
    let io = |error: std::io::Error| AppError::internal(format!("copiar server-overrides: {error}"));
    let mut pending = vec![from.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).map_err(io)? {
            let entry = entry.map_err(io)?;
            let path = entry.path();
            let kind = entry.file_type().map_err(io)?;
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                let relative = path
                    .strip_prefix(from)
                    .map_err(|error| AppError::internal(error.to_string()))?;
                let target = to.join(relative);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(io)?;
                }
                std::fs::copy(&path, &target).map_err(io)?;
            }
        }
    }
    Ok(())
}

/// "Mostrar arquivo": só aceita pacotes que `server_pack_run` gerou nesta sessão.
#[tauri::command]
#[specta::specta]
pub(crate) fn server_pack_reveal(app: AppHandle, path: PathBuf) -> Result<(), AppError> {
    let known = GENERATED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(&path);
    if !known {
        return Err(AppError::internal(
            "caminho que não é um pacote gerado nesta sessão",
        ));
    }
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|error| AppError::internal(format!("mostrar o arquivo: {error}")))
}

/// `<pack>-<versão>-servidor.zip`, só com caracteres seguros para nome de arquivo. A versão é
/// `version` (a publicada, pelo link) ou, sem ela, a do `pack.toml` atual.
fn default_name(root: &Path, version: Option<&str>) -> String {
    let manifest = std::fs::read_to_string(root.join("pack.toml"))
        .ok()
        .and_then(|text| PackManifest::parse(&text).ok())
        .map(|parsed| parsed.value);
    let clean = |text: &str| -> String {
        text.chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '.' | '_' | '-') {
                    c
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim_matches('-')
            .to_owned()
    };
    let (name, version) = manifest.map_or_else(
        || (String::new(), String::new()),
        |m| (clean(&m.name), clean(version.unwrap_or(&m.version))),
    );
    let name = if name.is_empty() {
        "pack".to_owned()
    } else {
        name
    };
    if version.is_empty() {
        format!("{name}-servidor.zip")
    } else {
        format!("{name}-{version}-servidor.zip")
    }
}

async fn pick_destination(
    app: &AppHandle,
    window: &WebviewWindow,
    file_name: &str,
) -> Result<Option<PathBuf>, AppError> {
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os(E2E_PICK_FOLDER_ENV).filter(|value| !value.is_empty()) {
        let picked = std::fs::read_to_string(&file).unwrap_or_default();
        let picked = picked.trim();
        return Ok((!picked.is_empty()).then(|| PathBuf::from(picked)));
    }
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_parent(window)
        .set_title("Salvar o pacote para servidor")
        .add_filter("Pacote para servidor (.zip)", &["zip"])
        .set_file_name(file_name)
        .save_file(move |picked| {
            let _ = sender.send(picked.and_then(|path| path.as_path().map(Path::to_path_buf)));
        });
    receiver
        .await
        .map_err(|error| AppError::internal(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::prism::tests::{not_found, run_after_waiting};
    use crate::operations::{OperationSnapshot, OperationState};

    async fn generate(
        state: &AppState,
        pack: PackId,
        destination: &Path,
    ) -> Result<ServerPackRun, AppError> {
        let request = ServerPackRunRequest {
            options: ServerPackOptions {
                variant: ServerPackVariant::Embedded,
                memory_mb: 2048,
                confirm_third_party: true,
            },
            validate: false,
        };
        let packwiz = inventory::packwiz(state)?;
        let operation = state.operations.start(SERVER_PACK_RUN, Some(pack), true);
        let result = Box::pin(run(
            state,
            pack,
            destination,
            &request,
            &packwiz,
            &operation,
        ))
        .await;
        operation.finish(result)
    }

    /// app-configs-versoes-1: "Cancelar" vale também enquanto a geração espera outra tarefa.
    #[tokio::test]
    async fn cancelar_vale_enquanto_a_geracao_espera_a_trava() {
        let cancel = |state: &AppState, waiting: &OperationSnapshot| {
            state.operations.cancel(waiting.id).unwrap();
        };
        let (result, last) = run_after_waiting(generate, cancel, true).await;
        assert!(result.unwrap_err().is_cancelled());
        assert_eq!(last.state, OperationState::Cancelled);
    }

    /// app-configs-versoes-1: a pasta do pack é a de quando a trava chega, e não a de antes do
    /// diálogo.
    #[tokio::test]
    async fn pack_retirado_durante_a_espera_falha_com_o_codigo_certo() {
        let forget = |state: &AppState, waiting: &OperationSnapshot| {
            state.packs.forget(waiting.pack_id.unwrap()).unwrap();
        };
        let (result, last) = run_after_waiting(generate, forget, false).await;
        assert_eq!(result.unwrap_err().code, not_found());
        assert_eq!(last.error.unwrap().code, not_found());
    }

    #[test]
    fn nome_padrao_usa_pack_e_versao_sem_caracteres_perigosos() {
        let temp = tempfile::tempdir().unwrap();
        let mut manifest = PackManifest::new("Vale Sereno: o/melhor", "1.20.1");
        manifest.version = "1.4.2".into();
        std::fs::write(temp.path().join("pack.toml"), manifest.to_toml_string()).unwrap();
        assert_eq!(
            default_name(temp.path(), None),
            "Vale-Sereno--o-melhor-1.4.2-servidor.zip"
        );
        assert_eq!(
            default_name(&temp.path().join("nada"), None),
            "pack-servidor.zip"
        );
    }

    #[test]
    fn nome_padrao_pelo_link_usa_a_versao_publicada() {
        let temp = tempfile::tempdir().unwrap();
        let mut manifest = PackManifest::new("Vale Sereno", "1.20.1");
        manifest.version = "1.5.0".into();
        std::fs::write(temp.path().join("pack.toml"), manifest.to_toml_string()).unwrap();
        assert_eq!(
            default_name(temp.path(), Some("1.4.2")),
            "Vale-Sereno-1.4.2-servidor.zip"
        );
    }

    #[test]
    fn detalhe_do_erro_sai_sem_a_pasta_do_usuario() {
        let dir = tempfile::tempdir().unwrap();
        let state = crate::state::tests::test_state(dir.path());
        let error = AppError::internal("falha").with_detail(
            "falha ao copiar /home/fulano/.local/share/warden/cache/tmp/server-pack-1/mods/a.jar",
        );
        let detail = redacted(&state, error).detail.unwrap();
        assert!(!detail.contains("fulano"), "{detail}");
        assert!(detail.contains("<usuário>"), "{detail}");
        assert!(detail.contains("mods/a.jar"), "{detail}");
    }

    #[test]
    fn faixa_do_java_segue_a_politica_e_fixa_o_forge_antigo() {
        let forge = |minecraft: &str, version: &str| {
            GameSpec::new(
                minecraft,
                LoaderSpec::Forge {
                    version: version.into(),
                },
            )
            .unwrap()
        };
        assert_eq!(
            java_range(&forge("1.12.2", "14.23.5.2860")),
            JavaRange {
                min: 8,
                max: Some(8)
            }
        );
        let modern = java_range(&forge("1.20.1", "47.3.0"));
        assert_eq!(modern.min, 17);
        assert_eq!(modern.max, None);
        let fabric = java_range(
            &GameSpec::new(
                "1.21.1",
                LoaderSpec::Fabric {
                    version: "0.16.5".into(),
                },
            )
            .unwrap(),
        );
        assert_eq!(fabric.min, 21);
    }

    /// Um "java" que abre outro processo (o "neto"), grava o pid dele em `neto.pid` na pasta de
    /// trabalho e fica esperando.
    #[cfg(target_os = "linux")]
    fn java_with_child(dir: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let java = dir.join("java-falso.sh");
        let script = "#!/bin/sh\nsleep 30 &\necho $! > neto.tmp\nmv neto.tmp neto.pid\n\
                      echo pronto\nwait\n";
        std::fs::write(&java, script).unwrap();
        std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
        java
    }

    /// Espera o neto morrer (zumbi conta como morto).
    #[cfg(target_os = "linux")]
    async fn assert_child_dies(dir: &Path) {
        let pid = std::fs::read_to_string(dir.join("neto.pid")).unwrap();
        let stat = format!("/proc/{}/stat", pid.trim());
        let alive = || {
            std::fs::read_to_string(&stat).is_ok_and(|stat| {
                stat.rsplit_once(')')
                    .is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z'))
            })
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while alive() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("o processo aberto pelo instalador ficou vivo");
    }

    /// t-processos-3: o que o instalador abriu morre junto com ele.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn cancelar_encerra_o_installer_do_pacote_e_o_que_ele_abriu() {
        let dir = tempfile::tempdir().unwrap();
        let state = crate::state::tests::test_state(dir.path());
        let java = java_with_child(dir.path());
        let java = JavaRuntime {
            launcher: java.clone(),
            java,
            major: 17,
        };
        let link = Url::parse("http://127.0.0.1/pack.toml").unwrap();
        let operation = state.operations.start(SERVER_PACK_RUN, None, true);
        let cancel_when_open = async {
            while !dir.path().join("neto.pid").exists() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            operation.token().cancel();
        };
        let (result, ()) = tokio::join!(
            install_mods(dir.path(), &java, &link, &operation),
            cancel_when_open
        );
        assert!(result.unwrap_err().is_cancelled());
        assert_child_dies(dir.path()).await;
    }
}
