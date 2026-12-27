//! Comandos que já soltam a trava antes da rede: casos do pacote `casos-do-que-ja-cumpre`.
//!
//! Onde um comando consulta as duas lojas, há um caso para cada uma. No Modrinth, a fase é a
//! última consulta: a trava solta só na primeira não basta.

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;
use warden_core::PackId;
use warden_export::{ExportFormat, ExportSource};
use warden_instance::{BOOTSTRAP, InstanceDirs, capture_after_exit_with, take_baseline};
use warden_packwiz::{CurseForgeFile, HashFormat, IndexEntry, Metafile, PackIndex, Side};
use warden_project::search::{ProjectKind, SearchRequest, SourceId};
use warden_scripts::web::PORT_ATTEMPTS;
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion, Snapshot};

use super::setup;
use crate::bisect_session::tests::{fabric_jar, sha256};
use crate::commands::inventory::pack_root;
use crate::commands::versioning::{
    SAVE, SaveRequest, changes_between, history_view, save_core, save_preview,
};
use crate::commands::{add, add_local, capture, diagnostics, discover, export, modpacks, scripts};
use crate::error::AppError;
use crate::events::{GamePhase, GameState};
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::support::{
    case_state, hold_next_ports, java_on_gate, pack_with_mods, packwiz, save_curseforge_key,
};
use crate::lock_rule_tests::templates::{
    Failure, no_network, to_the_end, uses_network, waits_unlocked,
};
use crate::state::AppState;
use crate::test_session::as_player::tests::{REPO, link_repository, publish, real_installer};
use crate::test_session::{TestMode, TestRequest, TestSessionSummary, TestSessions, TestSink};

type Route = (&'static str, &'static str);
type Setup = (TempDir, NetGate, Arc<AppState>, PackId);

const SEARCH: Route = ("GET", "/v2/search");
const PROJECTS: Route = ("GET", "/v2/projects");
const VERSIONS: Route = ("GET", "/v2/versions");
const VERSION_FILES: Route = ("POST", "/v2/version_files");
const CURSEFORGE_SEARCH: Route = ("GET", "/v1/mods/search");
const CURSEFORGE_PROJECTS: Route = ("POST", "/v1/mods");
const CURSEFORGE_FILES: Route = ("POST", "/v1/mods/files");
const CURSEFORGE_HASHES: Route = ("POST", "/v1/fingerprints/432");
/// O jar que o instalador baixa em "Testar como o jogador recebe".
const LINK_JAR: Route = ("GET", "/files/vale.jar");

fn answer(gate: &NetGate, (method, path): Route, body: &Value) {
    gate.answer(method, path, Answer::json(body));
}

/// Molde A no comando que `command` monta com o estado e o pack.
async fn frees_the_pack<T: Debug + Send + 'static, F>(
    (_dir, gate, state, pack): Setup,
    route: Route,
    command: impl FnOnce(Arc<AppState>, PackId) -> F,
) -> Result<(), Failure>
where
    F: Future<Output = T> + Send + 'static,
{
    let command = command(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, route, command).await
}

/// [`setup`] com a chave da CurseForge guardada.
async fn setup_with_key(mods: usize) -> Setup {
    let setup = setup(mods).await;
    save_curseforge_key(&setup.2);
    setup
}

/// O projeto `id` do Modrinth, com os campos que o cliente exige.
fn project(id: &str) -> Value {
    let mut project: Value = serde_json::from_str(include_str!(
        "../../../../../../crates/warden-modrinth/tests/fixtures/http/2026-10-04-project-sodium.json"
    ))
    .unwrap();
    project["id"] = json!(id);
    project
}

/// A versão `id` do projeto `project`, com um arquivo em `url` e uma dependência.
fn version(id: &str, project: &str, url: &str) -> Value {
    json!({
        "id": id, "project_id": project, "name": "9.9.9", "version_number": "9.9.9",
        "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
        "date_published": "2026-03-01T00:00:00Z", "changelog": "",
        "files": [{
            "hashes": { "sha1": "1".repeat(40), "sha512": "cd".repeat(64) },
            "url": url, "filename": "arquivo.jar", "primary": true, "size": 10
        }],
        "dependencies": [{ "project_id": "DEPE0000", "dependency_type": "required" }]
    })
}

