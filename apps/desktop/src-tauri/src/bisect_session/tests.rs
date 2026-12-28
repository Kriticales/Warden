//! Testes da busca do culpado pelo app inteiro com o jogo simulado da `warden-launcher` no
//! modo `culpado` (ele falha ao entrar no mundo quando os jars dados estão em `mods/`, e só
//! abre o mundo do Quick Play se `saves/<mundo>/level.dat` existir) e o servidor simulado da
//! `warden-server` (gera o "mundo" com a semente do `server.properties`): mundo de teste
//! gerado e copiado a cada rodada, EULA, materialização da base e de cada rodada, processo,
//! veredito, pausar, continuar, cancelar e o modo assistido, sem baixar Java nem Minecraft.
//!
//! Usam o Java de `WARDEN_TEST_JAVA` ou `JAVA_HOME`; sem Java, avisam e passam (como os testes
//! do Testar).

#![allow(clippy::print_stderr)] // aviso de teste pulado

use std::collections::BTreeMap;
use std::io::Write as _;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::sync::Mutex as StdMutex;

use sha2::{Digest as _, Sha256};
use warden_packwiz::{IndexEntry, PackIndex, PackManifest};
use warden_project::registry::PackRecord;

use super::*;
use crate::commands::server::ServerPhase;
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::support::{case_state, java_on_gate};
use crate::operations::OperationState;
use crate::state::tests::test_state;
use crate::test_session::TestSessions;

/// O `java` dos testes.
fn java() -> Option<PathBuf> {
    if let Some(java) = std::env::var_os("WARDEN_TEST_JAVA").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(java));
    }
    let home = std::env::var_os("JAVA_HOME").filter(|v| !v.is_empty())?;
    let java = Path::new(&home)
        .join("bin")
        .join(if cfg!(windows) { "java.exe" } else { "java" });
    java.is_file().then_some(java)
}

fn class_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../crates/warden-launcher/tests/fixtures/java")
}

/// Pasta do `WardenFakeServer.class` (o servidor vanilla que gera o mundo de teste).
fn server_class_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../crates/warden-server/tests/fixtures/java")
}

/// O estado com o jogo e o servidor simulados e a EULA aceita (`None` sem Java).
pub(crate) fn fake_state(root: &Path) -> Option<Arc<AppState>> {
    let state = fake_state_without_eula(root)?;
    state
        .settings
        .set_eula_accepted_at(Some("2026-10-18T12:00:00Z".into()))
        .unwrap();
    Some(state)
}

/// O mesmo, sem o aceite da EULA.
fn fake_state_without_eula(root: &Path) -> Option<Arc<AppState>> {
    let Some(java) = java() else {
        eprintln!("sem Java (WARDEN_TEST_JAVA ou JAVA_HOME): teste da busca do culpado pulado");
        return None;
    };
    let mut state = test_state(root);
    state.tests = Arc::new(
        TestSessions::with_fake_game(&root.join("shared"), class_dir(), java, 17)
            .with_fake_server(server_class_dir()),
    );
    // Cada teste parte de uma porta dada pelo sistema: dois servidores simulados (testes em
    // paralelo) não disputam a 25565.
    state.servers.set_first_port(free_port());
    Some(Arc::new(state))
}

pub(crate) fn free_port() -> u16 {
    TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// O modo do servidor simulado na próxima geração do mundo (`None`: normal).
fn fake_server_mode(root: &Path, mode: Option<&str>) {
    let file = root.join(crate::server_session::FAKE_ARGS_FILE);
    match mode {
        Some(mode) => std::fs::write(file, mode).unwrap(),
        None => {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// A linha que o jogo simulado escreve ao abrir o mundo de teste gerado com a semente fixa.
fn seeded_world_line() -> String {
    format!("Mundo de teste: semente={}", world::WORLD_SEED)
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Um jar Fabric mínimo (`fabric.mod.json` com o id e as dependências).
pub(crate) fn fabric_jar(id: &str, depends: &[&str]) -> Vec<u8> {
    let depends: Vec<String> = depends
        .iter()
        .map(|dep| format!("\"{dep}\": \"*\""))
        .collect();
    let json = format!(
        "{{\"schemaVersion\":1,\"id\":\"{id}\",\"version\":\"1.0\",\"name\":\"{}\",\"depends\":{{{}}}}}",
        id.to_uppercase(),
        depends.join(",")
    );
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buffer);
        zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(json.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    buffer.into_inner()
}

/// Um pack Fabric 1.20.1 com seis mods locais (`delta` exige `alfa`) e o jogo simulado no
/// modo `culpado` com os jars dados.
fn write_pack(root: &Path, culprits: &str) {
    std::fs::create_dir_all(root.join("mods")).unwrap();
    let mut index = PackIndex::default();
    for (id, depends) in [
        ("alfa", &[][..]),
        ("bravo", &[][..]),
        ("charlie", &[][..]),
        ("delta", &["alfa"][..]),
        ("echo", &[][..]),
        ("foxtrot", &[][..]),
    ] {
        let bytes = fabric_jar(id, depends);
        let path = format!("mods/{id}.jar");
        std::fs::write(root.join(&path), &bytes).unwrap();
        index.files.push(IndexEntry {
            file: path,
            hash: sha256(&bytes),
            hash_format: String::new(),
            alias: String::new(),
            metafile: false,
            preserve: false,
        });
    }
    let config = b"x = 1\n";
    std::fs::create_dir_all(root.join("config")).unwrap();
    std::fs::write(root.join("config/jogo.toml"), config).unwrap();
    index.files.push(IndexEntry {
        file: "config/jogo.toml".into(),
        hash: sha256(config),
        hash_format: String::new(),
        alias: String::new(),
        metafile: false,
        preserve: false,
    });
    let index_text = index.to_toml_string();
    std::fs::write(root.join("index.toml"), &index_text).unwrap();
    let mut manifest = PackManifest::new("Vale do Culpado", "1.20.1");
    manifest.version = "1.0.0".into();
    manifest.index.hash = sha256(index_text.as_bytes());
    manifest
        .versions
        .get_or_insert_with(BTreeMap::new)
        .insert("fabric".into(), "0.16.10".into());
    std::fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
    std::fs::write(
        root.join(".warden-fake-game"),
        format!("culpado 300 {culprits}"),
    )
    .unwrap();
}

pub(crate) fn register(state: &AppState, root: &Path) -> PackId {
    let record = PackRecord {
        id: PackId::new(),
        name: "Vale do Culpado".into(),
        path: root.to_path_buf(),
        last_test: None,
        extra: BTreeMap::new(),
    };
    let id = record.id;
    state.packs.insert(record).unwrap();
    id
}

/// O mundo de teste modelo já gerado, para a busca não precisar do servidor que o gera.
pub(crate) fn write_ready_world(state: &AppState, pack: PackId, minecraft: &str) {
    let worlds = world::WorldDirs::of(&state.paths, pack);
    std::fs::create_dir_all(worlds.world()).unwrap();
    std::fs::write(worlds.world().join("level.dat"), "mundo").unwrap();
    let marker = serde_json::json!({ "minecraft": minecraft, "seed": world::WORLD_SEED });
    let file = worlds.world().with_file_name(world::MARKER_FILE);
    std::fs::write(file, marker.to_string()).unwrap();
    assert!(worlds.ready(minecraft));
}

/// Um mundo do usuário na instância de teste (salvo com todos os mods: a busca nunca o usa).
pub(crate) fn write_user_world(state: &AppState, pack: PackId) -> PathBuf {
    let world = InstanceDirs::for_pack(&state.paths, pack)
        .game_dir
        .join("saves")
        .join("Mundo de teste");
    std::fs::create_dir_all(world.join("region")).unwrap();
    std::fs::write(world.join("level.dat"), "semente=mundo do usuário").unwrap();
    std::fs::write(world.join("region/r.0.0.mca"), "chunks").unwrap();
    world
}

/// Hash de todos os arquivos de uma pasta (caminho e conteúdo).
pub(crate) fn tree_hash(dir: &Path) -> String {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                files.push((relative, std::fs::read(&path).unwrap()));
            }
        }
    }
    files.sort();
    let mut hasher = Sha256::new();
    for (path, bytes) in files {
        hasher.update(path.as_bytes());
        hasher.update(&bytes);
    }
    hex::encode(hasher.finalize())
}

#[derive(Default)]
pub(crate) struct Seen {
    pub(crate) events: StdMutex<Vec<OperationEvent>>,
    pub(crate) phases: StdMutex<Vec<GamePhase>>,
}

impl Seen {
    pub(crate) fn rounds_done(&self) -> usize {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    OperationEvent::Round {
                        result: Some(_),
                        ..
                    }
                )
            })
            .count()
    }

    fn asking(&self) -> usize {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| matches!(event, OperationEvent::Round { asking: true, .. }))
            .count()
    }
}

pub(crate) fn spawn(
    state: &Arc<AppState>,
    pack: PackId,
    mode: RunMode,
) -> (
    tokio::task::JoinHandle<Result<BisectView, AppError>>,
    Arc<Seen>,
) {
    let seen = Arc::new(Seen::default());
    let events = Arc::clone(&seen);
    let phases = Arc::clone(&seen);
    let sink = BisectSink {
        events: Arc::new(move |event| events.events.lock().unwrap().push(event)),
        game_state: Arc::new(move |game: &GameState| {
            phases.phases.lock().unwrap().push(game.state);
        }),
    };
    let state = Arc::clone(state);
    let task = tokio::spawn(async move { run(&state, pack, mode, sink).await });
    (task, seen)
}

