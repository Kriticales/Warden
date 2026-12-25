//! Contrato IPC da instância pronta para o Prism (E-04; ARCHITECTURE §12.3). O destino só vem
//! do diálogo Rust; a chave da CurseForge nunca passa pela interface.
#![allow(clippy::needless_pass_by_value)]

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_opener::OpenerExt as _;
use warden_core::{CancellationToken, PackId};
use warden_export::{ExportSource, PrismAnalysis, PrismOptions, PrismResult, PrismServices};
use warden_http::{HttpClient, HttpConfig};
use warden_instance::DownloadCache;
use warden_packwiz::PackManifest;

use super::inventory::{self, pack_root};
use crate::error::AppError;
use crate::operations::OperationKind;
use crate::state::AppState;

const PRISM_RUN: OperationKind = OperationKind::new("export.prism");

/// Em build de debug, o E2E troca o diálogo nativo pelo caminho escrito neste arquivo (o mesmo
/// mecanismo de `export_run`).
#[cfg(debug_assertions)]
const E2E_PICK_FOLDER_ENV: &str = "WARDEN_E2E_PICK_FOLDER";

/// Arquivos gerados nesta sessão: "Mostrar arquivo" só abre um destes (ARCHITECTURE §20).
static GENERATED: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

fn services(state: &AppState) -> Result<PrismServices, AppError> {
    let curseforge = inventory::curseforge(state)?;
    let http = HttpClient::new(HttpConfig::for_version(env!("CARGO_PKG_VERSION")))
        .map_err(|error| AppError::from_domain(&error))?;
    let cache = DownloadCache::open(&state.paths.downloads_cache_dir())
        .map_err(|error| AppError::from_domain(&error))?;
    let services = PrismServices::new(
        http,
        Some(curseforge),
        state.modrinth.clone(),
        Arc::new(cache),
    );
    // A CDN da CurseForge simulada dos testes, no mesmo servidor da API.
    #[cfg(test)]
    let services = PrismServices {
        cdn_download_base: state
            .tests
            .curseforge_base
            .as_deref()
            .map(warden_http::Url::parse)
            .transpose()
            .map_err(|error| AppError::internal(error.to_string()))?,
        ..services
    };
    Ok(services)
}

/// O que a geração vai fazer: contagens, mods bloqueados com a troca possível e arquivos de
/// terceiros que pedem confirmação. Só consulta as APIs; não baixa nem grava.
#[tauri::command]
#[specta::specta]
pub(crate) async fn prism_analyze(
    state: State<'_, AppState>,
    pack_id: PackId,
    source: ExportSource,
) -> Result<PrismAnalysis, AppError> {
    analyze_impl(&state, pack_id, &source).await
}

pub(crate) async fn analyze_impl(
    state: &AppState,
    pack_id: PackId,
    source: &ExportSource,
) -> Result<PrismAnalysis, AppError> {
    let files = {
        let _lock = state.locks.read(pack_id).await;
        warden_export::read_source(&pack_root(state, pack_id)?, source)
            .map_err(|error| AppError::from_domain(&error))?
    };
    warden_export::analyze_prism_files(&files, &services(state)?, &CancellationToken::new())
        .await
        .map_err(|error| AppError::from_domain(&error))
}

/// Abre o diálogo de destino e gera o `.mrpack`. `None` = a pessoa desistiu do diálogo.
#[tauri::command]
#[specta::specta]
pub(crate) async fn prism_run(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    pack_id: PackId,
    source: ExportSource,
    options: PrismOptions,
) -> Result<Option<PrismResult>, AppError> {
    let root = pack_root(&state, pack_id)?;
    let Some(destination) = pick_destination(&app, &window, &default_name(&root)).await? else {
        return Ok(None);
    };
    if !destination.is_absolute() {
        return Err(AppError::internal("o diálogo devolveu um caminho relativo"));
    }
    run_impl(&state, pack_id, &source, &options, &destination)
        .await
        .map(Some)
}

/// A geração inteira, como uma operação. A trava do pack só dura a cópia dele: as lojas e os
/// downloads vêm depois (ADR-0078).
pub(crate) async fn run_impl(
    state: &AppState,
    pack_id: PackId,
    source: &ExportSource,
    options: &PrismOptions,
    destination: &Path,
) -> Result<PrismResult, AppError> {
    let operation = state.operations.start(PRISM_RUN, Some(pack_id), true);
    let token = operation.token();
    let failed = |error: warden_export::Error| {
        if token.is_cancelled() {
            AppError::cancelled()
        } else {
            AppError::from_domain(&error)
        }
    };
    let result = async {
        let services = services(state)?;
        let packwiz = inventory::packwiz(state)?;
        let staging = state.paths.cache_dir().join("staging");
        let staged = {
            let _lock = state.locks.read_cancellable(pack_id, &operation).await?;
            let root = pack_root(state, pack_id)?;
            warden_export::stage_prism(&root, source, destination, &staging, &packwiz, token)
                .await
                .map_err(failed)?
        };
        let result = warden_export::finish_prism(staged, &services, options, &operation, token)
            .await
            .map_err(failed)?;
        GENERATED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(result.path.clone());
        Ok(result)
    }
    .await;
    operation.finish(result)
}