/// Deixa no pack um arquivo só.
fn only_file(root: &Path, path: &str, bytes: &[u8]) {
    std::fs::write(root.join(path), bytes).unwrap();
    let mut entry = IndexEntry::new(path, &sha256(bytes));
    entry.metafile = path.ends_with(".pw.toml");
    let mut index = PackIndex::default();
    index.files.push(entry);
    std::fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
}

/// Deixa no pack só um mod da CurseForge, no metafile `path`.
fn only_curseforge_mod(root: &Path, path: &str) {
    let file = CurseForgeFile {
        name: "Mod da CurseForge".into(),
        project_id: 100,
        file_id: 200,
        filename: "mod.jar".into(),
        hash_format: HashFormat::Sha1,
        hash: "ab".repeat(20),
    };
    let metafile = Metafile::curseforge(&file, Side::Both).to_toml_string();
    only_file(root, path, metafile.as_bytes());
}

// Buscar e ver versões.

async fn search(route: Route) -> Result<(), Failure> {
    let request: SearchRequest = serde_json::from_value(json!({ "kind": "mod" })).unwrap();
    frees_the_pack(setup_with_key(1).await, route, |state, pack| async move {
        add::search_impl(&state, pack, &request).await
    })
    .await
}

pub(crate) async fn search_modrinth() -> Result<(), Failure> {
    search(SEARCH).await
}

pub(crate) async fn search_curseforge() -> Result<(), Failure> {
    search(CURSEFORGE_SEARCH).await
}

async fn home(route: Route) -> Result<(), Failure> {
    frees_the_pack(setup_with_key(1).await, route, |state, pack| async move {
        discover::home_impl(&state, pack, ProjectKind::Mod).await
    })
    .await
}

pub(crate) async fn home_modrinth() -> Result<(), Failure> {
    home(SEARCH).await
}

pub(crate) async fn home_curseforge() -> Result<(), Failure> {
    home(CURSEFORGE_SEARCH).await
}

pub(crate) async fn versions_modrinth() -> Result<(), Failure> {
    let setup = setup(1).await;
    answer(&setup.1, PROJECTS, &json!([project("NOVO0000")]));
    let route = ("GET", "/v2/project/NOVO0000/version");
    frees_the_pack(setup, route, |state, pack| async move {
        add::versions_impl(&state, pack, SourceId::Modrinth, "NOVO0000").await
    })
    .await
}

pub(crate) async fn versions_curseforge() -> Result<(), Failure> {
    let setup = setup_with_key(1).await;
    frees_the_pack(setup, CURSEFORGE_PROJECTS, |state, pack| async move {
        add::versions_impl(&state, pack, SourceId::Curseforge, "100").await
    })
    .await
}

pub(crate) async fn dependencies_modrinth() -> Result<(), Failure> {
    let setup = setup(1).await;
    let version = version("VNOVO000", "NOVO0000", "https://cdn.modrinth.com/novo.jar");
    answer(&setup.1, VERSIONS, &json!([version]));
    frees_the_pack(setup, PROJECTS, |state, pack| async move {
        discover::dependencies_impl(&state, pack, SourceId::Modrinth, "VNOVO000").await
    })
    .await
}

pub(crate) async fn dependencies_curseforge() -> Result<(), Failure> {
    let setup = setup_with_key(1).await;
    frees_the_pack(setup, CURSEFORGE_FILES, |state, pack| async move {
        discover::dependencies_impl(&state, pack, SourceId::Curseforge, "200").await
    })
    .await
}

// Ler um modpack.

async fn modpack(
    setup: Setup,
    route: Route,
    source: SourceId,
    project: &'static str,
) -> Result<(), Failure> {
    frees_the_pack(setup, route, |state, pack| async move {
        modpacks::contents_operation(&state, pack, source, project, |_| ()).await
    })
    .await
}

pub(crate) async fn modpack_modrinth() -> Result<(), Failure> {
    let route = ("GET", "/v2/project/MODPACK1/version");
    modpack(setup(1).await, route, SourceId::Modrinth, "MODPACK1").await
}

