//! Informações do pack e Ajustes do teste neste computador (SPEC T11; P1-08).
//!
//! - `pack_meta_get` / `pack_update_meta`: nome, autor e descrição, gravados no `pack.toml`
//!   (só a linha que mudou; CA-T11-01). O nome também atualiza o registro local, para Meus
//!   packs mostrar o nome novo mesmo se a pasta sumir depois.
//! - `pack_test_settings_get`: memória, Java e argumentos da JVM do perfil Padrão do teste,
//!   mais a situação da instância. Ficam em `packs.json` (dado deste computador, ADR-0025),
//!   nunca no pack, e não contam como alteração não salva. Gravar é pelo `test_profiles_save`
//!   (L-08), que usa [`write_test_settings`] para o Padrão.
//! - `instance_recreate`: "Recriar instância de teste" (apaga a instância, menos o histórico e a
//!   escolha dos opcionais; os mundos de teste ficam se o usuário pedir; ADR-0120). O Testar
//!   (L-04) reaproveita este comando no menu ▾.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, State};
use warden_bisect::BisectState;
use warden_core::{PackId, resolve_inside};
use warden_instance::OPTIONAL_CHOICES_FILE;
use warden_java::RuntimeId;
use warden_launcher::session::list_sessions;
use warden_project::ProjectErrorCode;
use warden_project::meta::{MetaUpdate, PackMeta};

use crate::bisect_session::LOGS_DIR as BISECT_LOGS_DIR;
use crate::commands::inventory::{notify_changed, pack_root};
use crate::error::AppError;
use crate::events::PackArea;
use crate::settings::TestMemory;
use crate::state::AppState;
use crate::test_session::records;

/// Campo de `PackRecord.extra` (em `packs.json`) com os ajustes do teste do pack.
pub(crate) const TEST_SETTINGS_KEY: &str = "testSettings";

/// Tamanho máximo dos argumentos extras da JVM, em caracteres.
pub(crate) const MAX_JVM_ARGS: usize = 4000;

fn domain(error: warden_project::Error) -> AppError {
    AppError::from_domain(&error)
}

/// Nome, autor, descrição e versões do `pack.toml` (diálogo Informações do pack).
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_meta_get(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<PackMeta, AppError> {
    let _lock = state.locks.read(pack_id).await;
    let root = pack_root(&state, pack_id)?;
    warden_project::meta::read_meta(&root).map_err(domain)
}

/// Grava nome, autor e descrição no `pack.toml`, mudando só as linhas alteradas.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_update_meta(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    update: MetaUpdate,
) -> Result<PackMeta, AppError> {
    let meta = update_meta_impl(&state, pack_id, &update).await?;
    notify_changed(&app, pack_id, vec![PackArea::Meta]);
    Ok(meta)
}

pub(crate) async fn update_meta_impl(
    state: &AppState,
    pack_id: PackId,
    update: &MetaUpdate,
) -> Result<PackMeta, AppError> {
    let _lock = state.locks.write(pack_id).await;
    let root = pack_root(state, pack_id)?;
    let meta = warden_project::meta::update_meta(&root, update)
        .await
        .map_err(domain)?;
    state.packs.rename(pack_id, &meta.name).map_err(domain)?;
    Ok(meta)
}

/// Ajustes do teste de um pack neste computador. Campos que esta versão não conhece (de uma
/// versão mais nova, por exemplo os perfis da L-08) são preservados ao gravar.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct TestSettings {
    /// Memória do teste: Automático ou valor fixo.
    pub(crate) memory: TestMemory,
    /// Java escolhido pelo usuário (`null` = Automático).
    pub(crate) java: Option<RuntimeId>,
    /// Argumentos extras da JVM, como o usuário digitou.
    pub(crate) jvm_args: String,
    /// Campos desconhecidos, preservados.
    #[serde(flatten)]
    #[specta(skip)]
    pub(crate) unknown: Map<String, Value>,
}