/// "Mostrar arquivo": só aceita arquivos que `prism_run` gerou nesta sessão.
#[tauri::command]
#[specta::specta]
pub(crate) fn prism_reveal(app: AppHandle, path: PathBuf) -> Result<(), AppError> {
    let known = GENERATED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(&path);
    if !known {
        return Err(AppError::internal(
            "caminho que não é uma instância gerada nesta sessão",
        ));
    }
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|error| AppError::internal(format!("mostrar o arquivo: {error}")))
}

/// `<pack>-<versão>-prism.mrpack`, só com caracteres seguros para nome de arquivo.
fn default_name(root: &Path) -> String {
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
        |m| (clean(&m.name), clean(&m.version)),
    );
    let name = if name.is_empty() {
        "pack".to_owned()
    } else {
        name
    };
    if version.is_empty() {
        format!("{name}-prism.mrpack")
    } else {
        format!("{name}-{version}-prism.mrpack")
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
        .set_title("Salvar a instância pronta para o Prism")
        .add_filter("Instância do Prism (.mrpack)", &["mrpack"])
        .set_file_name(file_name)
        .save_file(move |picked| {
            let _ = sender.send(picked.and_then(|path| path.as_path().map(Path::to_path_buf)));
        });
    receiver
        .await
        .map_err(|error| AppError::internal(error.to_string()))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Duration;

    use super::*;
    use crate::operations::tests::channel_registry;
    use crate::operations::{OperationSnapshot, OperationState};

    /// Uma geração que está na fila da trava do pack, porque outra tarefa o está gravando:
    /// roda `while_waiting` nesse momento, solta a trava e devolve o resultado da geração com o
    /// último retrato da operação em Tarefas.
    pub(crate) async fn run_after_waiting<T>(
        run: impl AsyncFnOnce(&AppState, PackId, &Path) -> Result<T, AppError>,
        while_waiting: impl FnOnce(&AppState, &OperationSnapshot),
        keep_lock: bool,
    ) -> (Result<T, AppError>, OperationSnapshot) {
        let dir = tempfile::tempdir().unwrap();
        let mut state = crate::state::tests::test_state(dir.path());
        let (registry, mut notices) = channel_registry();
        state.operations = registry;
        let pack = crate::commands::modpacks::tests::register_pack(&state, dir.path());
        let destination = dir.path().join("vale.mrpack");

        let mut held = Some(state.locks.write(pack).await);
        let waiting = async {
            loop {
                let notice = notices.recv().await.unwrap();
                if notice.state == OperationState::WaitingForLock {
                    break notice.id;
                }
            }
        };
        let interrupt = async {
            let id = waiting.await;
            while_waiting(&state, &state.operations.get(id).unwrap());
            if !keep_lock {
                held.take();
            }
            id
        };
        let both = async { tokio::join!(run(&state, pack, &destination), interrupt) };
        let (result, id) = tokio::time::timeout(Duration::from_secs(10), both)
            .await
            .expect("a geração não saiu da fila da trava");
        let last = state.operations.get(id).unwrap();
        (result, last)
    }

    async fn run(
        state: &AppState,
        pack: PackId,
        destination: &Path,
    ) -> Result<PrismResult, AppError> {
        let options = PrismOptions::default();
        Box::pin(run_impl(
            state,
            pack,
            &ExportSource::Current,
            &options,
            destination,
        ))
        .await
    }

    /// app-configs-versoes-3: "Cancelar" vale também enquanto a geração espera outra tarefa.
    #[tokio::test]
    async fn cancelar_vale_enquanto_a_geracao_espera_a_trava() {
        let cancel = |state: &AppState, waiting: &OperationSnapshot| {
            state.operations.cancel(waiting.id).unwrap();
        };
        let (result, last) = run_after_waiting(run, cancel, true).await;
        assert!(result.unwrap_err().is_cancelled());
        assert_eq!(last.state, OperationState::Cancelled);
    }

    /// app-configs-versoes-3: a pasta do pack é a de quando a trava chega, e a falha aparece em
    /// Tarefas com o código dela.
    #[tokio::test]
    async fn pack_retirado_durante_a_espera_falha_com_o_codigo_certo() {
        let forget = |state: &AppState, waiting: &OperationSnapshot| {
            state.packs.forget(waiting.pack_id.unwrap()).unwrap();
        };
        let (result, last) = run_after_waiting(run, forget, false).await;
        let error = result.unwrap_err();
        assert_eq!(error.code, not_found());
        assert_eq!(last.error.unwrap().code, not_found());
    }

    pub(crate) fn not_found() -> crate::error::ErrorCode {
        AppError::new(warden_project::ProjectErrorCode::PackNotFound).code
    }

    #[test]
    fn nome_padrao_usa_pack_e_versao_sem_caracteres_perigosos() {
        let temp = tempfile::tempdir().unwrap();
        let mut manifest = PackManifest::new("Meu Pack: o/melhor", "1.21.1");
        manifest.version = "1.2.0".into();
        std::fs::write(temp.path().join("pack.toml"), manifest.to_toml_string()).unwrap();
        assert_eq!(
            default_name(temp.path()),
            "Meu-Pack--o-melhor-1.2.0-prism.mrpack"
        );
        assert_eq!(default_name(&temp.path().join("nada")), "pack-prism.mrpack");
    }
}