/// O arquivo do modpack, lido por partes.
pub(crate) async fn modpack_file() -> Result<(), Failure> {
    let setup = setup(1).await;
    let file = ("HEAD", "/files/modpack.mrpack");
    let mut version = version("VERSAO01", "MODPACK1", &setup.1.url(file.1));
    // Sem os mods na versão, o Warden lê o índice de dentro do arquivo.
    version["dependencies"] = json!([]);
    let versions = ("GET", "/v2/project/MODPACK1/version");
    answer(&setup.1, versions, &json!([version]));
    modpack(setup, file, SourceId::Modrinth, "MODPACK1").await
}

pub(crate) async fn modpack_curseforge() -> Result<(), Failure> {
    let route = ("GET", "/v1/mods/100");
    modpack(setup_with_key(1).await, route, SourceId::Curseforge, "100").await
}

// Reconhecer arquivos pelo hash.

/// Os tokens de um jar escolhido no computador.
fn chosen_jar(dir: &Path) -> Vec<String> {
    let jar = dir.join("escolhido.jar");
    std::fs::write(&jar, fabric_jar("alfa", &[])).unwrap();
    vec![add_local::remember(jar, None, None).unwrap().token]
}

async fn inspect(setup: Setup, route: Route) -> Result<(), Failure> {
    let tokens = chosen_jar(setup.0.path());
    frees_the_pack(setup, route, |state, pack| async move {
        add_local::inspect_impl(&state, pack, &tokens).await
    })
    .await
}

pub(crate) async fn inspect_modrinth() -> Result<(), Failure> {
    inspect(setup(1).await, VERSION_FILES).await
}

pub(crate) async fn inspect_curseforge() -> Result<(), Failure> {
    let setup = setup_with_key(1).await;
    answer(&setup.1, VERSION_FILES, &json!({}));
    inspect(setup, CURSEFORGE_HASHES).await
}

/// Um teste já terminado em que a pessoa pôs um jar à mão na instância.
fn add_jar_during_test(state: &AppState, pack: PackId) {
    let root = pack_root(state, pack).unwrap();
    let dirs = InstanceDirs::for_pack(&state.paths, pack);
    let mods = dirs.game_dir.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    take_baseline(&dirs, &root).unwrap();
    std::fs::write(mods.join("posto.jar"), fabric_jar("alfa", &[])).unwrap();
    capture_after_exit_with(&dirs, &root, "sessao", &BTreeSet::new())
        .unwrap()
        .unwrap();
}

async fn identify(setup: Setup, route: Route) -> Result<(), Failure> {
    add_jar_during_test(&setup.2, setup.3);
    frees_the_pack(setup, route, |state, pack| async move {
        capture::identify_impl(&state, pack).await
    })
    .await
}

pub(crate) async fn identify_modrinth() -> Result<(), Failure> {
    identify(setup(1).await, VERSION_FILES).await
}

pub(crate) async fn identify_curseforge() -> Result<(), Failure> {
    let setup = setup_with_key(1).await;
    answer(&setup.1, VERSION_FILES, &json!({}));
    identify(setup, CURSEFORGE_HASHES).await
}

// Scripts.

/// O jogo aberto com o KubeJS 7: os IDs vêm do servidor dele, neste computador.
pub(crate) async fn script_ids() -> Result<(), Failure> {
    // O cliente sonda também as portas seguintes à do portão. Elas ficam com o caso até o fim: a
    // sondagem não alcança os testes de outros processos.
    let mut attempts = 0..200;
    let (setup, _next_ports) = loop {
        attempts.next().expect("sem portas seguidas livres");
        let setup = setup(0).await;
        if let Some(ports) = hold_next_ports(&setup.1, PORT_ATTEMPTS - 1) {
            break (setup, ports);
        }
    };
    let (_, gate, state, pack) = &setup;
    let kubejs = Metafile::url(
        "KubeJS",
        &gate.url("/files/kubejs-neoforge-2101.7.1-build.181.jar"),
        &"ab".repeat(32),
    )
    .unwrap();
    only_file(
        &pack_root(state, *pack).unwrap(),
        "mods/kubejs.pw.toml",
        kubejs.to_toml_string().as_bytes(),
    );
    let config = InstanceDirs::for_pack(&state.paths, *pack)
        .game_dir
        .join("kubejs/config");
    std::fs::create_dir_all(&config).unwrap();
    let port = warden_http::parse_url(&gate.url("/")).unwrap().port();
    let web = json!({ "enabled": true, "port": port, "auth": "token-de-teste" });
    std::fs::write(config.join("web_server.json"), web.to_string()).unwrap();
    gate.answer("GET", "/", Answer::bytes("KubeJS Local Web Server"));
    let open_game = GameState {
        pack_id: *pack,
        pack_name: "Vale".into(),
        state: GamePhase::Running,
        session_id: None,
        operation_id: None,
        profile: None,
        started_at_ms: 0,
    };
    // O jogo fica aberto até o fim do caso.
    std::mem::forget(state.tests.begin(open_game, Arc::new(|_| ())).unwrap());
    let route = ("GET", "/api/registries/minecraft/item/keys");
    frees_the_pack(setup, route, |state, pack| async move {
        scripts::ids_impl(&state, pack).await
    })
    .await
}