pub(crate) async fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !ready() {
        assert!(Instant::now() < deadline, "esperando: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn start(symptom: Symptom) -> RunMode {
    RunMode::Start(BisectRequest {
        symptom,
        origin_crash: Some("abc123".into()),
        suspects: Vec::new(),
        server: false,
    })
}

/// Uma busca inteira acha o par e o jogo da rodada nunca fica aberto depois do veredito.
#[tokio::test(flavor = "multi_thread")]
async fn acha_o_par_de_ponta_a_ponta() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "bravo echo");
    let pack = register(&state, &root);
    let (task, seen) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    let view = task.await.unwrap().unwrap();
    let Some(SearchOutcome::Found {
        confidence,
        another_problem,
        ..
    }) = &view.outcome
    else {
        panic!("{:?}", view.outcome);
    };
    let names: BTreeSet<&str> = view
        .outcome_items
        .iter()
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(names, BTreeSet::from(["bravo.jar", "echo.jar"]));
    assert_eq!(*confidence, warden_bisect::CulpritConfidence::High);
    assert!(!another_problem);
    assert_eq!(view.status, BisectStatus::Finished);
    // game-state: busca do culpado e depois fechado.
    let phases = seen.phases.lock().unwrap().clone();
    assert_eq!(phases.first(), Some(&GamePhase::Bisecting));
    assert_eq!(phases.last(), Some(&GamePhase::Exited));
    assert!(state.tests.current().is_none());
    // As pastas da busca somem no fim; o resultado fica ligado ao travamento de origem.
    let dirs = Dirs::of(&state.paths, pack);
    assert!(!dirs.round_root.exists());
    assert!(!dirs.base.game_dir.exists());
    assert_eq!(
        searches_for(&dirs.state_dir, "abc123"),
        std::slice::from_ref(&view.id)
    );
    // O log de cada rodada.
    assert!(view.rounds.iter().all(|round| round.has_log));
    let log = round_log(&state.paths, pack, 0).unwrap();
    assert!(
        log.iter()
            .any(|line| line.text.contains("Couldn't place player in world"))
    );
}

/// D-12 item 7: a primeira busca gera o mundo de teste sem mods (servidor vanilla da mesma
/// versão, semente fixa), guarda o modelo e cada rodada abre uma cópia dele; a busca seguinte
/// reaproveita o modelo (sem abrir servidor), e mudar a versão do Minecraft gera de novo. O
/// mundo do usuário nunca é usado nem muda.
#[tokio::test(flavor = "multi_thread")]
async fn mundo_de_teste_gerado_uma_vez_e_copiado_a_cada_rodada() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    let user_world = write_user_world(&state, pack);
    let user_before = tree_hash(&user_world);
    assert!(!plan(&state, pack).await.unwrap().world_ready);

    let (task, seen) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    let view = task.await.unwrap().unwrap();
    assert!(matches!(view.outcome, Some(SearchOutcome::Found { .. })));
    // A tela foi avisada da geração (o "Criando o mundo de teste" e o fim dela).
    assert!(seen.events.lock().unwrap().iter().any(|event| matches!(
        event,
        OperationEvent::Stage { stage, .. } if stage == STAGE_WORLD
    )));
    // O modelo fica no estado da instância de teste, com o marcador da versão e da semente; a
    // pasta do servidor some e nenhum servidor fica aberto.
    let worlds = world::WorldDirs::of(&state.paths, pack);
    assert!(worlds.ready("1.20.1"));
    let template = std::fs::read_to_string(worlds.world().join("level.dat")).unwrap();
    assert_eq!(template.trim(), format!("semente={}", world::WORLD_SEED));
    assert!(
        !worlds.world().join("session.lock").exists(),
        "o modelo levou o session.lock"
    );
    assert!(
        !state
            .paths
            .instance_dir(pack)
            .join("bisect-world-server")
            .exists(),
        "a pasta do servidor ficou"
    );
    assert!(state.servers.current().is_none());
    assert!(plan(&state, pack).await.unwrap().world_ready);
    // Cada rodada abriu a cópia do mundo gerado (o jogo simulado lê o level.dat da cópia).
    for round in &view.rounds {
        let log = round_log(&state.paths, pack, round.number).unwrap();
        assert!(
            log.iter()
                .any(|line| line.text.contains(&seeded_world_line())),
            "rodada {} sem o mundo de teste gerado",
            round.number
        );
    }
    // As cópias somem com a instância da busca.
    assert!(!Dirs::of(&state.paths, pack).round_root.exists());

    // Segunda busca: o modelo é reaproveitado (um servidor que falha não é nem aberto).
    fake_server_mode(&root, Some("sair 3"));
    let (task, seen) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    let view = task.await.unwrap().unwrap();
    assert!(matches!(view.outcome, Some(SearchOutcome::Found { .. })));
    assert!(!seen.events.lock().unwrap().iter().any(|event| matches!(
        event,
        OperationEvent::Stage { stage, .. } if stage == STAGE_WORLD
    )));

    // Versão nova do Minecraft (modelo de outra versão): a busca tenta gerar de novo.
    let marker = worlds.world().with_file_name(world::MARKER_FILE);
    let text = std::fs::read_to_string(&marker).unwrap();
    std::fs::write(&marker, text.replace("1.20.1", "1.19.4")).unwrap();
    assert!(!plan(&state, pack).await.unwrap().world_ready);
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    let error = task.await.unwrap().unwrap_err();
    assert_eq!(error.code.to_string(), "bisect.TEST_WORLD_FAILED");
    assert_eq!(
        tree_hash(&user_world),
        user_before,
        "o mundo do usuário mudou"
    );
}

/// A geração que falha (o servidor fecha antes do "pronto") dá um erro claro, com o motivo nos
/// detalhes técnicos; a busca fica pausada antes da primeira rodada, sem modelo pela metade nem
/// servidor aberto, e "Continuar" tenta de novo. Uma porta ocupada não atrapalha.
#[tokio::test(flavor = "multi_thread")]
async fn geracao_que_falha_pausa_e_continuar_tenta_de_novo() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    fake_server_mode(&root, Some("sair 3"));
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    let error = task.await.unwrap().unwrap_err();
    assert_eq!(error.code.to_string(), "bisect.TEST_WORLD_FAILED");
    assert_eq!(error.params["minecraft"], "1.20.1");
    let detail = error.detail.clone().unwrap();
    assert!(detail.contains("server.EXITED_BEFORE_READY"), "{detail}");
    assert!(
        !detail.contains(&dir.path().display().to_string()),
        "{detail}"
    );
    let worlds = world::WorldDirs::of(&state.paths, pack);
    assert!(!worlds.ready("1.20.1"));
    assert!(
        !state
            .paths
            .instance_dir(pack)
            .join("bisect-world-server")
            .exists()
    );
    assert!(state.servers.current().is_none());
    assert!(state.tests.current().is_none());
    let saved = get(&state.paths, pack).unwrap().unwrap();
    assert_eq!(saved.status, BisectStatus::Paused);
    assert!(saved.rounds.is_empty());

    // O servidor volta a funcionar, com a primeira porta tentada ocupada.
    fake_server_mode(&root, None);
    let busy = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).unwrap();
    state
        .servers
        .set_first_port(busy.local_addr().unwrap().port());
    let (task, _) = spawn(&state, pack, RunMode::Resume);
    let view = task.await.unwrap().unwrap();
    let Some(SearchOutcome::Found { culprits, .. }) = &view.outcome else {
        panic!("{:?}", view.outcome);
    };
    assert_eq!(culprits, &["mods/charlie.jar".to_owned()]);
    assert!(worlds.ready("1.20.1"));
}

/// O servidor que não fecha com `stop` (encerrado à força depois de 60 s, no meio do "Saving
/// worlds") não deixa modelo: o mundo pode ter ficado pela metade e seria usado em todas as
/// buscas do pack. A busca pausa com o erro da geração.
#[tokio::test(flavor = "multi_thread")]
async fn servidor_encerrado_a_forca_nao_deixa_modelo() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    fake_server_mode(&root, Some("ignorar-stop"));
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    let error = tokio::time::timeout(Duration::from_secs(120), task)
        .await
        .expect("o servidor não foi encerrado à força")
        .unwrap()
        .unwrap_err();
    assert_eq!(error.code.to_string(), "bisect.TEST_WORLD_FAILED");
    assert!(
        error.detail.unwrap().contains("encerrado à força"),
        "sem o motivo nos detalhes"
    );
    let worlds = world::WorldDirs::of(&state.paths, pack);
    assert!(!worlds.ready("1.20.1"));
    assert!(!worlds.world().exists(), "o mundo pela metade virou modelo");
    assert!(state.servers.current().is_none());
    assert_eq!(
        get(&state.paths, pack).unwrap().unwrap().status,
        BisectStatus::Paused
    );
}

/// "Fechar o Warden" enquanto o servidor do mundo de teste salva e fecha também não deixa modelo: o
/// `level.dat` já existe, mas o resto do mundo pode ter ficado pela metade.
#[tokio::test(flavor = "multi_thread")]
async fn fechar_o_app_com_o_mundo_sendo_salvo_nao_deixa_modelo() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    fake_server_mode(&root, Some("ignorar-stop"));
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    wait_until("o servidor do mundo de teste fechando", || {
        state
            .servers
            .current()
            .is_some_and(|server| server.phase == ServerPhase::Stopping)
    })
    .await;
    state.servers.kill_all().await;
    let worlds = world::WorldDirs::of(&state.paths, pack);
    wait_until("a geração do mundo terminada", || {
        task.is_finished() || worlds.ready("1.20.1")
    })
    .await;
    assert!(!worlds.ready("1.20.1"), "o mundo pela metade virou modelo");
    let error = task.await.unwrap().unwrap_err();
    assert_eq!(error.code.to_string(), "bisect.TEST_WORLD_FAILED");
    assert!(!worlds.world().exists());
    assert!(state.servers.current().is_none());
}

/// Cancelar enquanto o servidor gera o mundo encerra o servidor na hora (a porta fica livre),
/// não deixa modelo pela metade e guarda a busca cancelada; o tempo esgotado também encerra o
/// servidor e vira o erro da geração.
#[tokio::test(flavor = "multi_thread")]
async fn cancelar_ou_esgotar_o_tempo_durante_a_geracao() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    // O servidor simulado demora 60 s para ficar pronto.
    fake_server_mode(&root, Some("lento 60000"));
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    wait_until("servidor do mundo de teste aberto", || {
        state
            .servers
            .current()
            .is_some_and(|server| server.port.is_some())
            && get(&state.paths, pack)
                .ok()
                .flatten()
                .is_some_and(|view| view.creating_world)
    })
    .await;
    let port = state.servers.current().unwrap().port.unwrap();
    cancel(&state.paths, pack).await.unwrap();
    let view = tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("a busca não parou em 5 s")
        .unwrap()
        .unwrap();
    assert!(matches!(
        view.outcome,
        Some(SearchOutcome::Cancelled { .. })
    ));
    assert!(view.rounds.is_empty());
    assert!(!view.creating_world);
    assert!(state.servers.current().is_none());
    assert!(
        warden_server::properties::port_is_free(port),
        "o servidor ficou aberto"
    );
    assert!(!world::WorldDirs::of(&state.paths, pack).ready("1.20.1"));
    assert!(
        !state
            .paths
            .instance_dir(pack)
            .join("bisect-world-server")
            .exists()
    );

    // Tempo esgotado (aqui, 2 s): o servidor é encerrado e a busca pausa com o erro.
    let limit = Duration::from_secs(2);
    state.tests.world_ready_limit.set(limit).unwrap();
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    let error = tokio::time::timeout(Duration::from_secs(60), task)
        .await
        .expect("o tempo da geração não esgotou")
        .unwrap()
        .unwrap_err();
    assert_eq!(error.code.to_string(), "bisect.TEST_WORLD_FAILED");
    assert!(
        error
            .detail
            .unwrap()
            .contains("server.READY_TIMEOUT seconds=2:")
    );
    assert!(state.servers.current().is_none());
    assert_eq!(
        get(&state.paths, pack).unwrap().unwrap().status,
        BisectStatus::Paused
    );
}

