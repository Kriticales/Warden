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
    // Uma volta de versão interrompida pode ter deixado uma pasta com o nome provisório. A
    // procura lê todas as pastas do pack, por isso vai para uma tarefa à parte.
    let recovery = app.clone();
    tauri::async_runtime::spawn(async move {
        match recover_folder_names(&recovery.state::<AppState>(), pack_id).await {
            Ok(true) => notify_changed(&recovery, pack_id, Vec::new()),
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "pasta com o nome provisório continua assim"),
        }
    });
    state.watchers.start(
        pack_id,
        &root,
        state.locks.ledger(),
        WatchConfig::default(),
        Box::new(move |pack, areas| notify_external(&app, pack, areas)),
    )
}

/// Devolve o nome às pastas que uma troca de caixa interrompida deixou com o nome provisório;
/// `true` se alguma voltou. A trava de escrita só é pedida quando há sobra, e então espera: uma
/// volta em curso passa por esse nome. A procura e a renomeação leem o disco fora da thread da
/// interface.
pub(crate) async fn recover_folder_names(
    state: &AppState,
    pack_id: PackId,
) -> Result<bool, AppError> {
    let root = pack_root(state, pack_id)?;
    let found = off_thread(move || !warden_versioning::interrupted_case_renames(&root).is_empty());
    if !found.await? {
        return Ok(false);
    }
    let _lock = state.locks.write(pack_id).await;
    let root = pack_root(state, pack_id)?;
    off_thread(move || warden_versioning::finish_interrupted_case_renames(&root)).await
}

async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| AppError::internal(format!("nome das pastas do pack: {error}")))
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::commands::inventory::tests::{packwiz_binary, registered_pack, test_packwiz};
    use crate::state::tests::test_state;

    /// A procura lê a pasta inteira e roda a cada abertura de pack: fica na tarefa à parte, e
    /// sem sobra não espera nem atrasa quem usa a trava.
    #[tokio::test]
    async fn sem_pasta_com_o_nome_provisorio_a_procura_nao_pede_a_trava() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, _root) = registered_pack(&state, dir.path(), &cli, 0).await;
        let _held = state.locks.write(id).await;

        let found = tokio::time::timeout(Duration::from_secs(30), recover_folder_names(&state, id))
            .await
            .expect("a procura sem sobra esperou a trava do pack");

        assert!(!found.unwrap());
    }
}