// Histórico e versões.

/// Um pack com a versão 1.0.0 salva e, depois dela, um mod novo do Modrinth.
async fn setup_with_unsaved_mod() -> Setup {
    let setup = setup(1).await;
    let root = pack_root(&setup.2, setup.3).unwrap();
    let identity = Identity::for_pack("Autor", None);
    let when = Moment::now_utc();
    let repo = PackRepo::init(&root, InitialPoint::Created, &identity, when).unwrap();
    // Uma versão pede algo novo desde o ponto inicial.
    std::fs::write(root.join("README.md"), "Vale\n").unwrap();
    repo.save_version(&SaveVersion {
        version: "1.0.0",
        tag_message: "## 1.0.0\n",
        identity: &identity,
        when,
        mark_final: false,
    })
    .unwrap();
    let metafile = std::fs::read_to_string(root.join("mods/mod-0.pw.toml")).unwrap();
    let metafile = metafile
        .replace("Mod 0", "Mod novo")
        .replace("PROJ0000", "PROJ0009")
        .replace("VERS0000", "VERS0009");
    std::fs::write(root.join("mods/novo.pw.toml"), metafile).unwrap();
    setup
}

pub(crate) async fn history() -> Result<(), Failure> {
    let setup = setup_with_unsaved_mod().await;
    frees_the_pack(setup, VERSIONS, |state, pack| async move {
        let root = pack_root(&state, pack).unwrap();
        history_view(Some(&state.modrinth), Some((&state.locks, pack)), &root).await
    })
    .await
}

pub(crate) async fn version_changes() -> Result<(), Failure> {
    let setup = setup_with_unsaved_mod().await;
    frees_the_pack(setup, VERSIONS, |state, pack| async move {
        let root = pack_root(&state, pack).unwrap();
        let old = Snapshot::Version("1.0.0".into());
        let lock = Some((&state.locks, pack));
        changes_between(
            Some(&state.modrinth),
            lock,
            &root,
            old,
            Snapshot::WorkingTree,
        )
        .await
    })
    .await
}

/// Depois dos nomes, os projetos: quais são de geração de mundo.
pub(crate) async fn save_version_preview() -> Result<(), Failure> {
    let setup = setup_with_unsaved_mod().await;
    answer(&setup.1, VERSIONS, &json!([]));
    frees_the_pack(setup, PROJECTS, |state, pack| async move {
        let root = pack_root(&state, pack).unwrap();
        save_preview(Some(&state.modrinth), Some((&state.locks, pack)), &root).await
    })
    .await
}

/// O Salvar versão, com o packwiz de verdade.
fn save(
    state: Arc<AppState>,
    pack: PackId,
) -> impl Future<Output = Result<String, AppError>> + Send + 'static {
    let cli = packwiz(&state);
    let request = SaveRequest {
        include_mod_notes: false,
        version: "1.1.0".into(),
        notes: String::new(),
        mark_final: false,
        utc_offset_minutes: 0,
    };
    Box::pin(async move {
        let handle = state.operations.start(SAVE, Some(pack), false);
        let when = Moment::now_utc();
        let saved = save_core(&state, &cli, pack, &request, when, &handle).await;
        handle.finish(saved).map(|saved| saved.version)
    })
}