/// D18: sem o aceite da EULA, nenhum servidor abre e nenhum mundo é gerado: "trava ao entrar
/// no mundo" é recusado com o que fazer, e os outros sintomas vão só até o menu.
#[tokio::test(flavor = "multi_thread")]
async fn sem_eula_nao_gera_o_mundo() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state_without_eula(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    let shown = plan(&state, pack).await.unwrap();
    assert!(shown.quick_play);
    assert!(!shown.world_ready);
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    let error = task.await.unwrap().unwrap_err();
    assert_eq!(error.code.to_string(), "bisect.EULA_NEEDED");
    assert!(get(&state.paths, pack).unwrap().is_none());
    assert!(state.tests.current().is_none());

    // "Trava ao abrir o jogo" roda até o menu, sem mundo (o jogo simulado só trava no mundo).
    let (task, seen) = spawn(&state, pack, start(Symptom::CrashOnOpen));
    let view = task.await.unwrap().unwrap();
    assert_eq!(view.status, BisectStatus::Finished);
    assert!(!seen.events.lock().unwrap().iter().any(|event| matches!(
        event,
        OperationEvent::Stage { stage, .. } if stage == STAGE_WORLD
    )));
    let log = round_log(&state.paths, pack, 0).unwrap();
    assert!(!log.iter().any(|line| line.text.contains("Mundo de teste")));
    assert!(!world::WorldDirs::of(&state.paths, pack).ready("1.20.1"));
    assert!(
        !state
            .paths
            .instance_dir(pack)
            .join("bisect-world-server")
            .exists()
    );
    // Nenhum eula.txt em lugar nenhum (nem o servidor nem a pasta dele chegaram a existir).
    assert!(!world::WorldDirs::of(&state.paths, pack).world().exists());
    assert_eq!(files_named(dir.path(), "eula.txt"), Vec::<PathBuf>::new());
}

/// Os arquivos com este nome em qualquer lugar da pasta.
fn files_named(root: &Path, name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if entry.file_name() == name {
                found.push(path);
            }
        }
    }
    found
}

/// CA-T25-03: cancelar no meio encerra o jogo em até 5 s, apaga a instância da busca, guarda o
/// resultado parcial e não altera o pack, a instância de teste nem os mundos (hash antes e
/// depois).
#[tokio::test(flavor = "multi_thread")]
async fn ca_t25_03_cancelar_no_meio() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    let world = write_user_world(&state, pack);
    let test_dirs = InstanceDirs::for_pack(&state.paths, pack);
    let before = (
        tree_hash(&root),
        tree_hash(&test_dirs.game_dir),
        tree_hash(&world),
    );

    let (task, seen) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    // Espera duas rodadas terminarem e a terceira abrir o jogo.
    wait_until("duas rodadas", || seen.rounds_done() >= 2).await;
    wait_until("jogo da terceira rodada", || {
        control_of(pack)
            .and_then(|control| control.current.lock().unwrap().clone())
            .is_some_and(|current| current.number == 2)
            && state.tests.current().is_some()
    })
    .await;
    let clock = Instant::now();
    cancel(&state.paths, pack).await.unwrap();
    let view = tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("a busca não parou em 5 s")
        .unwrap()
        .unwrap();
    assert!(clock.elapsed() < Duration::from_secs(5));
    let Some(SearchOutcome::Cancelled { suspects }) = &view.outcome else {
        panic!("{:?}", view.outcome);
    };
    assert!(suspects.contains(&"mods/charlie.jar".to_owned()));
    assert_eq!(view.status, BisectStatus::Finished);
    let dirs = Dirs::of(&state.paths, pack);
    assert!(!dirs.round_root.exists(), "a instância da busca ficou");
    assert!(!dirs.base.game_dir.exists(), "a base da busca ficou");
    assert!(state.tests.current().is_none());
    let after = (
        tree_hash(&root),
        tree_hash(&test_dirs.game_dir),
        tree_hash(&world),
    );
    assert_eq!(
        before, after,
        "o pack, a instância de teste ou o mundo mudaram"
    );
    // Cancelar de novo: já terminou.
    assert!(cancel(&state.paths, pack).await.is_err());
}

/// CA-T25-03: pausar e "reabrir o app" continua da rodada seguinte, a partir do
/// `state/bisect.json`.
#[tokio::test(flavor = "multi_thread")]
async fn ca_t25_03_pausar_e_continuar_da_rodada_seguinte() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    let (task, seen) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    wait_until("primeira rodada", || seen.rounds_done() >= 1).await;
    pause(pack).unwrap();
    let paused = task.await.unwrap().unwrap();
    assert_eq!(paused.status, BisectStatus::Paused);
    assert!(paused.outcome.is_none());
    let done = paused.rounds.len();
    assert!(done >= 1);
    assert!(pause(pack).is_err(), "nada rodando para pausar");

    // O app fechou e abriu de novo: só o arquivo de estado sobrou.
    let saved = get(&state.paths, pack).unwrap().unwrap();
    assert_eq!(saved.status, BisectStatus::Paused);
    assert_eq!(saved.rounds.len(), done);
    let (task, _) = spawn(&state, pack, RunMode::Resume);
    let view = task.await.unwrap().unwrap();
    assert_eq!(view.rounds[done].number, u32::try_from(done).unwrap());
    let Some(SearchOutcome::Found { culprits, .. }) = &view.outcome else {
        panic!("{:?}", view.outcome);
    };
    assert_eq!(culprits, &["mods/charlie.jar".to_owned()]);
    // Nenhuma rodada repetida: a rodada 0 só aparece uma vez.
    let reproduce = view
        .rounds
        .iter()
        .filter(|round| matches!(round.kind, RoundKind::Reproduce { .. }))
        .count();
    assert_eq!(reproduce, 1);
    let (task, _) = spawn(&state, pack, RunMode::Resume);
    assert!(task.await.unwrap().is_err(), "busca terminada não continua");
}

/// "Fechar o Warden" (ou "Parar jogo") no meio de uma rodada pausa a busca: o jogo fecha, a
/// rodada interrompida não conta e nenhuma rodada nova abre.
#[tokio::test(flavor = "multi_thread")]
async fn fechar_o_app_no_meio_pausa_sem_contar_a_rodada() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    let (task, seen) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    wait_until("primeira rodada", || seen.rounds_done() >= 1).await;
    wait_until("jogo da rodada seguinte", || {
        control_of(pack)
            .and_then(|control| control.current.lock().unwrap().clone())
            .is_some_and(|current| current.number == 1)
            && state.tests.current().is_some()
    })
    .await;
    assert!(
        state.tests.stop_all(Duration::from_secs(10)).await,
        "a busca não parou"
    );
    let view = task.await.unwrap().unwrap();
    assert_eq!(view.status, BisectStatus::Paused);
    assert_eq!(view.rounds.len(), 1, "a rodada interrompida contou");
    assert!(state.tests.current().is_none());
    let saved = get(&state.paths, pack).unwrap().unwrap();
    assert_eq!(saved.status, BisectStatus::Paused);
}

/// Modo assistido pelo app: cada rodada pergunta ao entrar no mundo; a resposta conta.
#[tokio::test(flavor = "multi_thread")]
async fn modo_assistido_pergunta_em_cada_rodada() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    // O jogo simulado não falha sozinho: o "problema" só a pessoa vê.
    write_pack(&root, "nenhum-jar-com-este-nome");
    let pack = register(&state, &root);
    let (task, seen) = spawn(&state, pack, start(Symptom::Assisted));
    let mods = Dirs::of(&state.paths, pack).round.game_dir.join("mods");
    let mut answered = 0;
    while !task.is_finished() {
        if seen.asking() > answered {
            let happened = mods.join("foxtrot.jar").exists();
            answer(
                pack,
                if happened {
                    AssistedAnswer::Happened
                } else {
                    AssistedAnswer::NotHappened
                },
            )
            .unwrap();
            answered += 1;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let view = task.await.unwrap().unwrap();
    let Some(SearchOutcome::Found { culprits, .. }) = &view.outcome else {
        panic!("{:?}", view.outcome);
    };
    assert_eq!(culprits, &["mods/foxtrot.jar".to_owned()]);
    assert!(
        view.rounds
            .iter()
            .all(|round| matches!(round.verdict, Verdict::UserYes | Verdict::UserNo))
    );
    assert!(answer(pack, AssistedAnswer::Happened).is_err());
}

/// Manda o jogo simulado da rodada fechar: o código de saída e, se houver, o que ele deixa antes
/// (`WardenFakeGame`, `EXIT_FILE`). Gravado inteiro, com troca de nome.
fn close_game(state: &AppState, pack: PackId, order: &str) {
    let dir = Dirs::of(&state.paths, pack).round.game_dir;
    let staged = dir.join("sair-agora.parte");
    std::fs::write(&staged, order).unwrap();
    std::fs::rename(&staged, dir.join("sair-agora.txt")).unwrap();
}

/// A busca com o servidor local (D-13) no modo assistido.
fn start_assisted_on_server() -> RunMode {
    RunMode::Start(BisectRequest {
        symptom: Symptom::Assisted,
        origin_crash: None,
        suspects: Vec::new(),
        server: true,
    })
}

/// Modo assistido: quem testa, fecha o jogo (código 0) e só depois volta ao Warden ainda encontra
/// a pergunta, e a resposta conta.
#[tokio::test(flavor = "multi_thread")]
async fn modo_assistido_responder_depois_de_fechar_o_jogo() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "nenhum-jar-com-este-nome");
    let pack = register(&state, &root);
    let (task, seen) = spawn(&state, pack, start(Symptom::Assisted));
    // A rodada 0 tenta reproduzir o problema três vezes.
    for round in 1..=3 {
        wait_until("a pergunta da rodada", || seen.asking() == round).await;
        close_game(&state, pack, "0");
        wait_until("o jogo fechado", || !state.tests.has_game()).await;
        answer(pack, AssistedAnswer::NotHappened).expect("a pergunta sumiu com o jogo");
    }
    let view = task.await.unwrap().unwrap();
    let verdicts: Vec<&Verdict> = view.rounds.iter().map(|round| &round.verdict).collect();
    assert_eq!(verdicts, [&Verdict::UserNo; 3]);
    assert_eq!(view.outcome, Some(SearchOutcome::NotReproduced));
}