/// O que o diálogo Ajustes do teste mostra.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TestSettingsView {
    /// Os ajustes gravados (ou os padrões).
    pub(crate) settings: TestSettings,
    /// Se a instância de teste já existe (é criada no primeiro teste). Só o histórico, que fica
    /// ao recriar, não conta.
    pub(crate) instance_exists: bool,
    /// Se há mundos de teste: `saves/` com algo dentro, ou o mundo do servidor local.
    pub(crate) has_worlds: bool,
}

/// Os ajustes do teste do pack e a situação da instância.
#[tauri::command]
#[specta::specta]
pub(crate) fn pack_test_settings_get(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<TestSettingsView, AppError> {
    test_settings_view(&state, pack_id)
}

fn test_settings_view(state: &AppState, pack_id: PackId) -> Result<TestSettingsView, AppError> {
    let settings = read_test_settings(state, pack_id)?;
    let instance = state.paths.instance_dir(pack_id);
    Ok(TestSettingsView {
        settings,
        instance_exists: instance.join("minecraft").is_dir() || server_dir(&instance).is_dir(),
        has_worlds: has_test_worlds(&instance),
    })
}

/// Lê os ajustes do teste de `packs.json`. Valor ilegível (editado à mão) vale como padrão.
pub(crate) fn read_test_settings(
    state: &AppState,
    pack_id: PackId,
) -> Result<TestSettings, AppError> {
    let record = state.packs.get(pack_id).map_err(domain)?;
    Ok(record
        .extra
        .get(TEST_SETTINGS_KEY)
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default())
}

/// Confere e grava os ajustes do teste (do perfil Padrão, L-08), preservando os campos que
/// esta versão não conhece.
pub(crate) fn write_test_settings(
    state: &AppState,
    pack_id: PackId,
    mut settings: TestSettings,
) -> Result<(), AppError> {
    let invalid =
        |field: &str| AppError::new(ProjectErrorCode::InvalidInput).with_param("field", field);
    if let TestMemory::Fixed { mb } = settings.memory
        && !(512..=65_536).contains(&mb)
    {
        return Err(invalid("memory"));
    }
    if settings.jvm_args.chars().count() > MAX_JVM_ARGS || settings.jvm_args.contains('\0') {
        return Err(invalid("jvmArgs"));
    }
    settings.jvm_args = settings.jvm_args.trim().to_owned();
    // Preserva o que outra versão gravou e esta não conhece.
    let previous = read_test_settings(state, pack_id)?;
    for (key, value) in previous.unknown {
        settings.unknown.entry(key).or_insert(value);
    }
    let value = serde_json::to_value(&settings)
        .map_err(|error| AppError::internal(format!("ajustes do teste: {error}")))?;
    state
        .packs
        .set_extra(pack_id, TEST_SETTINGS_KEY, Some(value))
        .map_err(domain)
}

/// "Recriar instância de teste": apaga a instância do pack, que é refeita no próximo teste. O
/// histórico (testes, travamentos e buscas do culpado) e a escolha dos opcionais ficam sempre;
/// com `keep_worlds`, ficam também os mundos de teste, do jogo e do servidor local. Recusado com
/// um teste, o servidor local ou a busca do culpado do pack em andamento
/// (`app.GAME_ALREADY_RUNNING`).
#[tauri::command]
#[specta::specta]
pub(crate) async fn instance_recreate(
    state: State<'_, AppState>,
    pack_id: PackId,
    keep_worlds: bool,
) -> Result<(), AppError> {
    recreate_impl(&state, pack_id, keep_worlds).await
}

pub(crate) async fn recreate_impl(
    state: &AppState,
    pack_id: PackId,
    keep_worlds: bool,
) -> Result<(), AppError> {
    state.packs.get(pack_id).map_err(domain)?;
    // Antes da trava, para responder na hora (a cópia do pack para o teste a segura enquanto lê o disco);
    // e de novo com ela, porque um teste pode ter começado durante a espera.
    state.tests.ensure_closed(pack_id)?;
    let _lock = state.locks.write(pack_id).await;
    state.tests.ensure_closed(pack_id)?;
    let instance = state.paths.instance_dir(pack_id);
    tauri::async_runtime::spawn_blocking(move || recreate_instance(&instance, keep_worlds))
        .await
        .map_err(|error| AppError::internal(format!("recriar a instância: {error}")))?
}

/// Apaga da instância tudo o que não está em [`kept_paths`]. O que fica é decidido antes de
/// apagar qualquer coisa.
fn recreate_instance(instance: &Path, keep_worlds: bool) -> Result<(), AppError> {
    if !instance.is_dir() {
        return Ok(());
    }
    let kept = kept_paths(instance, keep_worlds)?;
    clear_except(instance, &kept).map_err(recreate_error)?;
    let state_dir = instance.join("state");
    if state_dir.join("sessions").is_dir() {
        records::mark_recreated(&state_dir)?;
    }
    Ok(())
}

fn recreate_error(error: impl std::fmt::Display) -> AppError {
    AppError::internal(format!("recriar a instância: {error}"))
}

/// O que "Recriar instância de teste" guarda (ADR-0120): sempre o histórico (sessões, com os
/// arquivos de travamento que elas citam, e buscas do culpado terminadas) e a escolha dos
/// opcionais; com `keep_worlds`, também os mundos de teste, do jogo e do servidor.
fn kept_paths(instance: &Path, keep_worlds: bool) -> Result<Vec<PathBuf>, AppError> {
    let game = instance.join("minecraft");
    let state_dir = instance.join("state");
    let sessions = state_dir.join("sessions");
    let mut kept = vec![
        state_dir.join(OPTIONAL_CHOICES_FILE),
        state_dir.join(warden_bisect::state::RESULTS_DIR),
    ];
    for session in list_sessions(&sessions).map_err(|error| AppError::from_domain(&error))? {
        let Some(record) = session.record else {
            continue;
        };
        let artifacts = record.artifacts;
        kept.extend(
            artifacts
                .crash_reports
                .iter()
                .chain(&artifacts.hs_err_files)
                .filter_map(|path| resolve_inside(&game, &path.to_string_lossy()).ok()),
        );
    }
    kept.push(sessions);
    // A terminada é o que a tela da busca mostra, com o registro de cada rodada. A pausada ainda
    // não é histórico, e as pastas em que ela trabalha saem agora. Um estado ilegível também sai.
    if let Ok(Some(search)) = BisectState::load(&state_dir)
        && search.search.outcome().is_some()
    {
        kept.push(BisectState::path_in(&state_dir));
        if let Ok(logs) = resolve_inside(&state_dir.join(BISECT_LOGS_DIR), &search.id) {
            kept.push(logs);
        }
    }
    if keep_worlds {
        kept.push(saves_dir(instance));
        kept.extend(server_worlds(instance).map_err(recreate_error)?);
    }
    kept.retain(|path| path.exists());
    Ok(kept)
}

/// Apaga `path`, menos o que está em `kept` e as pastas que levam até lá.
fn clear_except(path: &Path, kept: &[PathBuf]) -> io::Result<()> {
    if kept.iter().any(|keep| keep == path) {
        return Ok(());
    }
    if !kept.iter().any(|keep| keep.starts_with(path)) {
        return remove_any(path);
    }
    for entry in fs::read_dir(path)? {
        clear_except(&entry?.path(), kept)?;
    }
    Ok(())
}

fn remove_any(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub(crate) fn saves_dir(instance: &Path) -> PathBuf {
    instance.join("minecraft").join("saves")
}

pub(crate) fn server_dir(instance: &Path) -> PathBuf {
    instance.join("server")
}

fn has_entries(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some())
}

/// Se há mundos de teste, do jogo ou do servidor local.
fn has_test_worlds(instance: &Path) -> bool {
    has_entries(&saves_dir(instance))
        || server_worlds(instance).is_ok_and(|worlds| !worlds.is_empty())
}

/// Os mundos na pasta do servidor local: as pastas com `level.dat`, nela ou um nível abaixo (o
/// `level-name` aceita `mundos/um`). O nome não vem do `server.properties`: ele some ao recriar,
/// e o pack pode ter trocado o `level-name` depois de o mundo existir.
pub(crate) fn server_worlds(instance: &Path) -> io::Result<Vec<PathBuf>> {
    let is_world = |dir: &PathBuf| dir.join("level.dat").is_file();
    let mut worlds = Vec::new();
    for dir in subdirs(&server_dir(instance))? {
        if is_world(&dir) {
            worlds.push(dir);
        } else {
            worlds.extend(subdirs(&dir)?.into_iter().filter(is_world));
        }
    }
    Ok(worlds)
}

/// As pastas dentro de `dir` (nenhuma se ela não existe), sem seguir links.
pub(crate) fn subdirs(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            found.push(entry.path());
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use warden_project::registry::PackRecord;

    use super::*;
    use crate::error::{AppErrorCode, ErrorCode};
    use crate::events::{GamePhase, GameState};
    use crate::state::tests::test_state;

    fn register(state: &AppState, root: &Path) -> PackId {
        fs::create_dir_all(root).unwrap();
        let mut manifest = warden_packwiz::PackManifest::new("Vale Sereno", "1.20.1");
        manifest.author = "Autor".into();
        fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
        fs::write(
            root.join("index.toml"),
            warden_packwiz::PackIndex::default().to_toml_string(),
        )
        .unwrap();
        let record = PackRecord {
            id: PackId::new(),
            name: "Vale Sereno".into(),
            path: root.to_path_buf(),
            last_test: None,
            extra: BTreeMap::new(),
        };
        let id = record.id;
        state.packs.insert(record).unwrap();
        id
    }

    #[tokio::test]
    async fn renomear_grava_o_pack_toml_e_o_registro() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let root = dir.path().join("pack");
        let id = register(&state, &root);
        let update = MetaUpdate {
            name: "Vale Novo".into(),
            author: "Autor".into(),
            description: String::new(),
        };
        let meta = update_meta_impl(&state, id, &update).await.unwrap();
        assert_eq!(meta.name, "Vale Novo");
        assert!(
            fs::read_to_string(root.join("pack.toml"))
                .unwrap()
                .contains("name = \"Vale Novo\"")
        );
        assert_eq!(state.packs.get(id).unwrap().name, "Vale Novo");
        // Nome vazio é recusado sem escrever nada.
        let empty = MetaUpdate {
            name: "  ".into(),
            ..update
        };
        let error = update_meta_impl(&state, id, &empty).await.unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::Project(ProjectErrorCode::InvalidInput)
        );
        assert_eq!(state.packs.get(id).unwrap().name, "Vale Novo");
    }

    #[test]
    fn ajustes_do_teste_ficam_no_registro_e_nao_no_pack() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let root = dir.path().join("pack");
        let id = register(&state, &root);
        let before: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();

        let view = test_settings_view(&state, id).unwrap();
        assert_eq!(view.settings, TestSettings::default());
        assert!(!view.instance_exists);

        let settings = TestSettings {
            memory: TestMemory::Fixed { mb: 6144 },
            java: None,
            jvm_args: "  -XX:+UseG1GC  ".into(),
            unknown: Map::new(),
        };
        write_test_settings(&state, id, settings).unwrap();
        let saved = read_test_settings(&state, id).unwrap();
        assert_eq!(saved.memory, TestMemory::Fixed { mb: 6144 });
        assert_eq!(saved.jvm_args, "-XX:+UseG1GC");
        let after: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(before, after, "nenhum arquivo do pack muda");
        let json = fs::read_to_string(state.paths.packs_registry_file()).unwrap();
        assert!(json.contains("\"testSettings\""));
        assert!(json.contains("\"jvmArgs\": \"-XX:+UseG1GC\""));
    }

    #[test]
    fn ajustes_preservam_campos_desconhecidos_e_validam_a_memoria() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let id = register(&state, &dir.path().join("pack"));
        state
            .packs
            .set_extra(
                id,
                TEST_SETTINGS_KEY,
                Some(
                    serde_json::json!({ "jvmArgs": "-Da=1", "profiles": [{ "name": "PC fraco" }] }),
                ),
            )
            .unwrap();
        let mut settings = read_test_settings(&state, id).unwrap();
        assert_eq!(settings.jvm_args, "-Da=1");
        settings.jvm_args = "-Db=2".into();
        settings.unknown.clear();
        write_test_settings(&state, id, settings).unwrap();
        let record = state.packs.get(id).unwrap();
        assert_eq!(
            record.extra[TEST_SETTINGS_KEY]["profiles"][0]["name"],
            "PC fraco"
        );

        let too_little = TestSettings {
            memory: TestMemory::Fixed { mb: 128 },
            ..TestSettings::default()
        };
        let error = write_test_settings(&state, id, too_little).unwrap_err();
        assert_eq!(error.params["field"], "memory");
        let huge = TestSettings {
            jvm_args: "x".repeat(MAX_JVM_ARGS + 1),
            ..TestSettings::default()
        };
        assert_eq!(
            write_test_settings(&state, id, huge).unwrap_err().params["field"],
            "jvmArgs"
        );
        // Valor ilegível gravado à mão vale como padrão.
        state
            .packs
            .set_extra(id, TEST_SETTINGS_KEY, Some(serde_json::json!("lixo")))
            .unwrap();
        assert_eq!(read_test_settings(&state, id).unwrap().jvm_args, "");
    }

    /// CA-T11-03 (lado do Rust): as três decisões que o teste de componente de Ajustes do teste
    /// usa (`features/pack-editor/editor.fixtures.ts`, `DECISIONS`) são as da tabela real da L-01.
    #[test]
    fn politica_do_java_das_decisoes_usadas_pela_interface() {
        use warden_java::{JavaChoiceReason, JavaChoiceRequest, LoaderKind};
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cases = [
            (
                JavaChoiceRequest::automatic("1.20.1", LoaderKind::Forge, Some("47.3.0")),
                17,
                JavaChoiceReason::NewestProvenForRange,
                "1.17 a 1.20.4",
            ),
            (
                JavaChoiceRequest::automatic("1.7.10", LoaderKind::Forge, Some("10.13.4.1614")),
                8,
                JavaChoiceReason::ForgeLegacyJava8,
                "até o 1.12.2",
            ),
            (
                JavaChoiceRequest::automatic("26.1", LoaderKind::Vanilla, None),
                25,
                JavaChoiceReason::NewestAvailable,
                "26.x",
            ),
        ];
        for (request, major, reason, range) in cases {
            let choice = state.java.choose(&request).unwrap();
            assert_eq!(choice.major, major, "{request:?}");
            assert_eq!(choice.automatic.reason, reason, "{request:?}");
            assert_eq!(choice.automatic.range_label.as_deref(), Some(range));
            assert_eq!(choice.automatic.newest_major, 25);
        }
    }

    const SESSION: &str = "state/sessions/2026-12-24_10-00-00";

    fn write(root: &Path, files: &[&str]) {
        for file in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
    }

    /// Grava uma sessão que travou e deixou os dois arquivos de travamento na pasta do jogo.
    fn write_crashed_session(instance: &Path) {
        use warden_launcher::outcome::{CrashArtifacts, Outcome};
        let record = warden_launcher::session::SessionRecord {
            schema: warden_launcher::session::SESSION_SCHEMA,
            started_at: "2026-12-24T10:00:00Z".into(),
            ended_at: "2026-12-24T10:01:00Z".into(),
            duration_ms: 60_000,
            outcome: Outcome::Crashed,
            exit_code: Some(1),
            pack_version: None,
            game: warden_launcher::GameSpec::new("1.20.1", warden_launcher::LoaderSpec::Vanilla)
                .unwrap(),
            java_major: 17,
            artifacts: CrashArtifacts {
                crash_reports: vec!["crash-reports/crash-1.txt".into()],
                // Um registro adulterado não faz nada de fora da pasta do jogo ficar.
                hs_err_files: vec!["hs_err_pid42.log".into(), "../state/manifest.json".into()],
            },
            extra: Map::new(),
        };
        let dir = instance.join(SESSION);
        fs::create_dir_all(&dir).unwrap();
        warden_launcher::session::SessionDir::open(dir)
            .write_record(&record)
            .unwrap();
    }

    fn all_files(root: &Path) -> Vec<String> {
        fn walk(root: &Path, dir: &Path, found: &mut Vec<String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, found);
                } else {
                    let relative = path.strip_prefix(root).unwrap();
                    found.push(relative.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut found = Vec::new();
        walk(root, root, &mut found);
        found.sort();
        found
    }

    /// Decisão do dono (25/12/2026, ADR-0120): o histórico e os opcionais ficam sempre; os
    /// mundos, do jogo e do servidor, só quando pedido. Antes, `state/` sumia inteiro.
    #[test]
    fn recriar_instancia_guarda_o_historico_os_opcionais_e_os_mundos_pedidos() {
        const HISTORY: [&str; 6] = [
            "minecraft/crash-reports/crash-1.txt",
            "minecraft/hs_err_pid42.log",
            "state/bisect-results/b1.json",
            "state/optional-choices.json",
            "state/sessions/2026-12-24_10-00-00/output.log",
            "state/sessions/2026-12-24_10-00-00/session.json",
        ];
        const WORLDS: [&str; 3] = [
            "minecraft/saves/Mundo de teste/level.dat",
            "server/world/level.dat",
            "server/world/region/r.0.0.mca",
        ];
        for keep_worlds in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let instance = dir.path().join("instancia");
            write_crashed_session(&instance);
            write(&instance, &HISTORY[..5]);
            write(&instance, &WORLDS);
            write(
                &instance,
                &[
                    "minecraft/crash-reports/de-nenhuma-sessao.txt",
                    "minecraft/logs/latest.log",
                    "minecraft/mods/jei.jar",
                    "minecraft/options.txt",
                    "server/.warden-server.json",
                    "server/mods/jei.jar",
                    "server/server.properties",
                    "state/baseline/baseline.json",
                    "state/baseline/capture.json",
                    "state/bisect-logs/b0/round-1/output.log",
                    "state/manifest.json",
                    "state/personal-sync.json",
                    "state/server/manifest.json",
                    "bisect-base/minecraft/mods/jei.jar",
                ],
            );

            let mut expected: Vec<&str> = HISTORY.to_vec();
            // Quando foi recriada: o próximo teste é a primeira abertura da instância nova.
            expected.push("state/recreated.json");
            if keep_worlds {
                expected.extend(WORLDS);
            }
            expected.sort_unstable();
            // Recriar duas vezes seguidas dá no mesmo: o mundo do servidor é achado mesmo sem
            // o `server.properties`.
            for _ in 0..2 {
                recreate_instance(&instance, keep_worlds).unwrap();
                assert_eq!(all_files(&instance), expected, "{keep_worlds}");
            }
            assert_eq!(has_test_worlds(&instance), keep_worlds);
        }
    }

    #[test]
    fn recriar_instancia_sem_nada_a_guardar_apaga_a_pasta() {
        let dir = tempfile::tempdir().unwrap();
        let instance = dir.path().join("instancia");
        write(&instance, &["minecraft/options.txt", "state/manifest.json"]);
        recreate_instance(&instance, true).unwrap();
        assert!(!instance.exists());
        // Sem instância, não há o que fazer.
        recreate_instance(&instance, false).unwrap();
    }

    /// O `level-name` do servidor pode ser qualquer nome, ou uma pasta dentro de outra.
    #[test]
    fn mundo_do_servidor_vale_com_qualquer_nome() {
        let dir = tempfile::tempdir().unwrap();
        let instance = dir.path().join("instancia");
        write(&instance, &["server/config/jei.toml"]);
        assert!(!has_test_worlds(&instance));
        write(
            &instance,
            &["server/Vale Ação/level.dat", "server/mundos/um/level.dat"],
        );
        assert!(has_test_worlds(&instance));
        recreate_instance(&instance, true).unwrap();
        assert_eq!(
            all_files(&instance),
            ["server/Vale Ação/level.dat", "server/mundos/um/level.dat"]
        );
    }

    /// Só com o histórico guardado, não há instância: ela é criada no próximo teste.
    #[test]
    fn historico_guardado_nao_conta_como_instancia() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let id = register(&state, &dir.path().join("pack"));
        let instance = state.paths.instance_dir(id);
        write(&instance, &["state/optional-choices.json"]);
        let view = test_settings_view(&state, id).unwrap();
        assert!(!view.instance_exists && !view.has_worlds);
        // "Só o servidor" cria a pasta dele, e o mundo dele conta.
        write(&instance, &["server/world/level.dat"]);
        let view = test_settings_view(&state, id).unwrap();
        assert!(view.instance_exists && view.has_worlds);
    }

    /// A busca terminada é histórico e fica, com os registros das rodadas; a pausada sai.
    #[test]
    fn recriar_instancia_guarda_a_busca_terminada_e_apaga_a_pausada() {
        use warden_bisect::{BisectState, Goal, ItemSpec, Search, Symptom, Target, Universe};
        for finished in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let instance = dir.path().join("instancia");
            let state_dir = instance.join("state");
            let item = ItemSpec {
                path: "mods/jei.pw.toml".into(),
                name: "JEI".into(),
                library: false,
                player_tool: false,
            };
            let mut saved = BisectState {
                schema: warden_bisect::state::SCHEMA,
                id: "b1".into(),
                symptom: Symptom::CrashOnWorld,
                goal: Goal::World,
                target: Target::default(),
                origin_crash: None,
                minecraft: "1.20.1".into(),
                loader: None,
                pack: None,
                world: None,
                search: Search::new(Universe::new(vec![item], &[], &[])),
                rounds: Vec::new(),
                world_ms: None,
                control_interval_ms: None,
                started_at_ms: 1,
                elapsed_ms: 0,
                paused: true,
                finished_at_ms: None,
            };
            if finished {
                saved.search.cancel();
            }
            saved.save(&state_dir).unwrap();
            write(
                &instance,
                &[
                    "state/bisect-logs/b1/round-0/output.log",
                    "state/bisect-logs/antiga/round-0/output.log",
                ],
            );
            recreate_instance(&instance, false).unwrap();
            let kept = BisectState::load(&state_dir).unwrap();
            assert_eq!(kept.is_some(), finished);
            assert_eq!(
                state_dir.join("bisect-logs/b1/round-0/output.log").is_file(),
                finished
            );
            assert!(!state_dir.join("bisect-logs/antiga").exists());
            assert_eq!(
                warden_bisect::state::results(&state_dir).unwrap().len(),
                usize::from(finished)
            );
        }
    }

    /// Os arquivos que o teste, o servidor local e a busca do culpado usam na instância.
    const INSTANCE_FILES: [&str; 6] = [
        "minecraft/mods/jei.jar",
        "minecraft/config/jei.toml",
        "minecraft/saves/Mundo de teste/level.dat",
        "server/server.properties",
        "state/sessions/2026-12-24_10-00-00/session.json",
        "state/bisect.json",
    ];

    fn write_instance(state: &AppState, pack_id: PackId) -> std::path::PathBuf {
        let instance = state.paths.instance_dir(pack_id);
        for file in INSTANCE_FILES {
            let path = instance.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        instance
    }

    fn missing_files(instance: &Path) -> Vec<&'static str> {
        INSTANCE_FILES
            .into_iter()
            .filter(|file| !instance.join(file).is_file())
            .collect()
    }

    fn game(pack_id: PackId, phase: GamePhase) -> GameState {
        GameState {
            pack_id,
            pack_name: "Vale Sereno".into(),
            state: phase,
            session_id: None,
            operation_id: None,
            profile: None,
            started_at_ms: 0,
        }
    }

    fn assert_refused(result: Result<(), AppError>, pack_id: PackId) {
        let error = result.expect_err("recriar tem de ser recusado");
        assert_eq!(error.code, ErrorCode::App(AppErrorCode::GameAlreadyRunning));
        assert_eq!(error.params["packId"], pack_id.to_string());
        assert_eq!(error.params["packName"], "Vale Sereno");
    }

    /// Teste em preparação, jogo aberto (sozinho ou com o servidor local) e busca do culpado
    /// usam a instância: recriar é recusado e nenhum arquivo some.
    #[tokio::test]
    async fn recriar_instancia_e_recusado_com_a_instancia_em_uso() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let id = register(&state, &dir.path().join("pack"));
        let instance = write_instance(&state, id);

        for phase in [
            GamePhase::Preparing,
            GamePhase::Running,
            GamePhase::Bisecting,
        ] {
            let guard = state
                .tests
                .begin(game(id, phase), Arc::new(|_| {}))
                .unwrap();
            for keep_worlds in [true, false] {
                let result = recreate_impl(&state, id, keep_worlds).await;
                assert_eq!(missing_files(&instance), [""; 0], "{phase:?}");
                assert_refused(result, id);
            }
            drop(guard);
        }

        // Com o jogo fechado, volta a funcionar.
        recreate_impl(&state, id, false).await.unwrap();
        assert!(!instance.join("minecraft").exists());
        assert!(!instance.join("server").exists());
    }

    /// O jogo de outro pack não usa esta instância.
    #[tokio::test]
    async fn recriar_instancia_funciona_com_o_jogo_de_outro_pack_aberto() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let id = register(&state, &dir.path().join("pack"));
        let instance = write_instance(&state, id);
        let _guard = state
            .tests
            .begin(game(PackId::new(), GamePhase::Running), Arc::new(|_| {}))
            .unwrap();
        recreate_impl(&state, id, true).await.unwrap();
        assert!(
            instance
                .join("minecraft/saves/Mundo de teste/level.dat")
                .is_file()
        );
        assert!(!instance.join("minecraft/mods").exists());
        assert!(!instance.join("state/bisect.json").exists());
    }

    /// Um teste que começou enquanto o comando esperava a trava do pack (por exemplo, a cópia
    /// de outro teste) também impede a remoção.
    #[tokio::test]
    async fn recriar_instancia_confere_de_novo_depois_de_esperar_a_trava() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let id = register(&state, &dir.path().join("pack"));
        let instance = write_instance(&state, id);

        let copying = state.locks.read(id).await;
        let mut recreate = Box::pin(recreate_impl(&state, id, false));
        // A primeira conferência passa (nada aberto) e o comando fica na fila da trava.
        let waiting =
            std::future::poll_fn(|cx| std::task::Poll::Ready(recreate.as_mut().poll(cx))).await;
        assert!(waiting.is_pending());
        let _guard = state
            .tests
            .begin(game(id, GamePhase::Preparing), Arc::new(|_| {}))
            .unwrap();
        drop(copying);

        let result = recreate.await;
        assert_eq!(missing_files(&instance), [""; 0]);
        assert_refused(result, id);
    }
}