pub(crate) async fn save_version() -> Result<(), Failure> {
    frees_the_pack(setup_with_unsaved_mod().await, VERSIONS, save).await
}

/// Até o disco, com o nome que o Modrinth deu.
pub(crate) async fn save_version_to_the_end() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup_with_unsaved_mod().await;
    let version = version("VERS0009", "PROJ0009", "https://cdn.modrinth.com/novo.jar");
    answer(&gate, VERSIONS, &json!([version]));
    let saved = to_the_end(&gate, pack, save(Arc::clone(&state), pack)).await?;
    assert_eq!(saved.unwrap(), "1.1.0");
    let root = pack_root(&state, pack).unwrap();
    let log = std::fs::read_to_string(root.join("CHANGELOG.md")).unwrap();
    assert!(log.contains("Mod novo 9.9.9"), "{log}");
    Ok(())
}

// Exportar para o packwiz.

pub(crate) async fn export_pack() -> Result<(), Failure> {
    // Sem o packwiz o comando terminaria com erro, e não com a saída.
    let (dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    let destination = dir.path().join("saida");
    let command = {
        let destination = destination.clone();
        async move {
            let (source, format) = (ExportSource::Current, ExportFormat::Folder);
            export::run_impl(&state, pack, &source, format, &destination).await
        }
    };
    let exported = no_network(&gate, pack, command).await?.unwrap();
    assert_eq!(exported.path, destination);
    assert!(destination.join("mods/mod-0.pw.toml").is_file());
    Ok(())
}

// Conferir o pack.

pub(crate) async fn check_modrinth() -> Result<(), Failure> {
    let setup = setup(1).await;
    let version = version("VERS0000", "PROJ0000", "https://cdn.modrinth.com/mod.jar");
    answer(&setup.1, VERSIONS, &json!([version]));
    frees_the_pack(setup, PROJECTS, |state, pack| async move {
        diagnostics::run_check(&state, pack).await
    })
    .await
}

pub(crate) async fn check_curseforge() -> Result<(), Failure> {
    let setup = setup_with_key(0).await;
    let root = pack_root(&setup.2, setup.3).unwrap();
    only_curseforge_mod(&root, "mods/mod.pw.toml");
    frees_the_pack(setup, CURSEFORGE_FILES, |state, pack| async move {
        diagnostics::run_check(&state, pack).await
    })
    .await
}

fn test(
    state: Arc<AppState>,
    pack: PackId,
    mode: TestMode,
) -> impl Future<Output = Result<TestSessionSummary, AppError>> + Send + 'static {
    let request = TestRequest {
        mode,
        ignore_pack_errors: true,
        ..TestRequest::default()
    };
    let sink = TestSink {
        events: Arc::new(|_| ()),
        game_state: Arc::new(|_| ()),
    };
    Box::pin(async move { crate::test_session::run_test(&state, pack, request, sink).await })
}

/// "Verificar o pack", antes de preparar o jogo.
pub(crate) async fn test_check() -> Result<(), Failure> {
    frees_the_pack(setup(1).await, VERSIONS, |state, pack| {
        test(state, pack, TestMode::Normal)
    })
    .await
}

// Testar como o jogador recebe.

/// Um pack sem mods, com o link do pack em `/raw/` e o instalador em `/installer/`. `java`: o
/// Java do jogo simulado, que também roda o instalador; sem ele, o Java vem do portão.
async fn player_setup(java: Option<PathBuf>) -> (TempDir, NetGate, Arc<AppState>, PackId) {
    let dir = tempfile::tempdir().unwrap();
    let gate = NetGate::start().await;
    let mut state = case_state(dir.path(), &gate);
    java_on_gate(&mut state, &gate);
    let sessions = match java {
        Some(java) => {
            let no_game = dir.path().join("sem-jogo");
            TestSessions::with_fake_game(&dir.path().join("shared"), no_game, java, 17)
        }
        None => TestSessions::new(&state.paths, &state.catalog),
    };
    let url = |path| warden_http::parse_url(&gate.url(path)).unwrap();
    state.tests = Arc::new(
        sessions
            .with_installer_base(url("/installer/"))
            .with_raw_base(url("/raw/")),
    );
    let pack = pack_with_mods(&state, dir.path(), 0);
    (dir, gate, Arc::new(state), pack)
}