/// Modo assistido com a pergunta na tela: o jogo que travou marca a rodada sem esperar a resposta
/// (SPEC T25): código diferente de 0, crash report ou um sinal de falha ainda aberto no log.
#[tokio::test(flavor = "multi_thread")]
async fn modo_assistido_travar_com_a_pergunta_aberta_marca_sozinho() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "nenhum-jar-com-este-nome");
    let pack = register(&state, &root);
    for order in ["1", "0 crash", "0 sinal"] {
        let (task, seen) = spawn(&state, pack, start(Symptom::Assisted));
        wait_until("a pergunta da rodada", || seen.asking() == 1).await;
        close_game(&state, pack, order);
        wait_until("a rodada marcada sozinha", || seen.rounds_done() >= 1).await;
        cancel(&state.paths, pack).await.unwrap();
        let view = task.await.unwrap().unwrap();
        assert_eq!(
            view.rounds[0].verdict,
            Verdict::FailedSame,
            "saída: {order}"
        );
    }
}

/// "Fechar o Warden" com o jogo já fechado e a pergunta aberta pausa a busca, sem contar a rodada.
#[tokio::test(flavor = "multi_thread")]
async fn fechar_o_app_com_a_pergunta_aberta_e_o_jogo_fechado_pausa() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "nenhum-jar-com-este-nome");
    let pack = register(&state, &root);
    let (task, seen) = spawn(&state, pack, start(Symptom::Assisted));
    wait_until("a pergunta da rodada", || seen.asking() == 1).await;
    close_game(&state, pack, "0");
    wait_until("o jogo fechado", || !state.tests.has_game()).await;
    assert!(
        state.tests.stop_all(Duration::from_secs(10)).await,
        "a busca não parou"
    );
    let view = task.await.unwrap().unwrap();
    assert_eq!(view.status, BisectStatus::Paused);
    assert!(view.rounds.is_empty(), "a rodada interrompida contou");
    assert!(answer(pack, AssistedAnswer::Happened).is_err());
}

/// Modo assistido com o servidor local: depois de o jogo fechar, nem as linhas do servidor nem o
/// fechamento normal dele apagam a pergunta; o servidor que cai marca a rodada.
#[tokio::test(flavor = "multi_thread")]
async fn modo_assistido_com_servidor_responder_depois_de_fechar_o_jogo() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "");
    std::fs::write(root.join(".warden-fake-game"), "entrar-servidor 300").unwrap();
    // O servidor só barra jogadores quando o teste puser o jar "intruso" na pasta dele.
    fake_server_mode(&root, Some("culpado intruso"));
    let pack = register(&state, &root);
    let (task, seen) = spawn(&state, pack, start_assisted_on_server());

    wait_until("a pergunta da rodada", || seen.asking() == 1).await;
    close_game(&state, pack, "0");
    wait_until("o jogo fechado", || !state.tests.has_game()).await;
    let port = state.servers.current().unwrap().port.unwrap();
    let server_mods = Dirs::of(&state.paths, pack).server.round.join("mods");
    std::fs::create_dir_all(&server_mods).unwrap();
    std::fs::write(server_mods.join("intruso.jar"), "").unwrap();
    let mut late = std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    late.write_all(b"Atrasado\n").unwrap();
    let log = Dirs::of(&state.paths, pack)
        .state_dir
        .join(LOGS_DIR)
        .join(get(&state.paths, pack).unwrap().unwrap().id)
        .join("round-0/server/output.log");
    wait_until("o sinal de falha no log do servidor", || {
        std::fs::read_to_string(&log).is_ok_and(|text| text.contains("conflito simulado"))
    })
    .await;
    state.servers.send_command(pack, "stop").await.unwrap();
    wait_until("o servidor fechado", || {
        warden_server::properties::port_is_free(port)
    })
    .await;
    answer(pack, AssistedAnswer::NotHappened).expect("a pergunta sumiu com o servidor");

    // Na rodada seguinte, o servidor cai com a pergunta aberta: a rodada é marcada sozinha.
    wait_until("a pergunta da segunda rodada", || seen.asking() == 2).await;
    close_game(&state, pack, "0");
    wait_until("o jogo fechado", || !state.tests.has_game()).await;
    // O servidor simulado só fecha com `stop`: o crash report é o que diz que ele caiu.
    let reports = Dirs::of(&state.paths, pack)
        .server
        .round
        .join("crash-reports");
    std::fs::create_dir_all(&reports).unwrap();
    std::fs::write(
        reports.join("crash-teste-server.txt"),
        "---- Minecraft Crash Report ----\nDescription: Exception in server tick loop\n\n\
         java.lang.IllegalStateException: queda simulada\n\tat com.example.Queda.tick(Queda.java:7)\n",
    )
    .unwrap();
    state.servers.send_command(pack, "stop").await.unwrap();
    wait_until("a rodada marcada sozinha", || seen.rounds_done() >= 2).await;
    cancel(&state.paths, pack).await.unwrap();
    let view = task.await.unwrap().unwrap();
    assert_eq!(view.rounds[0].verdict, Verdict::UserNo);
    assert_eq!(view.rounds[1].verdict, Verdict::FailedSame);
}

/// Modo assistido com o servidor local: o servidor que sai sozinho antes do "Done", mesmo com
/// código 0 (como o do Fabric quando um mod falha), travou: marca a rodada, sem pergunta.
#[tokio::test(flavor = "multi_thread")]
async fn modo_assistido_servidor_que_sai_com_0_antes_de_abrir_travou() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "");
    let pack = register(&state, &root);
    // O mundo de teste sai antes, com o servidor funcionando.
    let java = java().unwrap();
    let runtime = warden_launcher::JavaRuntime {
        java: java.clone(),
        launcher: java,
        major: 17,
    };
    let handle = state.operations.start(BISECT_RUN, Some(pack), true);
    world::ensure(&state, pack, &root, "1.20.1", &runtime, &handle)
        .await
        .unwrap();
    fake_server_mode(&root, Some("sair 0"));
    let (task, seen) = spawn(&state, pack, start_assisted_on_server());
    let view = task.await.unwrap().unwrap();
    assert!(!view.rounds.is_empty());
    for round in &view.rounds {
        assert_eq!(
            round.verdict,
            Verdict::FailedSame,
            "rodada {}",
            round.number
        );
        assert!(round.server_failed);
        assert!(!round.has_log, "o jogo abriu sem servidor");
    }
    assert_eq!(seen.asking(), 0);
}

/// O diálogo: quantos mods, a estimativa e se o mundo de teste já foi gerado.
#[tokio::test(flavor = "multi_thread")]
async fn plano_e_recusas() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    // Um mundo do usuário na instância de teste não serve de mundo de teste.
    write_user_world(&state, pack);
    let shown = plan(&state, pack).await.unwrap();
    assert_eq!(shown.searched, 6);
    assert!(shown.quick_play);
    assert!(!shown.world_ready);
    assert_eq!(shown.minecraft, "1.20.1");
    assert_eq!(shown.estimate.rounds_min, 3 + 4);
    assert_eq!(search_id(0), "19700101-000000-000");
    assert_eq!(search_id(1_791_158_153_471), "20261004-235553-471");
}

/// O mundo de teste com o servidor vanilla de verdade (baixa o `server.jar` da Mojang e gera o
/// mundo; QUALITY §4.1, "Servidor local real"). Sob demanda:
/// `WARDEN_TEST_REAL_SERVER=1 cargo nextest run -p warden-app --run-ignored only -E 'test(/mundo_de_teste_com_servidor_vanilla_real/)'`,
/// com um Java 17+ em `WARDEN_TEST_JAVA` ou `JAVA_HOME` (`WARDEN_TEST_JAVA_MAJOR`, padrão 21) e
/// a versão em `WARDEN_TEST_MINECRAFT` (padrão 1.20.1).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "servidor"]
async fn mundo_de_teste_com_servidor_vanilla_real() {
    assert!(
        std::env::var_os(world::REAL_SERVER_ENV).is_some(),
        "rode com {}=1 (o prazo do servidor de verdade é o do app)",
        world::REAL_SERVER_ENV
    );
    let dir = tempfile::tempdir().unwrap();
    let java = java().expect("Java 17+ em WARDEN_TEST_JAVA ou JAVA_HOME");
    let major = std::env::var("WARDEN_TEST_JAVA_MAJOR")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(21);
    let minecraft = std::env::var("WARDEN_TEST_MINECRAFT").unwrap_or_else(|_| "1.20.1".to_owned());
    let state = test_state(dir.path());
    state
        .settings
        .set_eula_accepted_at(Some("2026-10-18T12:00:00Z".into()))
        .unwrap();
    state.servers.set_first_port(free_port());
    let root = dir.path().join("pack");
    std::fs::create_dir_all(&root).unwrap();
    let pack = PackId::new();
    let handle = state.operations.start(BISECT_RUN, Some(pack), true);
    let runtime = warden_launcher::JavaRuntime {
        java: java.clone(),
        launcher: java,
        major,
    };
    let clock = Instant::now();
    let template = world::ensure(&state, pack, &root, &minecraft, &runtime, &handle)
        .await
        .unwrap();
    eprintln!(
        "mundo de teste do Minecraft {minecraft} gerado em {:?}",
        clock.elapsed()
    );
    // O level.dat de verdade é NBT comprimido com gzip.
    let level = std::fs::read(template.join("level.dat")).unwrap();
    assert_eq!(&level[..2], &[0x1f, 0x8b]);
    assert!(!template.join("session.lock").exists());
    let worlds = world::WorldDirs::of(&state.paths, pack);
    assert!(worlds.ready(&minecraft));
    assert!(
        !state
            .paths
            .instance_dir(pack)
            .join("bisect-world-server")
            .exists()
    );
    assert!(state.servers.current().is_none());
    // A segunda vez reaproveita o modelo, sem servidor.
    let clock = Instant::now();
    world::ensure(&state, pack, &root, &minecraft, &runtime, &handle)
        .await
        .unwrap();
    assert!(clock.elapsed() < Duration::from_secs(1));
}

