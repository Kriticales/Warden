//! Vigia de mudanças externas do pack aberto (A-05; ARCHITECTURE §15).

#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use tauri::{AppHandle, Manager as _, State};
use tauri_specta::Event;
use warden_core::PackId;
use warden_project::watch::WatchConfig;

use crate::commands::inventory::{notify_changed, pack_root};
use crate::error::AppError;
use crate::events::{PackArea, PackChanged};
use crate::state::AppState;

/// Começa a vigiar a pasta do pack (a tela do pack chama ao abrir). Mudanças feitas por outros
/// programas chegam como `pack-changed` com `external: true`. Chamadas repetidas contam
/// aberturas: o vigia só para quando todas pedirem `pack_watch_stop`.
#[tauri::command]
#[specta::specta]
pub(crate) fn pack_watch_start(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<(), AppError> {
    let root = pack_root(&state, pack_id)?;
    // Só quando uma volta de versão interrompida deixou uma pasta com o nome provisório: aí o
    // nome é devolvido numa tarefa à parte, com a trava de escrita.
    if !warden_versioning::interrupted_case_renames(&root).is_empty() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            match recover_folder_names(&app.state::<AppState>(), pack_id).await {
                Ok(true) => notify_changed(&app, pack_id, Vec::new()),
                Ok(false) => {}
                Err(error) => tracing::warn!(%error, "pasta com o nome provisório continua assim"),
            }
        });
    }
    state.watchers.start(
        pack_id,
        &root,
        state.locks.ledger(),
        WatchConfig::default(),
        Box::new(move |pack, areas| notify_external(&app, pack, areas)),
    )
}

/// Devolve o nome às pastas que uma troca de caixa interrompida deixou com o nome provisório;
/// `true` se alguma voltou. Espera a trava de escrita: uma volta em curso passa por esse nome.
pub(crate) async fn recover_folder_names(
    state: &AppState,
    pack_id: PackId,
) -> Result<bool, AppError> {
    let _lock = state.locks.write(pack_id).await;
    let root = pack_root(state, pack_id)?;
    Ok(warden_versioning::finish_interrupted_case_renames(&root))
}

/// Para de vigiar a pasta do pack (a tela do pack chama ao sair).
#[tauri::command]
#[specta::specta]
pub(crate) fn pack_watch_stop(state: State<'_, AppState>, pack_id: PackId) {
    state.watchers.stop(pack_id);
}

/// Avisa a interface de que o pack mudou por fora do Warden.
fn notify_external(app: &AppHandle, pack_id: PackId, areas: Vec<PackArea>) {
    let event = PackChanged {
        pack_id,
        areas,
        external: true,
    };
    if let Err(error) = event.emit(app) {
        tracing::warn!(%error, "não foi possível avisar a interface da mudança externa");
    }
}