/// O portão entrega os jars do instalador.
fn answer_installer(gate: &NetGate, jars: [(&'static str, Vec<u8>); 2]) {
    for (name, bytes) in jars {
        gate.answer("GET", &format!("/installer/{name}"), Answer::bytes(bytes));
    }
}

fn as_player(
    state: Arc<AppState>,
    pack: PackId,
) -> impl Future<Output = Result<TestSessionSummary, AppError>> + Send + 'static {
    test(state, pack, TestMode::AsPlayer)
}

/// Pack publicado: o `pack.toml` do link diz o jogo a instalar.
pub(crate) async fn as_player_link() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = player_setup(Some("sem-java".into())).await;
    let root = pack_root(&state, pack).unwrap();
    link_repository(&state, pack);
    let files = ["pack.toml", "index.toml"];
    let tree = files.map(|file| (file.to_owned(), std::fs::read(root.join(file)).unwrap()));
    publish(&root, &tree.into());
    let link = format!("/raw/{REPO}/main/pack.toml");
    let command = as_player(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, ("GET", &link), command).await
}

pub(crate) async fn as_player_java() -> Result<(), Failure> {
    let route = ("GET", "/java/assets/latest/17/hotspot");
    frees_the_pack(player_setup(None).await, route, as_player).await
}

/// Os jars do instalador, depois de exportar o pack com a trava de leitura.
pub(crate) async fn as_player_installer() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = player_setup(Some("sem-java".into())).await;
    packwiz(&state);
    let bootstrap = format!("/installer/{}", BOOTSTRAP.file_name);
    let command = as_player(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, ("GET", &bootstrap), command).await
}

/// O packwiz-installer de verdade, preso no download de um mod.
pub(crate) async fn as_player_install() -> Result<(), Failure> {
    let (java, jars) = real_installer();
    let setup = player_setup(Some(java)).await;
    let (_, gate, state, pack) = &setup;
    packwiz(state);
    answer_installer(gate, jars);
    let vale = Metafile::url("Vale", &gate.url(LINK_JAR.1), &"ab".repeat(32)).unwrap();
    only_file(
        &pack_root(state, *pack).unwrap(),
        "mods/vale.pw.toml",
        vale.to_toml_string().as_bytes(),
    );
    frees_the_pack(setup, LINK_JAR, as_player).await
}