/// O pack muda enquanto a base da busca baixa um mod: a mudança não espera a rede, e a busca
/// começa com os itens e o loader do pack que foi copiado.
#[tokio::test(flavor = "multi_thread")]
async fn pack_mudado_durante_a_copia_da_base_e_o_que_a_busca_usa() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let gate = NetGate::start().await;
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let jar = fabric_jar("golfe", &[]);
    let url = gate.url("/files/golfe.jar");
    let meta = format!(
        "name = \"Golfe\"\nfilename = \"golfe.jar\"\nside = \"both\"\n\n[download]\n\
         url = \"{url}\"\nhash-format = \"sha256\"\nhash = \"{}\"\n",
        sha256(&jar)
    );
    std::fs::write(root.join("mods/golfe.pw.toml"), &meta).unwrap();
    let text = std::fs::read_to_string(root.join("index.toml")).unwrap();
    let mut index = PackIndex::parse(&text).unwrap().value;
    let mut entry = IndexEntry::new("mods/golfe.pw.toml", &sha256(meta.as_bytes()));
    entry.metafile = true;
    index.files.push(entry);
    std::fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
    let pack = register(&state, &root);
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnOpen));
    tokio::time::timeout(
        Duration::from_secs(60),
        gate.reached("GET", "/files/golfe.jar"),
    )
    .await
    .expect("a busca não pediu o jar");

    {
        let _lock = tokio::time::timeout(Duration::from_secs(60), state.locks.write(pack))
            .await
            .expect("a mudança no pack esperou a rede da busca");
        index.files.retain(|entry| entry.file != "mods/echo.jar");
        std::fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
        std::fs::remove_file(root.join("mods/echo.jar")).unwrap();
        let text = std::fs::read_to_string(root.join("pack.toml")).unwrap();
        std::fs::write(root.join("pack.toml"), text.replace("fabric", "quilt")).unwrap();
    }
    gate.answer("GET", "/files/golfe.jar", Answer::bytes(jar));
    let dirs = Dirs::of(&state.paths, pack);
    wait_until("a busca nova", || {
        dirs.state_dir.join("bisect.json").is_file()
    })
    .await;
    let saved = BisectState::load(&dirs.state_dir).unwrap().unwrap();
    let _ = cancel(&state.paths, pack).await;
    let _ = task.await.unwrap();
    let items: Vec<&str> = saved
        .search
        .universe()
        .items()
        .iter()
        .map(|item| item.path.as_str())
        .collect();
    assert!(items.contains(&"mods/golfe.pw.toml"), "{items:?}");
    assert!(!items.contains(&"mods/echo.jar"), "{items:?}");
    assert_eq!(saved.loader.as_deref(), Some("quilt"));
}

/// Uma busca que começa enquanto a instância é recriada espera, e só então lê o que sobrou.
#[tokio::test(flavor = "multi_thread")]
async fn continuar_a_busca_espera_a_instancia_ser_recriada() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    // Uma busca pausada antes da primeira rodada.
    fake_server_mode(&root, Some("sair 3"));
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    task.await.unwrap().unwrap_err();
    let state_dir = Dirs::of(&state.paths, pack).state_dir;
    assert!(state_dir.join("bisect.json").is_file());

    let recreating = state.locks.write(pack).await;
    let (task, _) = spawn(&state, pack, RunMode::Resume);
    wait_until("a busca na fila da trava", || {
        assert!(!task.is_finished(), "a busca não esperou a trava");
        state
            .operations
            .list()
            .iter()
            .any(|operation| operation.state == crate::operations::OperationState::WaitingForLock)
    })
    .await;
    std::fs::remove_dir_all(&state_dir).unwrap();
    drop(recreating);
    let error = task.await.unwrap().unwrap_err();
    assert_eq!(error.code.to_string(), "bisect.NOT_FOUND");
}

/// mixin-bisect-5: o nível da linha chega ao acompanhamento, do jogo e do servidor local. O mixin
/// opcional que falha com aviso não decide a rodada; o obrigatório decide.
#[test]
fn aviso_de_mixin_opcional_nao_decide_a_rodada() {
    use warden_launcher::log::{LogParser, LogSource};

    for from_server in [false, true] {
        let decided = |level: &str| {
            let mut watched = Watched::new(WatchConfig {
                minecraft: "1.21.1".into(),
                loader: warden_perf::Loader::NeoForge,
                goal: warden_bisect::Goal::World,
                log_line: None,
                assisted: false,
                freeze_ms: 60_000,
                max_ms: 600_000,
                stability_ms: 20_000,
            });
            let raw = format!(
                "[19:53:26] [main/{level}] [mixin/]: Mixin apply for mod x failed x.mixins.json:M"
            );
            let lines = LogParser::new(LogSource::Stdout).push(&raw, 1);
            assert_eq!(lines.len(), 1);
            observe(&mut watched, &lines[0], 1, from_server)
        };
        assert!(!decided("WARN"), "servidor: {from_server}");
        assert!(decided("FATAL"), "servidor: {from_server}");
    }
}

/// A linha do Mixin no `output.log`. O mesmo mixin sai com aviso (opcional) ou erro (obrigatório).
fn mixin_line(level: &str, name: &str) -> String {
    format!(
        "[19:53:26] [main/{level}] [mixin/]: Mixin apply for mod {name} failed \
         {name}.mixins.json:MixinQuebrado from mod {name} -> net.minecraft.class_310: \
         org.spongepowered.asm.mixin.injection.throwables.InvalidInjectionException \
         Critical injection failure: @Inject annotation on x could not find any targets"
    )
}

/// Uma rodada que falhou com o log e a exceção do crash report dados: a falha que o
/// acompanhamento viu e o hash da assinatura da D-06, lidos dos arquivos como no app.
fn failed_round(log: &[String], exception: Option<&str>) -> (Failure, Option<String>) {
    use warden_launcher::log::{LogParser, LogSource};

    let root = tempfile::tempdir().unwrap();
    let session = root.path().join("rodada");
    let game_dir = root.path().join("minecraft");
    std::fs::create_dir_all(&session).unwrap();
    std::fs::create_dir_all(game_dir.join("crash-reports")).unwrap();
    std::fs::write(session.join("output.log"), log.join("\n")).unwrap();
    let report = exception.map(|exception| {
        format!(
            "---- Minecraft Crash Report ----\n\nTime: 2026-10-13 12:00:01\n\
             Description: Initializing game\n\n{exception}\n\
             \tat com.example.meumod.Main.init(Main.java:41)\n"
        )
    });
    if let Some(report) = &report {
        std::fs::write(game_dir.join("crash-reports").join("crash-1.txt"), report).unwrap();
    }
    let mut watched = Watched::new(WatchConfig {
        minecraft: "1.20.1".into(),
        loader: warden_perf::Loader::Fabric,
        goal: Goal::World,
        log_line: None,
        assisted: false,
        freeze_ms: 60_000,
        max_ms: 600_000,
        stability_ms: 20_000,
    });
    let mut parser = LogParser::new(LogSource::Stdout);
    for raw in log {
        for line in parser.push(raw, 1) {
            observe(&mut watched, &line, 1, false);
        }
    }
    let Decision::Failed(failure) = watched.watcher.exit(Some(-1), report.as_deref(), 2) else {
        panic!("a rodada não falhou");
    };
    let spec = GameSpec::new(
        "1.20.1",
        warden_launcher::LoaderSpec::Fabric {
            version: "0.16.14".into(),
        },
    )
    .unwrap();
    let files = SessionFiles {
        session_dir: Some(session),
        game_dir,
        started_at: UNIX_EPOCH,
    };
    let hash = crash_hash_of(&failure, &files, &spec, Some(-1));
    (failure, hash)
}

/// A frase do Forge ("Mixin apply failed …") tem um padrão próprio no catálogo
/// (`mixin.apply_failed`), e o mesmo filtro vale para ela: o aviso não vira assinatura.
#[test]
fn a_frase_de_mixin_do_forge_passa_pelo_mesmo_filtro() {
    let line = |level: &str, config: &str| {
        format!(
            "[19:53:26] [main/{level}] [mixin/]: Mixin apply failed {config}:MixinQuebrado -> \
             net.minecraft.class_310: \
             org.spongepowered.asm.mixin.injection.throwables.InvalidInjectionException \
             Critical injection failure"
        )
    };

    let (failure, hash) = failed_round(&[line("WARN", "x.mixins.json")], None);
    assert_ne!(failure.anchor, Anchor::Mixin);
    assert_eq!(hash, None);

    for config in ["x.mixins.json", "mixins.x.json"] {
        let (failure, hash) = failed_round(&[line("FATAL", config)], None);
        assert_eq!(failure.anchor, Anchor::Mixin, "{config}");
        assert!(hash.is_some(), "{config}");
    }
}

/// mixin-bisect-5: o aviso do mixin opcional está no log de toda rodada com aquele mod ligado, e
/// o catálogo o põe na frente do crash report. Ele não pode fazer duas quedas diferentes parecerem
/// a mesma, nem esconder a dependência que faltou.
#[test]
fn aviso_de_mixin_opcional_nao_junta_quedas_diferentes() {
    struct Lookup;
    impl PackLookup for Lookup {
        fn item_of_mod(&self, mod_id: &str) -> Option<String> {
            Some(format!("mods/{mod_id}.pw.toml"))
        }
        fn item_of_class(&self, _class: &str) -> Option<String> {
            Some("mods/biblioteca.pw.toml".into())
        }
    }
    let enabled = BTreeSet::from(["mods/meumod.pw.toml".to_owned()]);
    let warning = [mixin_line("WARN", "opcional")];
    let mut target = Target::default();
    let mut judge = |(failure, hash): (Failure, Option<String>)| {
        assert_eq!(failure.anchor, Anchor::CrashReport);
        judge_failure(
            &failure,
            hash.as_deref(),
            CleanExit::MaybeUser,
            &Symptom::CrashOnOpen,
            &mut target,
            &enabled,
            &Lookup,
        )
    };
    let problem = Some("java.lang.IllegalStateException: problema");
    let other = Some("java.lang.NullPointerException: outra causa");
    assert_eq!(judge(failed_round(&warning, problem)), Verdict::FailedSame);
    assert_eq!(judge(failed_round(&warning, problem)), Verdict::FailedSame);
    assert_eq!(judge(failed_round(&warning, other)), Verdict::FailedOther);
    let (mut failure, hash) = failed_round(&warning, other);
    failure
        .missing_classes
        .push(warden_bisect::watch::MissingClass {
            class: "com.example.biblioteca.Api".into(),
            needed_by: Some("meumod".into()),
        });
    assert_eq!(
        judge((failure, hash)),
        Verdict::Inferred {
            from: "mods/meumod.pw.toml".into(),
            to: "mods/biblioteca.pw.toml".into(),
        }
    );
}

