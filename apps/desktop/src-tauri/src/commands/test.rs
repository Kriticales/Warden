//! Comandos do domínio `test` (ARCHITECTURE §4.1; SPEC T13; ROADMAP L-04).
//!
//! - `test_start`: testa o pack (operação `test.start`); o canal recebe etapas, progresso,
//!   avisos e as linhas do console; volta quando o jogo fecha, com a sessão gravada.
//! - `test_stop`: "Parar jogo" (ou cancelar a preparação).
//! - `test_game_state` e `test_live_console`: o jogo aberto agora e o console dele (para a
//!   interface se reencontrar com o teste depois de recarregar).
//! - `test_sessions_list`, `test_session_get`, `test_session_save_log`, `test_artifact_open`:
//!   sessões anteriores, o console gravado, "Salvar em arquivo…" e "Abrir crash report".
//! - `instance_reveal_folder`, `instance_worlds_list`, `instance_delete_worlds`: o grupo
//!   "Instância de teste" do menu ▾ (Recriar instância é o `instance_recreate` da P1-08).
//! - `test_quit_app`: "Fechar o Warden" confirmado com o jogo aberto (CA-T13-07).
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_opener::OpenerExt as _;
use tauri_specta::Event as _;
use warden_core::PackId;
use warden_instance::InstanceDirs;

use crate::commands::pack_meta::{saves_dir, server_dir, server_worlds, subdirs};
use crate::error::{AppError, AppErrorCode};
use crate::events::{GameState, OperationEvent};
use crate::state::AppState;
use crate::test_session::{
    ConsoleLine, QUIT_WAIT, TestRequest, TestSessionSummary, TestSink, read_output_log,
    run_test, session_dir, session_game_dir, sessions_of,
};

/// Em build de debug, o E2E troca o diálogo de salvar (que o `WebDriver` não alcança) pelo
/// caminho escrito neste arquivo.
const E2E_SAVE_FILE_ENV: &str = "WARDEN_E2E_SAVE_FILE";

/// Testa o pack. Volta quando o jogo fecha, com a sessão gravada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn test_start(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    request: TestRequest,
    on_event: Channel<OperationEvent>,
) -> Result<TestSessionSummary, AppError> {
    let emitter = app.clone();
    let sink = TestSink {
        events: Arc::new(move |event| {
            // A interface pode ter recarregado; o teste continua e o console fica no backend.
            let _ = on_event.send(event);
        }),
        game_state: Arc::new(move |game: &GameState| {
            if let Err(error) = game.clone().emit(&emitter) {
                tracing::warn!(%error, "evento game-state não enviado");
            }
        }),
    };
    run_test(&state, pack_id, request, sink).await
}

/// "Parar jogo" (ou cancelar a preparação). Volta quando o jogo saiu (até 5 s, CA-T13-02).
#[tauri::command]
#[specta::specta]
pub(crate) async fn test_stop(state: State<'_, AppState>, pack_id: PackId) -> Result<(), AppError> {
    state.tests.stop(pack_id).await
}

/// O jogo aberto (ou em preparação) no Warden, se houver.
#[tauri::command]
#[specta::specta]
pub(crate) fn test_game_state(state: State<'_, AppState>) -> Option<GameState> {
    state.tests.current()
}

/// As linhas do console do teste aberto do pack (vazio sem teste aberto).
#[tauri::command]
#[specta::specta]
pub(crate) fn test_live_console(state: State<'_, AppState>, pack_id: PackId) -> Vec<ConsoleLine> {
    state.tests.live_console(pack_id)
}

/// As sessões gravadas do pack, da mais nova para a mais antiga.
#[tauri::command]
#[specta::specta]
pub(crate) async fn test_sessions_list(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Vec<TestSessionSummary>, AppError> {
    state
        .packs
        .get(pack_id)
        .map_err(|error| AppError::from_domain(&error))?;
    let paths = state.paths.clone();
    blocking(move || sessions_of(&paths, pack_id)).await
}

/// Uma sessão gravada com o console dela.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TestSessionView {
    /// O resumo.
    pub(crate) summary: TestSessionSummary,
    /// As últimas linhas do `output.log` (até 50 000).
    pub(crate) lines: Vec<ConsoleLine>,
    /// Se o começo do log ficou de fora.
    pub(crate) truncated: bool,
}

