//! Contrato IPC dos formatos de outros launchers (E-02; SPEC T19): `.mrpack` e zip da
//! CurseForge. Dois comandos: `export_format_analyze` (o que o formato perde, o que pede
//! decisão e o que impede) e `export_format_run` (gera, valida e grava; o destino só vem do
//! diálogo Rust). "Abrir pasta" do resultado reaproveita `export_reveal`.
#![allow(clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};

use secrecy::{ExposeSecret as _, SecretString};
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt as _;
use warden_core::{CancellationToken, PackId};
use warden_curseforge::CurseforgeClient;
use warden_export::{
    ExportSource, FormatAnalysis, FormatChoices, FormatExportResult, LauncherFormat, Lookups,
};
use warden_secrets::SecretKind;

#[cfg(debug_assertions)]
use super::export::E2E_PICK_FOLDER_ENV;
use super::export::{pack_path, remember_export};
use super::inventory;
use crate::error::AppError;
use crate::operations::OperationKind;
use crate::state::AppState;

const EXPORT_FORMAT_RUN: OperationKind = OperationKind::new("export.formatRun");

fn domain(error: &warden_export::Error) -> AppError {
    AppError::from_domain(error)
}

/// A chave da CurseForge e o cliente dela (o mesmo do inventário); `None` sem chave (a
/// conferência da distribuição fica de fora e a tela avisa).
fn curseforge(
    state: &AppState,
) -> Result<(Option<SecretString>, Option<CurseforgeClient>), AppError> {
    let key = state
        .secrets
        .get(SecretKind::Curseforge)
        .map_err(|error| AppError::from_domain(&error))?
        .filter(|key| !key.expose_secret().trim().is_empty());
    let client = match key {
        Some(_) => Some(inventory::curseforge(state)?),
        None => None,
    };
    Ok((key, client))
}

/// Lê o pack para o formato: o que se perde, o que pede decisão e o que impede de gerar.
/// Não escreve nada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn export_format_analyze(
    state: State<'_, AppState>,
    pack_id: PackId,
    source: ExportSource,
    format: LauncherFormat,
) -> Result<FormatAnalysis, AppError> {
    analyze_impl(&state, pack_id, &source, format).await
}

pub(crate) async fn analyze_impl(
    state: &AppState,
    pack_id: PackId,
    source: &ExportSource,
    format: LauncherFormat,
) -> Result<FormatAnalysis, AppError> {
    let files = {
        let _lock = state.locks.read(pack_id).await;
        warden_export::read_source(&pack_path(state, pack_id)?, source)
            .map_err(|error| domain(&error))?
    };
    let (_, client) = curseforge(state)?;
    let lookups = Lookups {
        modrinth: &state.modrinth,
        curseforge: client.as_ref(),
    };
    warden_export::analyze_format_files(&files, format, &lookups, &CancellationToken::new())
        .await
        .map_err(|error| domain(&error))
}

/// Abre o diálogo nativo, gera o arquivo, confere e grava. `None` = a pessoa desistiu do
/// diálogo.
#[tauri::command]
#[specta::specta]
pub(crate) async fn export_format_run(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    pack_id: PackId,
    source: ExportSource,
    format: LauncherFormat,
    choices: FormatChoices,
) -> Result<Option<FormatExportResult>, AppError> {
    let Some(destination) = pick_destination(&app, &window, format).await? else {
        return Ok(None);
    };
    if !destination.is_absolute() {
        return Err(AppError::internal("o diálogo devolveu um caminho relativo"));
    }
    run_impl(&state, pack_id, &source, format, &choices, &destination)
        .await
        .map(Some)
}

/// A geração inteira, como uma operação. A trava do pack só dura a cópia dele: as lojas e os
/// jars que o packwiz baixa vêm depois (ADR-0078).
pub(crate) async fn run_impl(
    state: &AppState,
    pack_id: PackId,
    source: &ExportSource,
    format: LauncherFormat,
    choices: &FormatChoices,
    destination: &Path,
) -> Result<FormatExportResult, AppError> {
    let operation = state
        .operations
        .start(EXPORT_FORMAT_RUN, Some(pack_id), true);
    let token = operation.token();
    let failed = |error: warden_export::Error| {
        if token.is_cancelled() {
            AppError::cancelled()
        } else {
            domain(&error)
        }
    };
    let result = async {
        let packwiz = inventory::packwiz(state)?;
        let (key, client) = curseforge(state)?;
        let lookups = Lookups {
            modrinth: &state.modrinth,
            curseforge: client.as_ref(),
        };
        let staging = state.paths.cache_dir().join("staging");
        let staged = {
            let _lock = state.locks.read_cancellable(pack_id, &operation).await?;
            let root = pack_path(state, pack_id)?;
            warden_export::stage_format(&root, source, destination, &staging, &packwiz, token)
                .await
                .map_err(failed)?
        };
        let result = warden_export::finish_format(
            staged,
            format,
            choices,
            &packwiz,
            key.as_ref(),
            &lookups,
            token,
        )
        .await
        .map_err(failed)?;
        remember_export(&result.path);
        Ok(result)
    }
    .await;
    operation.finish(result)
}

/// Diálogo nativo "Salvar como". `None` = a pessoa desistiu.
async fn pick_destination(
    app: &AppHandle,
    window: &WebviewWindow,
    format: LauncherFormat,
) -> Result<Option<PathBuf>, AppError> {
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os(E2E_PICK_FOLDER_ENV).filter(|value| !value.is_empty()) {
        let picked = std::fs::read_to_string(&file).unwrap_or_default();
        let picked = picked.trim();
        return Ok((!picked.is_empty()).then(|| PathBuf::from(picked)));
    }
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let dialog = app.dialog().file().set_parent(window);
    let (title, label, name) = match format {
        LauncherFormat::Mrpack => (
            "Salvar arquivo .mrpack do pack",
            "Modpack do Modrinth",
            "pack.mrpack",
        ),
        LauncherFormat::Curseforge => (
            "Salvar arquivo .zip da CurseForge",
            "Arquivo ZIP",
            "pack.zip",
        ),
    };
    dialog
        .set_title(title)
        .add_filter(label, &[format.extension()])
        .set_file_name(name)
        .save_file(move |picked| {
            let _ = sender.send(picked.and_then(|path| path.as_path().map(PathBuf::from)));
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

    async fn run(
        state: &AppState,
        pack: PackId,
        destination: &Path,
    ) -> Result<FormatExportResult, AppError> {
        let choices = FormatChoices::default();
        Box::pin(run_impl(
            state,
            pack,
            &ExportSource::Current,
            LauncherFormat::Mrpack,
            &choices,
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

    /// app-configs-versoes-3: a falha antes de gerar aparece em Tarefas com o código dela, e não
    /// como erro interno.
    #[tokio::test]
    async fn pack_retirado_durante_a_espera_falha_com_o_codigo_certo() {
        let forget = |state: &AppState, waiting: &OperationSnapshot| {
            state.packs.forget(waiting.pack_id.unwrap()).unwrap();
        };
        let (result, last) = run_after_waiting(run, forget, false).await;
        assert_eq!(result.unwrap_err().code, not_found());
        assert_eq!(last.error.unwrap().code, not_found());
    }
}