/// A assinatura da D-06 continua valendo quando é a da falha que decidiu a rodada: a do crash
/// report sem mixin no log e a do mixin obrigatório. Com um opcional antes dele, a assinatura é a
/// do opcional e não conta.
#[test]
fn assinatura_do_mixin_so_conta_quando_ele_decidiu_a_rodada() {
    let crash = Some("java.lang.IllegalStateException: problema");
    assert!(failed_round(&["abrindo".to_owned()], crash).1.is_some());

    let (failure, hash) = failed_round(&[mixin_line("ERROR", "quebrado")], None);
    assert_eq!(failure.anchor, Anchor::Mixin);
    assert!(hash.is_some());

    let both = [
        mixin_line("WARN", "opcional"),
        mixin_line("ERROR", "quebrado"),
    ];
    let (failure, hash) = failed_round(&both, None);
    assert_eq!(failure.anchor, Anchor::Mixin);
    assert!(failure.signature.contains("quebrado.mixins.json"));
    assert_eq!(hash, None);
}

/// Uma busca assistida com o servidor local e o mundo de teste já gerado (com o servidor simulado
/// no modo normal). O jogo simulado abre e não entra; daqui em diante o servidor usa `mode`.
async fn assisted_with_world(state: &AppState, root: &Path, mode: Option<&str>) -> PackId {
    write_pack(root, "");
    std::fs::write(root.join(".warden-fake-game"), "filhos 1").unwrap();
    fake_server_mode(root, None);
    let pack = register(state, root);
    let java = java().unwrap();
    let runtime = warden_launcher::JavaRuntime {
        java: java.clone(),
        launcher: java,
        major: 17,
    };
    let handle = state.operations.start(BISECT_RUN, Some(pack), true);
    world::ensure(state, pack, root, "1.20.1", &runtime, &handle)
        .await
        .unwrap();
    handle.finish(Ok(())).unwrap();
    fake_server_mode(root, mode);
    pack
}

/// A rodada espera o servidor local que já está aberto (a validação de um pacote, por exemplo).
/// Cancelar nessa espera cancela a busca na hora, com as pastas dela apagadas.
#[tokio::test(flavor = "multi_thread")]
async fn a_rodada_espera_o_outro_servidor_e_da_para_cancelar() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let pack = assisted_with_world(&state, &dir.path().join("pack"), None).await;
    let other = PackId::new();
    let validation =
        state
            .operations
            .start(OperationKind::new("export.serverPack"), Some(other), true);
    let open = state.servers.begin(other, &validation).await.unwrap();
    let (task, _seen) = spawn(&state, pack, start_assisted_on_server());
    let round = Dirs::of(&state.paths, pack).server.round;
    wait_until("a rodada esperando o outro servidor", || {
        round.is_dir()
            && state.operations.list().iter().any(|operation| {
                operation.pack_id == Some(pack) && operation.state == OperationState::WaitingForLock
            })
    })
    .await;
    assert_eq!(state.servers.current().unwrap().pack_id, other);
    cancel(&state.paths, pack).await.unwrap();
    let view = tokio::time::timeout(Duration::from_secs(20), task)
        .await
        .expect("a busca continuou esperando")
        .unwrap()
        .unwrap();
    assert!(matches!(
        view.outcome,
        Some(SearchOutcome::Cancelled { .. })
    ));
    assert!(view.rounds.is_empty());
    assert!(!state.paths.instance_dir(pack).join("bisect-base").exists());
    assert_eq!(state.servers.current().unwrap().pack_id, other);
    open.finish().await;
}

/// "Fechar o Warden" com o servidor da rodada aberto (o jogo já aberto, ou o servidor ainda
/// abrindo) pausa a busca sem contar a rodada: quem encerrou o servidor foi o Warden, ele não
/// travou.
#[tokio::test(flavor = "multi_thread")]
async fn fechar_o_app_com_o_servidor_da_rodada_aberto_pausa_sem_veredito() {
    for (mode, phase) in [
        (None, ServerPhase::Ready),
        (Some("lento 60000"), ServerPhase::Starting),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let Some(state) = fake_state(dir.path()) else {
            return;
        };
        let pack = assisted_with_world(&state, &dir.path().join("pack"), mode).await;
        let (task, seen) = spawn(&state, pack, start_assisted_on_server());
        wait_until("o servidor da rodada aberto", || {
            state
                .servers
                .current()
                .is_some_and(|server| server.phase == phase && server.port.is_some())
                && (state.tests.has_game() || phase == ServerPhase::Starting)
        })
        .await;
        // As duas metades do "Fechar o Warden" (`test_quit_app`), com a saída do servidor lida
        // pela rodada antes da segunda.
        state.servers.kill_all().await;
        wait_until("a rodada terminada", || {
            task.is_finished() || seen.rounds_done() >= 1
        })
        .await;
        assert!(
            state.tests.stop_all(Duration::from_secs(10)).await,
            "a busca não parou"
        );
        let view = task.await.unwrap().unwrap();
        assert!(view.rounds.is_empty(), "{phase:?}: {:?}", view.rounds);
        assert_eq!(view.status, BisectStatus::Paused);
        let saved = BisectState::load(&Dirs::of(&state.paths, pack).state_dir)
            .unwrap()
            .unwrap();
        assert_eq!(saved.target, Target::default());
        assert!(state.servers.current().is_none());
    }
}

/// Cancelar enquanto o servidor da rodada fecha não espera os 60 s do `stop`: ele é encerrado na
/// hora, e a rodada que já tinha veredito continua valendo.
#[tokio::test(flavor = "multi_thread")]
async fn cancelar_com_o_servidor_da_rodada_fechando_encerra_na_hora() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    let pack = assisted_with_world(&state, &root, Some("ignorar-stop")).await;
    std::fs::write(root.join(".warden-fake-game"), "entrar-servidor 300").unwrap();
    let (task, seen) = spawn(&state, pack, start_assisted_on_server());
    wait_until("a pergunta da rodada", || seen.asking() == 1).await;
    answer(pack, AssistedAnswer::NotHappened).unwrap();
    wait_until("o servidor da rodada fechando", || {
        state
            .servers
            .current()
            .is_some_and(|server| server.phase == ServerPhase::Stopping)
    })
    .await;
    let port = state.servers.current().unwrap().port.unwrap();
    cancel(&state.paths, pack).await.unwrap();
    // Bem menos que os 60 s do `stop`, com folga para uma máquina lenta.
    let view = tokio::time::timeout(Duration::from_secs(20), task)
        .await
        .expect("a busca esperou o servidor fechar sozinho")
        .unwrap()
        .unwrap();
    assert!(matches!(
        view.outcome,
        Some(SearchOutcome::Cancelled { .. })
    ));
    assert_eq!(view.rounds.len(), 1);
    assert_eq!(view.rounds[0].verdict, Verdict::UserNo);
    assert!(state.servers.current().is_none());
    assert!(warden_server::properties::port_is_free(port));
}

/// Uma pasta que não pode ser apagada enquanto este valor existe, como a que tem um arquivo aberto
/// em outro programa.
struct StuckDir {
    #[cfg(unix)]
    dir: PathBuf,
    #[cfg(windows)]
    _file: std::fs::File,
}

impl StuckDir {
    fn new(dir: &Path) -> Self {
        std::fs::create_dir_all(dir).unwrap();
        let file = dir.join("aberto.txt");
        std::fs::write(&file, "aberto").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
            Self {
                dir: dir.to_path_buf(),
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            let file = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(file)
                .unwrap();
            Self { _file: file }
        }
    }
}

#[cfg(unix)]
impl Drop for StuckDir {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o755));
    }
}

/// Uma pasta da busca que o sistema não deixa apagar não vira erro: o cancelamento e a pausa já
/// estão gravados. A outra pasta sai assim mesmo.
#[tokio::test(flavor = "multi_thread")]
async fn pasta_presa_no_fim_nao_vira_erro() {
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = fake_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, "charlie");
    let pack = register(&state, &root);
    let dirs = Dirs::of(&state.paths, pack);
    let _stuck = StuckDir::new(&dirs.round_root.join("presa"));

    // A busca que termina.
    fake_server_mode(&root, Some("lento 60000"));
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    wait_until("o mundo de teste sendo criado", || {
        control_of(pack).is_some_and(|control| control.creating_world.load(Ordering::SeqCst))
    })
    .await;
    cancel(&state.paths, pack).await.unwrap();
    let view = task.await.unwrap().unwrap();
    assert!(matches!(
        view.outcome,
        Some(SearchOutcome::Cancelled { .. })
    ));
    assert!(dirs.round_root.exists());
    assert!(!dirs.base.game_dir.exists(), "a base da busca ficou");

    // A que pausa: o erro é o da pausa, e não o da pasta.
    fake_server_mode(&root, Some("sair 3"));
    let (task, _) = spawn(&state, pack, start(Symptom::CrashOnWorld));
    let error = task.await.unwrap().unwrap_err();
    assert_eq!(error.code.to_string(), "bisect.TEST_WORLD_FAILED");
    assert!(dirs.base.game_dir.exists());

    // E a pausada, cancelada.
    cancel(&state.paths, pack).await.unwrap();
    assert!(!dirs.base.game_dir.exists(), "a base da busca ficou");
    let saved = get(&state.paths, pack).unwrap().unwrap();
    assert_eq!(saved.status, BisectStatus::Finished);
}

/// Uma busca que para onde o Warden baixa o Java: a base já está copiada e o `bisect.json` já é o
/// dela. Não precisa de Java.
struct Preparing {
    gate: NetGate,
    state: Arc<AppState>,
    pack: PackId,
    dirs: Dirs,
}

impl Preparing {
    async fn new(root: &Path) -> Self {
        let gate = NetGate::start().await;
        let mut state = case_state(root, &gate);
        java_on_gate(&mut state, &gate);
        write_pack(&root.join("pack"), "");
        let pack = register(&state, &root.join("pack"));
        Self {
            gate,
            dirs: Dirs::of(&state.paths, pack),
            state: Arc::new(state),
            pack,
        }
    }

