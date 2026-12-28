//! Notas e grupos dos mods (SPEC T31, ADR-0044). Só disco, sob a trava do pack.

#![allow(clippy::needless_pass_by_value)] // contrato Tauri: argumentos por valor

use tauri::{AppHandle, State};
use warden_core::PackId;
use warden_project::annotations::{self, Annotations, Edit};
use warden_project::inventory::read_inventory;

use super::inventory::{notify_changed, pack_root};
use crate::error::AppError;
use crate::events::PackArea;
use crate::operations::OperationKind;
use crate::state::AppState;

const EDIT: OperationKind = OperationKind::new("inventory.annotations");

/// Notas e grupos do pack. Um arquivo ilegível vem em `error`, sem falhar.
// pendente-na-ui: W-08 a lista de Mods recebe notas e grupos junto do inventário (ARCHITECTURE §21.4)
#[tauri::command]
#[specta::specta]
pub(crate) async fn annotations_get(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Annotations, AppError> {
    let _lock = state.locks.read(pack_id).await;
    let root = pack_root(&state, pack_id)?;
    let inventory = read_inventory(&root).map_err(|e| AppError::from_domain(&e))?;
    Ok(annotations::read(&root, &inventory.items))
}

async fn write(
    app: &AppHandle,
    state: &AppState,
    pack_id: PackId,
    edit: Edit,
) -> Result<Annotations, AppError> {
    let handle = state.operations.start(EDIT, Some(pack_id), false);
    let result = async {
        let _lock = state.locks.write_for(pack_id, &handle).await;
        let root = pack_root(state, pack_id)?;
        annotations::apply(&root, edit)
            .await
            .map_err(|e| AppError::from_domain(&e))
    }
    .await;
    let saved = handle.finish(result)?;
    notify_changed(app, pack_id, vec![PackArea::History, PackArea::Inventory]);
    Ok(saved)
}

/// Grava a nota de um item (até 200 caracteres; vazia apaga).
#[tauri::command]
#[specta::specta]
pub(crate) async fn annotation_set_note(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
    note: String,
) -> Result<Annotations, AppError> {
    write(&app, &state, pack_id, Edit::Note { path, note }).await
}

/// Cria um grupo vazio (nome de até 32 caracteres, sem repetir).
#[tauri::command]
#[specta::specta]
pub(crate) async fn groups_create(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    name: String,
) -> Result<Annotations, AppError> {
    write(&app, &state, pack_id, Edit::Create(name)).await
}

/// Renomeia um grupo.
// pendente-na-ui: W-08 falta o desenho do que o clique em Renomear abre
#[tauri::command]
#[specta::specta]
pub(crate) async fn groups_rename(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    id: String,
    name: String,
) -> Result<Annotations, AppError> {
    write(&app, &state, pack_id, Edit::Rename { id, name }).await
}

/// Apaga um grupo; os mods continuam no pack.
// pendente-na-ui: W-08 falta o desenho da confirmação de Apagar
#[tauri::command]
#[specta::specta]
pub(crate) async fn groups_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    id: String,
) -> Result<Annotations, AppError> {
    write(&app, &state, pack_id, Edit::Delete(id)).await
}

/// "Pôr no grupo": põe (`checked`) ou tira os itens de um grupo, numa gravação só.
#[tauri::command]
#[specta::specta]
pub(crate) async fn items_set_groups(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
    id: String,
    checked: bool,
) -> Result<Annotations, AppError> {
    write(
        &app,
        &state,
        pack_id,
        Edit::Membership { paths, id, checked },
    )
    .await
}