/// Um programa no lugar do Java que responde como o instalador diante de um mod bloqueado, sem
/// consultar a CurseForge de verdade.
fn blocked_installer(dir: &Path) -> PathBuf {
    const LINE: &str = "echo Please go to https://www.curseforge.com/mod and save this file to \
                        mod.jar";
    let (name, script) = if cfg!(windows) {
        ("java.cmd", format!("@{LINE}\r\n@exit /b 1\r\n"))
    } else {
        ("java", format!("#!/bin/sh\n{LINE}\nexit 1\n"))
    };
    let path = dir.join(name);
    std::fs::write(&path, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

pub(crate) async fn as_player_manual() -> Result<(), Failure> {
    let programs = tempfile::tempdir().unwrap();
    let (_, jars) = real_installer();
    let java = blocked_installer(programs.path());
    let (_dir, gate, state, pack) = player_setup(Some(java)).await;
    packwiz(&state);
    answer_installer(&gate, jars);
    // Na raiz: o caminho do arquivo na instância é só o nome dele, como o programa o escreve.
    only_curseforge_mod(&pack_root(&state, pack).unwrap(), "mod.pw.toml");
    let listed = async {
        while state.manual_downloads.list(pack).is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let wait = ("os downloads manuais".to_owned(), listed);
    let command = as_player(Arc::clone(&state), pack);
    waits_unlocked(&state.locks, &gate, pack, wait, command).await
}

mod tests {
    use std::future::poll_fn;
    use std::pin::pin;
    use std::task::Poll;

    use super::*;
    use crate::operations::OperationState;

    /// Cancelar na fila da trava encerra o comando na hora, e Tarefas o mostra como cancelado.
    async fn assert_cancels_in_the_queue<T: Debug>(
        state: &AppState,
        pack: PackId,
        command: impl Future<Output = Result<T, AppError>>,
    ) {
        let _writing = state.locks.write(pack).await;
        let mut command = pin!(command);
        let queued = poll_fn(|cx| Poll::Ready(command.as_mut().poll(cx).is_pending())).await;
        assert!(queued, "o comando não esperou a trava");
        let queued = state.operations.list().remove(0);
        assert_eq!(queued.state, OperationState::WaitingForLock);
        state.operations.cancel(queued.id).unwrap();
        let error = tokio::time::timeout(Duration::from_secs(10), command)
            .await
            .expect("o comando continuou na fila depois de cancelado")
            .unwrap_err();
        assert!(error.is_cancelled(), "{error:?}");
        let ended = state.operations.get(queued.id).unwrap();
        assert_eq!(ended.state, OperationState::Cancelled);
    }

    #[tokio::test]
    async fn cancelar_encerra_a_espera_da_exportacao() {
        let (dir, _gate, state, pack) = setup(0).await;
        let (source, format) = (ExportSource::Current, ExportFormat::Folder);
        let destination = dir.path().join("saida");
        let command = export::run_impl(&state, pack, &source, format, &destination);
        assert_cancels_in_the_queue(&state, pack, command).await;
    }

    #[tokio::test]
    async fn cancelar_encerra_a_espera_da_leitura_dos_arquivos_escolhidos() {
        let (dir, _gate, state, pack) = setup(0).await;
        let tokens = chosen_jar(dir.path());
        let command = add_local::inspect_impl(&state, pack, &tokens);
        assert_cancels_in_the_queue(&state, pack, command).await;
    }

    #[tokio::test]
    async fn cancelar_encerra_a_espera_da_procura_dos_mods_postos_a_mao() {
        let (_dir, _gate, state, pack) = setup(0).await;
        let command = capture::identify_impl(&state, pack);
        assert_cancels_in_the_queue(&state, pack, command).await;
    }

    #[tokio::test]
    async fn search_modrinth() {
        super::search_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn search_curseforge() {
        super::search_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn home_modrinth() {
        super::home_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn home_curseforge() {
        super::home_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn versions_modrinth() {
        super::versions_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn versions_curseforge() {
        super::versions_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn dependencies_modrinth() {
        super::dependencies_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn dependencies_curseforge() {
        super::dependencies_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn modpack_modrinth() {
        super::modpack_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn modpack_file() {
        super::modpack_file().await.unwrap();
    }

    #[tokio::test]
    async fn modpack_curseforge() {
        super::modpack_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn inspect_modrinth() {
        super::inspect_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn inspect_curseforge() {
        super::inspect_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn identify_modrinth() {
        super::identify_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn identify_curseforge() {
        super::identify_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn script_ids() {
        super::script_ids().await.unwrap();
    }

    #[tokio::test]
    async fn history() {
        super::history().await.unwrap();
    }

    #[tokio::test]
    async fn version_changes() {
        super::version_changes().await.unwrap();
    }

    #[tokio::test]
    async fn save_version_preview() {
        super::save_version_preview().await.unwrap();
    }

    #[tokio::test]
    async fn save_version() {
        super::save_version().await.unwrap();
    }

    #[tokio::test]
    async fn save_version_to_the_end() {
        super::save_version_to_the_end().await.unwrap();
    }

    #[tokio::test]
    async fn export_pack() {
        super::export_pack().await.unwrap();
    }

    #[tokio::test]
    async fn check_modrinth() {
        super::check_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn check_curseforge() {
        super::check_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn test_check() {
        super::test_check().await.unwrap();
    }

    #[tokio::test]
    async fn as_player_link() {
        super::as_player_link().await.unwrap();
    }

    #[tokio::test]
    async fn as_player_java() {
        super::as_player_java().await.unwrap();
    }

    #[tokio::test]
    async fn as_player_installer() {
        super::as_player_installer().await.unwrap();
    }

    #[tokio::test]
    async fn as_player_install() {
        super::as_player_install().await.unwrap();
    }

    #[tokio::test]
    async fn as_player_manual() {
        super::as_player_manual().await.unwrap();
    }
}