/// Uma sessão gravada com o console. Erros: `app.TEST_SESSION_NOT_FOUND`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn test_session_get(
    state: State<'_, AppState>,
    pack_id: PackId,
    session_id: String,
) -> Result<TestSessionView, AppError> {
    let paths = state.paths.clone();
    blocking(move || {
        let dir = session_dir(&paths, pack_id, &session_id)?;
        let record = dir.read_record().map_err(|_| {
            AppError::new(AppErrorCode::TestSessionNotFound).with_param("sessionId", &session_id)
        })?;
        let (lines, truncated) = read_output_log(&dir.output_log())
            .map_err(|error| AppError::internal(format!("ler o output.log: {error}")))?;
        Ok(TestSessionView {
            summary: TestSessionSummary::from_record(&session_id, &record),
            lines,
            truncated,
        })
    })
    .await
}

/// "Salvar em arquivo…": copia o log completo da sessão para onde o usuário escolher.
/// Devolve o caminho gravado (`None` = desistiu).
#[tauri::command]
#[specta::specta]
pub(crate) async fn test_session_save_log(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    pack_id: PackId,
    session_id: String,
) -> Result<Option<String>, AppError> {
    let dir = session_dir(&state.paths, pack_id, &session_id)?;
    let source = dir.output_log();
    let Some(destination) = pick_save_file(&app, &window, &session_id).await? else {
        return Ok(None);
    };
    blocking(move || {
        std::fs::copy(&source, &destination)
            .map_err(|error| AppError::internal(format!("salvar o log do teste: {error}")))?;
        Ok(Some(destination.display().to_string()))
    })
    .await
}

async fn pick_save_file(
    app: &AppHandle,
    window: &WebviewWindow,
    session_id: &str,
) -> Result<Option<PathBuf>, AppError> {
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os(E2E_SAVE_FILE_ENV).filter(|value| !value.is_empty()) {
        let picked = std::fs::read_to_string(&file).unwrap_or_default();
        let picked = picked.trim();
        return Ok((!picked.is_empty()).then(|| PathBuf::from(picked)));
    }
    #[cfg(not(debug_assertions))]
    let _ = E2E_SAVE_FILE_ENV;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_parent(window)
        .set_title("Salvar o console do teste")
        .add_filter("Log", &["log", "txt"])
        .set_file_name(format!("teste-{session_id}.log"))
        .save_file(move |picked| {
            let _ = sender.send(picked.and_then(|path| path.as_path().map(Path::to_path_buf)));
        });
    receiver
        .await
        .map_err(|error| AppError::internal(error.to_string()))
}

/// Abre um crash report (ou `hs_err_pid`) da sessão no programa padrão. `path` é relativo à
/// pasta do jogo, como no resumo. Erros: `app.TEST_ARTIFACT_INVALID`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn test_artifact_open(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    session_id: String,
    path: String,
) -> Result<(), AppError> {
    let paths = state.paths.clone();
    let file = blocking(move || {
        let dir = session_dir(&paths, pack_id, &session_id)?;
        let record = dir.read_record().map_err(|_| {
            AppError::new(AppErrorCode::TestSessionNotFound).with_param("sessionId", &session_id)
        })?;
        let summary = TestSessionSummary::from_record(&session_id, &record);
        let known = summary
            .crash_reports
            .iter()
            .chain(&summary.hs_err_files)
            .any(|artifact| *artifact == path);
        let invalid = || AppError::new(AppErrorCode::TestArtifactInvalid).with_param("path", &path);
        if !known {
            return Err(invalid());
        }
        let game_dir = session_game_dir(&paths, pack_id, &dir, summary.mode);
        let file = warden_core::resolve_inside(&game_dir, &path).map_err(|_| invalid())?;
        if !file.is_file() {
            return Err(invalid());
        }
        Ok(file)
    })
    .await?;
    app.opener()
        .open_path(file.to_string_lossy(), None::<&str>)
        .map_err(|error| AppError::internal(format!("abrir o crash report: {error}")))
}

/// "Abrir pasta da instância de teste". Erros: `app.TEST_INSTANCE_MISSING`.
#[tauri::command]
#[specta::specta]
pub(crate) fn instance_reveal_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<(), AppError> {
    state
        .packs
        .get(pack_id)
        .map_err(|error| AppError::from_domain(&error))?;
    let game_dir = InstanceDirs::for_pack(&state.paths, pack_id).game_dir;
    if !game_dir.is_dir() {
        return Err(AppError::new(AppErrorCode::TestInstanceMissing));
    }
    app.opener()
        .open_path(game_dir.to_string_lossy(), None::<&str>)
        .map_err(|error| AppError::internal(format!("abrir a pasta da instância: {error}")))
}