    /// Roda a busca e espera ela pedir o Java.
    async fn until_java(
        &self,
        mode: RunMode,
    ) -> tokio::task::JoinHandle<Result<BisectView, AppError>> {
        let before = self.gate.requests().len();
        let (task, _) = spawn(&self.state, self.pack, mode);
        wait_until("o pedido do Java", || {
            assert!(!task.is_finished(), "a busca acabou antes do Java");
            self.gate.requests().len() > before
        })
        .await;
        task
    }

    /// Roda a busca com a trava do pack ocupada, `stop` com ela esperando, e devolve o fim.
    async fn stopped_in_line(
        &self,
        mode: RunMode,
        stop: impl AsyncFnOnce(),
    ) -> Result<BisectView, AppError> {
        let _busy = self.state.locks.write(self.pack).await;
        let (task, _) = spawn(&self.state, self.pack, mode);
        wait_until("a busca na fila da trava", || {
            assert!(!task.is_finished(), "a busca não esperou a trava");
            let list = self.state.operations.list();
            list.iter()
                .any(|operation| operation.state == OperationState::WaitingForLock)
        })
        .await;
        stop().await;
        task.await.unwrap()
    }

    /// "Cancelar busca".
    async fn cancel(&self) {
        cancel(&self.state.paths, self.pack).await.unwrap();
    }

    /// Cancelar pela lista de Tarefas (e "Parar jogo", ou fechar o Warden).
    fn stop_operation(&self) {
        let list = self.state.operations.list();
        let running = list.iter().find(|operation| !operation.state.is_finished());
        self.state.operations.cancel(running.unwrap().id).unwrap();
    }

    /// Deixa uma busca pausada no preparo.
    async fn pause(&self) {
        let task = self.until_java(start(Symptom::CrashOnOpen)).await;
        self.stop_operation();
        assert!(task.await.unwrap().unwrap_err().is_cancelled());
        assert_eq!(self.status(), Some(BisectStatus::Paused));
        assert!(self.dirs.base.game_dir.exists());
    }

    fn status(&self) -> Option<BisectStatus> {
        get(&self.state.paths, self.pack)
            .unwrap()
            .map(|view| view.status)
    }

    fn state_text(&self) -> String {
        std::fs::read_to_string(BisectState::path_in(&self.dirs.state_dir)).unwrap()
    }

    /// A busca ficou cancelada na resposta e no disco, sem nenhuma pasta dela.
    fn assert_cancelled(&self, result: Result<BisectView, AppError>) {
        let view = result.unwrap();
        assert_eq!(view.status, BisectStatus::Finished);
        assert!(matches!(
            view.outcome,
            Some(SearchOutcome::Cancelled { .. })
        ));
        assert_eq!(self.status(), Some(BisectStatus::Finished));
        assert!(!self.dirs.round_root.exists(), "a instância da busca ficou");
        assert!(!self.dirs.base.game_dir.exists(), "a base da busca ficou");
        assert!(self.state.tests.current().is_none());
    }
}

/// "Cancelar busca" durante o preparo cancela a busca, nova ou continuada, em qualquer ponto dele.
#[tokio::test(flavor = "multi_thread")]
async fn cancelar_no_preparo_cancela_a_busca() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;

    let task = search.until_java(start(Symptom::CrashOnOpen)).await;
    search.cancel().await;
    search.assert_cancelled(task.await.unwrap());

    search.pause().await;
    let task = search.until_java(RunMode::Resume).await;
    search.cancel().await;
    search.assert_cancelled(task.await.unwrap());

    search.pause().await;
    let result = search.stopped_in_line(RunMode::Resume, async || search.cancel().await);
    let result = result.await;
    search.assert_cancelled(result);
}

/// Uma busca nova interrompida antes de existir no disco não deixa a cópia do pack para trás.
#[tokio::test(flavor = "multi_thread")]
async fn busca_nova_interrompida_no_comeco_nao_deixa_copia() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;
    let copied = search.dirs.base.game_dir.join("mods/alfa.jar");
    for by_list in [true, false] {
        std::fs::create_dir_all(copied.parent().unwrap()).unwrap();
        std::fs::write(&copied, "jar").unwrap();
        let stop = async || {
            if by_list {
                search.stop_operation();
            } else {
                search.cancel().await;
            }
        };
        let result = search.stopped_in_line(start(Symptom::CrashOnOpen), stop);
        assert!(result.await.unwrap_err().is_cancelled());
        assert!(!copied.exists(), "a cópia do pack ficou");
        assert_eq!(search.status(), None);
    }
}

/// O que não é da busca interrompida fica como estava: a pausada de antes, com a base dela, e a
/// terminada que "continuar sem" ainda não reabriu.
#[tokio::test(flavor = "multi_thread")]
async fn interromper_no_comeco_nao_mexe_na_busca_guardada() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;
    search.pause().await;
    let base = tree_hash(&search.dirs.base.game_dir);
    let paused = search.state_text();
    let cancel_it = async || search.cancel().await;
    let result = search.stopped_in_line(start(Symptom::CrashOnOpen), cancel_it);
    assert!(result.await.unwrap_err().is_cancelled());
    assert_eq!(search.state_text(), paused);
    assert_eq!(tree_hash(&search.dirs.base.game_dir), base);

    // Continuar e parar sem cancelar: segue pausada, com a base.
    let task = search.until_java(RunMode::Resume).await;
    search.stop_operation();
    assert!(task.await.unwrap().unwrap_err().is_cancelled());
    assert_eq!(search.status(), Some(BisectStatus::Paused));
    assert_eq!(tree_hash(&search.dirs.base.game_dir), base);

    let mut found: serde_json::Value = serde_json::from_str(&paused).unwrap();
    found["search"]["phase"] = serde_json::json!({
        "phase": "done",
        "outcome": {
            "kind": "found",
            "culprits": ["mods/bravo.jar"],
            "confidence": "high",
            "anotherProblem": true,
        },
    });
    let found = found.to_string();
    std::fs::write(BisectState::path_in(&search.dirs.state_dir), &found).unwrap();
    let cancel_it = async || search.cancel().await;
    let result = search.stopped_in_line(RunMode::ContinueWithout, cancel_it);
    assert!(result.await.unwrap_err().is_cancelled());
    assert_eq!(search.state_text(), found);
}

fn edge(from: &str) -> InferredEdge {
    InferredEdge {
        from: from.into(),
        to: "mods/api.pw.toml".into(),
        source: InferredSource::Bisect,
        note: String::new(),
    }
}

/// O arquivo de dependências estragado sai da frente, sem se perder, e a nova é guardada.
#[test]
fn dependencias_estragadas_sao_guardadas_a_parte() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pack.json");
    for broken in [&b"{ nao"[..], &b"\xff\xfe"[..]] {
        std::fs::write(&path, broken).unwrap();
        remember_edge(&path, edge("mods/a.pw.toml"));
        let edges = InferredStore::load(&path).unwrap().edges;
        assert_eq!(edges, [edge("mods/a.pw.toml")]);
        let aside: Vec<PathBuf> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|other| *other != path)
            .collect();
        assert_eq!(aside.len(), 1, "{aside:?}");
        assert_eq!(std::fs::read(&aside[0]).unwrap(), broken);
        std::fs::remove_file(&aside[0]).unwrap();
    }
}

/// Sem conseguir ler as dependências já guardadas, a nova não é gravada por cima delas.
#[cfg(unix)]
#[test]
fn dependencias_que_nao_deram_para_ler_ficam_como_estavam() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pack.json");
    remember_edge(&path, edge("mods/a.pw.toml"));
    let mode = |mode| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode));
    mode(0o000).unwrap();
    remember_edge(&path, edge("mods/b.pw.toml"));
    mode(0o600).unwrap();
    let edges = InferredStore::load(&path).unwrap().edges;
    assert_eq!(edges, [edge("mods/a.pw.toml")]);
}

/// Uma busca nova apaga os registros das buscas de antes, que a tela já não alcança. Os
/// resultados ficam (Travamentos os usa), e continuar uma busca não apaga nada.
#[tokio::test(flavor = "multi_thread")]
async fn busca_nova_apaga_os_registros_das_anteriores() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;
    let logs = search.dirs.state_dir.join(LOGS_DIR);
    let result = warden_bisect::state::result_path(&search.dirs.state_dir, "antiga");
    let log = |id: &str| {
        let round = search.dirs.log_dir(id, 0);
        std::fs::create_dir_all(&round).unwrap();
        std::fs::write(round.join("output.log"), "linha").unwrap();
    };
    log("antiga");
    std::fs::create_dir_all(result.parent().unwrap()).unwrap();
    std::fs::write(&result, "{}").unwrap();

    search.pause().await;
    assert!(!logs.join("antiga").exists(), "o registro antigo ficou");
    assert!(result.is_file());

    let id = get(&search.state.paths, search.pack).unwrap().unwrap().id;
    log(&id);
    log("outra");
    let task = search.until_java(RunMode::Resume).await;
    search.stop_operation();
    task.await.unwrap().unwrap_err();
    assert!(logs.join(&id).is_dir());
    assert!(logs.join("outra").is_dir());
}

/// A gravação do estado que falha no fim (o antivírus segurando o arquivo, por exemplo) deixa o
/// anterior inteiro no lugar, sem sobra na pasta.
#[test]
fn gravacao_do_estado_que_falha_deixa_o_anterior() {
    let dir = tempfile::tempdir().unwrap();
    let mut saved = saved_state();
    saved.save(dir.path()).unwrap();
    let before = saved.clone();
    saved.elapsed_ms = 10;
    {
        let _fault = warden_core::fault::arm("atomic_write.before_rename");
        let error = saved.save(dir.path()).unwrap_err();
        assert!(matches!(&error, BisectError::Io { path, .. }
            if path.ends_with(warden_bisect::state::STATE_FILE)));
    }
    assert_eq!(BisectState::load(dir.path()).unwrap(), Some(before));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    saved.save(dir.path()).unwrap();
    assert_eq!(BisectState::load(dir.path()).unwrap(), Some(saved));
}

/// Uma busca guardada qualquer, antes da primeira rodada.
fn saved_state() -> BisectState {
    let item = warden_bisect::ItemSpec {
        path: "mods/a.jar".into(),
        name: "A".into(),
        library: false,
        player_tool: false,
    };
    BisectState {
        schema: warden_bisect::state::SCHEMA,
        id: "20261018-153012".into(),
        symptom: Symptom::CrashOnOpen,
        goal: Goal::Menu,
        target: Target::default(),
        origin_crash: None,
        minecraft: "1.20.1".into(),
        loader: Some("fabric".into()),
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
    }
}