/// De onde veio um mundo de teste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TestWorldOrigin {
    /// Criado no jogo: uma pasta de `minecraft/saves/`.
    Game,
    /// Criado no teste com servidor: uma pasta com `level.dat` em `server/`.
    Server,
}

/// Um mundo da instância de teste.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TestWorld {
    /// O nome da pasta; no servidor, pode ser um caminho (`mundos/um`).
    pub(crate) name: String,
    /// De onde ele veio.
    pub(crate) origin: TestWorldOrigin,
}

/// Os mundos de teste da instância: os do jogo e depois o do teste com servidor, cada grupo em
/// ordem alfabética.
#[tauri::command]
#[specta::specta]
pub(crate) async fn instance_worlds_list(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Vec<TestWorld>, AppError> {
    let instance = state.paths.instance_dir(pack_id);
    blocking(move || {
        let found = worlds(&instance)?;
        Ok(found.into_iter().map(|(world, _)| world).collect())
    })
    .await
}

/// "Apagar mundos de teste…" (decisão D6): apaga os mundos que o `instance_worlds_list` mostra.
/// Recusado com o jogo ou o servidor local do pack aberto (`app.GAME_ALREADY_RUNNING`). Devolve
/// quantos mundos apagou.
#[tauri::command]
#[specta::specta]
pub(crate) async fn instance_delete_worlds(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<u32, AppError> {
    delete_worlds_impl(&state, pack_id).await
}

pub(crate) async fn delete_worlds_impl(state: &AppState, pack_id: PackId) -> Result<u32, AppError> {
    // Antes da trava, para responder na hora; e de novo com ela, porque um teste pode ter começado
    // durante a espera.
    state.tests.ensure_closed(pack_id)?;
    let _lock = state.locks.write(pack_id).await;
    state.tests.ensure_closed(pack_id)?;
    let instance = state.paths.instance_dir(pack_id);
    blocking(move || delete_worlds(&instance)).await
}

/// Os mundos de teste, com a pasta de cada um.
fn worlds(instance: &Path) -> Result<Vec<(TestWorld, PathBuf)>, AppError> {
    let read_error =
        |error: std::io::Error| AppError::internal(format!("ler os mundos de teste: {error}"));
    let saves = saves_dir(instance);
    let in_game = subdirs(&saves).map_err(read_error)?;
    let in_server = server_worlds(instance).map_err(read_error)?;
    let mut found = named_worlds(&saves, in_game, TestWorldOrigin::Game);
    found.extend(named_worlds(
        &server_dir(instance),
        in_server,
        TestWorldOrigin::Server,
    ));
    Ok(found)
}

/// As pastas de mundo de `base`, com o caminho a partir dela como nome, em ordem alfabética.
fn named_worlds(
    base: &Path,
    dirs: Vec<PathBuf>,
    origin: TestWorldOrigin,
) -> Vec<(TestWorld, PathBuf)> {
    let mut found: Vec<(TestWorld, PathBuf)> = dirs
        .into_iter()
        .map(|dir| {
            let relative = dir.strip_prefix(base).unwrap_or(&dir);
            let parts: Vec<_> = relative.iter().map(|part| part.to_string_lossy()).collect();
            let name = parts.join("/");
            (TestWorld { name, origin }, dir)
        })
        .collect();
    found.sort_by(|(a, _), (b, _)| a.name.cmp(&b.name));
    found
}

/// Apaga só as pastas dos mundos. O `state/server/` fica: ele guarda o que a cópia do pack pôs em
/// `server/`, e sem ele um mod que saísse do pack continuaria lá.
fn delete_worlds(instance: &Path) -> Result<u32, AppError> {
    let mut removed = 0u32;
    for (world, dir) in worlds(instance)? {
        std::fs::remove_dir_all(&dir).map_err(|error| {
            AppError::internal(format!("apagar o mundo {}: {error}", world.name))
        })?;
        removed += 1;
    }
    tracing::info!(removed, "mundos de teste apagados");
    Ok(removed)
}

/// "Fechar o Warden" confirmado com o jogo aberto: para o jogo, espera a sessão ser gravada
/// (até 10 s; o Job Object encerra o que sobrar quando o Warden sair) e fecha o app, depois de
/// uma gravação em curso num pack, se houver.
#[tauri::command]
#[specta::specta]
pub(crate) async fn test_quit_app(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    // O servidor local (L-09) fecha na hora: nenhum `java` do servidor fica órfão.
    state.servers.kill_all().await;
    let finished = state.tests.stop_all(QUIT_WAIT).await;
    tracing::info!(finished, "fechando o Warden depois de parar o jogo");
    super::quit::exit_when_done(&app, &state).await;
    Ok(())
}

/// Roda trabalho de disco fora da thread do IPC.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| AppError::internal(format!("tarefa do teste interrompida: {error}")))?
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;
    use crate::error::ErrorCode;
    use crate::events::{GamePhase, GameState};
    use crate::state::tests::test_state;

    /// Os mundos da instância, como a tela os recebe.
    fn listed(instance: &Path) -> Vec<(String, TestWorldOrigin)> {
        worlds(instance)
            .unwrap()
            .into_iter()
            .map(|(world, _)| (world.name, world.origin))
            .collect()
    }

    fn game_world(name: &str) -> (String, TestWorldOrigin) {
        (name.to_owned(), TestWorldOrigin::Game)
    }

    fn write(root: &Path, files: &[&str]) {
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
    }

    /// Um teste que começou enquanto a remoção esperava a trava do pack usa os mundos: a remoção
    /// confere de novo e recusa. Uma escrita em curso (recriar a instância, por exemplo) também
    /// segura a remoção.
    #[tokio::test]
    async fn apagar_mundos_espera_a_trava_e_confere_o_jogo_de_novo() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let pack = PackId::new();
        let instance = state.paths.instance_dir(pack);
        std::fs::create_dir_all(saves_dir(&instance).join("Mundo A")).unwrap();

        let copying = state.locks.read(pack).await;
        let mut delete = Box::pin(delete_worlds_impl(&state, pack));
        // Com a trava ocupada a remoção não termina: o limite só vence quando está certo.
        let early = tokio::time::timeout(Duration::from_millis(500), delete.as_mut()).await;
        assert!(early.is_err(), "não esperou a trava: {early:?}");
        let game = GameState {
            pack_id: pack,
            pack_name: "Vale".into(),
            state: GamePhase::Preparing,
            session_id: None,
            operation_id: None,
            profile: None,
            started_at_ms: 0,
        };
        let playing = state.tests.begin(game, Arc::new(|_| {})).unwrap();
        drop(copying);
        let error = delete.await.unwrap_err();
        assert_eq!(error.code, ErrorCode::App(AppErrorCode::GameAlreadyRunning));
        assert_eq!(listed(&instance), [game_world("Mundo A")]);

        drop(playing);
        assert_eq!(delete_worlds_impl(&state, pack).await.unwrap(), 1);
        assert!(listed(&instance).is_empty());
    }

    #[test]
    fn mundos_de_teste_listados_e_apagados() {
        let dir = tempfile::tempdir().unwrap();
        let instance = dir.path().join("instancia");
        let saves = saves_dir(&instance);
        assert!(listed(&instance).is_empty());
        std::fs::create_dir_all(saves.join("Mundo B").join("region")).unwrap();
        std::fs::create_dir_all(saves.join("Mundo A")).unwrap();
        std::fs::write(saves.join("solto.txt"), "x").unwrap();
        assert_eq!(
            listed(&instance),
            [game_world("Mundo A"), game_world("Mundo B")]
        );
        assert_eq!(delete_worlds(&instance).unwrap(), 2);
        assert!(listed(&instance).is_empty());
        assert!(saves.join("solto.txt").exists(), "só pastas de mundo");
    }

    /// O mundo do teste com servidor entra na lista, com a origem dele, e sai junto. O resto do
    /// servidor fica: a pasta com os mods e o `manifest.json` da cópia, que descreve o que há nela.
    #[tokio::test]
    async fn mundo_do_teste_com_servidor_listado_e_apagado() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let pack = PackId::new();
        let instance = state.paths.instance_dir(pack);
        write(
            &instance,
            &[
                "minecraft/saves/world/level.dat",
                "server/world/level.dat",
                "server/world/region/r.0.0.mca",
                "server/mundos/um/level.dat",
                "server/mods/jei.jar",
                "server/server.properties",
                "state/server/manifest.json",
            ],
        );
        let server_world = |name: &str| (name.to_owned(), TestWorldOrigin::Server);
        assert_eq!(
            listed(&instance),
            [
                game_world("world"),
                server_world("mundos/um"),
                server_world("world")
            ]
        );

        assert_eq!(delete_worlds_impl(&state, pack).await.unwrap(), 3);
        assert!(listed(&instance).is_empty());
        assert!(!instance.join("server/world").exists());
        assert!(!instance.join("server/mundos/um").exists());
        for kept in [
            "server/mods/jei.jar",
            "server/server.properties",
            "state/server/manifest.json",
        ] {
            assert!(instance.join(kept).is_file(), "{kept} foi apagado");
        }
    }
}