/// O arquivo da busca estragado (queda de energia no meio da gravação) não impede uma busca nova,
/// que o substitui. Continuar a estragada é recusado, sem copiar o pack.
#[tokio::test(flavor = "multi_thread")]
async fn estado_estragado_nao_impede_uma_busca_nova() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;
    let file = BisectState::path_in(&search.dirs.state_dir);
    std::fs::create_dir_all(&search.dirs.state_dir).unwrap();
    for broken in ["", "{", "\0\0\0\0"] {
        std::fs::write(&file, broken).unwrap();
        for mode in [RunMode::Resume, RunMode::ContinueWithout] {
            let (task, _) = spawn(&search.state, search.pack, mode);
            let error = task.await.unwrap().unwrap_err();
            assert_eq!(error.code.to_string(), "bisect.STATE_UNREADABLE");
            assert!(!search.dirs.base.game_dir.exists(), "copiou o pack à toa");
        }
        search.pause().await;
        search.cancel().await;
    }
}

/// O que não dá para continuar é recusado antes da cópia do pack.
#[tokio::test(flavor = "multi_thread")]
async fn continuar_o_que_nao_da_e_recusado_sem_copiar_o_pack() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;
    let refused = async |mode: RunMode, code: &str| {
        let (task, _) = spawn(&search.state, search.pack, mode);
        let error = task.await.unwrap().unwrap_err();
        assert_eq!(error.code.to_string(), code);
        assert!(!search.dirs.base.game_dir.exists(), "copiou o pack à toa");
    };
    refused(RunMode::Resume, "bisect.NOT_FOUND").await;
    refused(RunMode::ContinueWithout, "bisect.NOT_FOUND").await;
    let mut saved = saved_state();
    saved.search.cancel();
    saved.save(&search.dirs.state_dir).unwrap();
    refused(RunMode::Resume, "bisect.NOT_RESUMABLE").await;
    refused(RunMode::ContinueWithout, "bisect.NOT_RESUMABLE").await;
}

/// Muda os arquivos do pack e do índice, como o app faz ao adicionar, atualizar e remover mods.
struct PackEdit {
    root: PathBuf,
}

impl PackEdit {
    fn edit_index(&self, change: impl FnOnce(&mut PackIndex)) {
        let file = self.root.join("index.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        let mut index = PackIndex::parse(&text).unwrap().value;
        change(&mut index);
        std::fs::write(file, index.to_toml_string()).unwrap();
    }

    /// Grava um arquivo do pack, novo ou por cima do que existe.
    fn put(&self, path: &str, bytes: &[u8]) {
        std::fs::write(self.root.join(path), bytes).unwrap();
        self.edit_index(|index| {
            index.files.retain(|entry| entry.file != path);
            let mut entry = IndexEntry::new(path, &sha256(bytes));
            entry.metafile = path.ends_with(".pw.toml");
            index.files.push(entry);
        });
    }

    fn remove(&self, path: &str) {
        std::fs::remove_file(self.root.join(path)).unwrap();
        self.edit_index(|index| index.files.retain(|entry| entry.file != path));
    }

    /// Troca um texto do `pack.toml` (a versão do Minecraft ou a do loader).
    fn versions(&self, from: &str, to: &str) {
        let file = self.root.join("pack.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(from), "{text}");
        std::fs::write(file, text.replace(from, to)).unwrap();
    }
}

impl Preparing {
    fn edit(&self) -> PackEdit {
        PackEdit {
            root: self.state.packs.get(self.pack).unwrap().path,
        }
    }

    /// Continua a busca e espera a recusa, sem que ela chegue a pedir o Java nem mexa na guardada.
    async fn refused_as_changed(&self, mode: RunMode, what: &str) {
        let (saved, asked) = (self.state_text(), self.gate.requests().len());
        let (task, _) = spawn(&self.state, self.pack, mode);
        wait_until("a recusa", || {
            task.is_finished() || self.gate.requests().len() > asked
        })
        .await;
        if !task.is_finished() {
            self.stop_operation();
            let _ = task.await;
            panic!("continuou com o pack mudado: {what}");
        }
        let error = task.await.unwrap().unwrap_err();
        assert_eq!(error.code.to_string(), "bisect.PACK_CHANGED", "{what}");
        assert_eq!(self.state_text(), saved, "{what}: mexeu na busca guardada");
    }

    /// Continua a busca, que segue até pedir o Java, e a deixa pausada de novo.
    async fn continues(&self, mode: RunMode) {
        let task = self.until_java(mode).await;
        self.stop_operation();
        assert!(task.await.unwrap().unwrap_err().is_cancelled());
        assert_eq!(self.status(), Some(BisectStatus::Paused));
    }

    /// Troca a busca guardada pela mesma, terminada com `culprit` e outro problema além dele.
    fn found_another_problem(&self, culprit: &str) {
        let mut found: serde_json::Value = serde_json::from_str(&self.state_text()).unwrap();
        found["search"]["phase"] = serde_json::json!({
            "phase": "done",
            "outcome": {
                "kind": "found",
                "culprits": [culprit],
                "confidence": "high",
                "anotherProblem": true,
            },
        });
        std::fs::write(
            BisectState::path_in(&self.dirs.state_dir),
            found.to_string(),
        )
        .unwrap();
    }
}

/// Com os mods, o Minecraft ou o loader do pack mudados durante a pausa, as rodadas já feitas não
/// valem: continuar é recusado, e a busca guardada fica como estava. De volta ao que era, segue.
#[tokio::test(flavor = "multi_thread")]
async fn continuar_com_o_pack_mudado_e_recusado() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;
    let pack = search.edit();
    search.pause().await;

    pack.put("mods/golfe.jar", &fabric_jar("golfe", &[]));
    search.refused_as_changed(RunMode::Resume, "mod novo").await;
    pack.remove("mods/golfe.jar");

    let echo = std::fs::read(pack.root.join("mods/echo.jar")).unwrap();
    pack.remove("mods/echo.jar");
    search
        .refused_as_changed(RunMode::Resume, "mod removido")
        .await;
    pack.put("mods/echo.jar", &fabric_jar("echo", &["bravo"]));
    search
        .refused_as_changed(RunMode::Resume, "mod atualizado")
        .await;
    pack.put("mods/echo.jar", &echo);

    pack.versions("1.20.1", "1.20.2");
    search
        .refused_as_changed(RunMode::Resume, "outro Minecraft")
        .await;
    pack.versions("1.20.2", "1.20.1");
    pack.versions("0.16.10", "0.16.14");
    search
        .refused_as_changed(RunMode::Resume, "outra versão do loader")
        .await;
    pack.versions("0.16.14", "0.16.10");

    // O índice foi reescrito noutra ordem; config e outro arquivo que não é mod podem mudar.
    pack.put("config/jogo.toml", b"x = 2\n");
    pack.put("mods/ajustes.txt", b"y = 1\n");
    search.continues(RunMode::Resume).await;
}

/// Uma busca guardada por uma versão do Warden que ainda não anotava o pack continua como antes.
#[tokio::test(flavor = "multi_thread")]
async fn busca_guardada_sem_a_anotacao_do_pack_continua() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;
    search.pause().await;
    let mut old: serde_json::Value = serde_json::from_str(&search.state_text()).unwrap();
    old.as_object_mut().unwrap().remove("pack");
    std::fs::write(
        BisectState::path_in(&search.dirs.state_dir),
        old.to_string(),
    )
    .unwrap();
    search
        .edit()
        .put("mods/golfe.jar", &fabric_jar("golfe", &[]));
    search.continues(RunMode::Resume).await;
}

/// "Continuar a busca sem" aceita que o culpado achado tenha saído do pack, com quem depende
/// dele: são ações da mesma tela. Outra mudança é recusada, sem deixar a cópia do pack.
#[tokio::test(flavor = "multi_thread")]
async fn continuar_sem_aceita_so_a_saida_do_culpado() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;
    let pack = search.edit();
    search.pause().await;
    // `delta` exige `alfa`.
    search.found_another_problem("mods/alfa.jar");
    pack.remove("mods/alfa.jar");
    pack.remove("mods/delta.jar");
    let echo = std::fs::read(pack.root.join("mods/echo.jar")).unwrap();
    pack.remove("mods/echo.jar");
    search
        .refused_as_changed(RunMode::ContinueWithout, "outro mod removido")
        .await;
    assert!(
        !search.dirs.base.game_dir.exists(),
        "a cópia do pack de uma busca terminada ficou"
    );
    pack.put("mods/echo.jar", &echo);
    search.continues(RunMode::ContinueWithout).await;
    // Pausada depois disso, continua valendo.
    search.continues(RunMode::Resume).await;
}

/// Com o servidor local, os mods só de servidor também são do pack que a busca abre.
#[tokio::test(flavor = "multi_thread")]
async fn mod_so_de_servidor_mudado_tambem_e_recusado() {
    let dir = tempfile::tempdir().unwrap();
    let search = Preparing::new(dir.path()).await;
    let eula = Some("2026-10-18T12:00:00Z".into());
    search.state.settings.set_eula_accepted_at(eula).unwrap();
    let mode = RunMode::Start(BisectRequest {
        symptom: Symptom::CrashOnWorld,
        origin_crash: None,
        suspects: Vec::new(),
        server: true,
    });
    search.continues(mode).await;

    let jar = fabric_jar("golfe", &[]);
    let url = search.gate.url("/files/golfe.jar");
    let meta = format!(
        "name = \"Golfe\"\nfilename = \"golfe.jar\"\nside = \"server\"\n\n[download]\n\
         url = \"{url}\"\nhash-format = \"sha256\"\nhash = \"{}\"\n",
        sha256(&jar)
    );
    search
        .gate
        .answer("GET", "/files/golfe.jar", Answer::bytes(jar));
    search.edit().put("mods/golfe.pw.toml", meta.as_bytes());
    let (task, _) = spawn(&search.state, search.pack, RunMode::Resume);
    let asked = |path: &str| search.gate.requests().iter().any(|sent| sent.path == path);
    wait_until("o jar", || task.is_finished() || asked("/files/golfe.jar")).await;
    let error = tokio::time::timeout(Duration::from_secs(60), task)
        .await
        .expect("continuou com o pack mudado")
        .unwrap()
        .unwrap_err();
    assert_eq!(error.code.to_string(), "bisect.PACK_CHANGED");
}
