//! "Testar como servidor" pelo app inteiro (L-09), com o jogo simulado da `warden-launcher`
//! (modo `conectar`) e o servidor simulado da `warden-server`: EULA, pasta do servidor só com
//! os itens de servidor, `server.properties`, o jogo entrando pelo Quick Play, comandos, parar
//! os dois e o "Por que travou" do servidor.
//!
//! Usam o Java de `WARDEN_TEST_JAVA` ou `JAVA_HOME`; sem Java, avisam e passam.

use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};

use super::super::tests::{
    LIMIT, Seen, answer_mod, assert_session_of, blocked_curseforge, blocked_pack, change_pack,
    fake_state, gate_mod, register, set_pack_version, sink, spawn_test, wait_download,
    wait_manual_downloads, write_pack,
};
use super::*;
use warden_core::PackId;
use warden_scripts::reload::ReloadRoute;
use warden_scripts::sync::InstanceCopy;

use crate::commands::scripts;
use crate::error::ErrorCode;
use crate::lock_rule_tests::gate::NetGate;
use crate::state::AppState;
use crate::test_session::{LaunchTweak, TestMode, TestRequest, run_test};

/// Um servidor por vez nestes testes (no app há um só, `ServerSessions`), quando rodam no mesmo
/// processo.
static ONE_SERVER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Pasta do `WardenFakeServer.class`.
fn server_class_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../crates/warden-server/tests/fixtures/java")
}

/// O estado com o jogo e o servidor simulados (`None` sem Java).
fn server_state(root: &Path) -> Option<Arc<AppState>> {
    server_state_with(root, None)
}

/// O mesmo, com a abertura do jogo ajustada.
fn server_state_with(root: &Path, tweak: Option<LaunchTweak>) -> Option<Arc<AppState>> {
    with_server(fake_state(root)?, tweak)
}

/// Põe o servidor simulado num estado que só o teste ainda usa.
fn with_server(state: Arc<AppState>, tweak: Option<LaunchTweak>) -> Option<Arc<AppState>> {
    let mut state = Arc::try_unwrap(state).ok()?;
    let mut tests = Arc::try_unwrap(state.tests)
        .ok()?
        .with_fake_server(server_class_dir());
    if let Some(tweak) = tweak {
        tests = tests.with_launch_tweak(tweak);
    }
    state.tests = Arc::new(tests);
    // Cada teste (o nextest roda um processo por teste) parte de uma porta dada pelo sistema:
    // dois servidores simulados não disputam a 25565.
    let start = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
        .ok()?
        .local_addr()
        .ok()?
        .port();
    state.servers.set_first_port(start);
    Some(Arc::new(state))
}

fn accept_eula(state: &AppState) {
    state
        .settings
        .set_eula_accepted_at(Some("2026-10-13T12:00:00Z".into()))
        .unwrap();
}

fn server_request(only: bool) -> TestRequest {
    TestRequest {
        mode: TestMode::Server,
        server_only: only,
        ..TestRequest::default()
    }
}

/// Um metafile "Só cliente" com download que não existe (se o Warden tentasse baixar para o
/// servidor, o teste falharia).
const CLIENT_ONLY: &[u8] = b"name = \"Zoom de Cliente\"\nfilename = \"so-cliente.jar\"\nside = \"client\"\n\n[download]\nurl = \"https://127.0.0.1:9/so-cliente.jar\"\nhash-format = \"sha256\"\nhash = \"0000000000000000000000000000000000000000000000000000000000000000\"\n";

fn port_is_free(port: u16) -> bool {
    TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).is_ok()
}

/// Espera uma linha no console.
async fn wait_console(seen: &Seen, text: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !seen.console_texts().iter().any(|line| line.contains(text)) {
        assert!(
            Instant::now() < deadline,
            "sem {text:?} no console: {:?}",
            seen.console_texts()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t27_02_sem_a_eula_nada_abre_e_nenhum_eula_true_e_gravado() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    let root = dir.path().join("pack");
    write_pack(&root, &[("config/a.toml", b"x = 1")], "conectar");
    let pack = register(&state, &root);
    // Uma pasta de servidor de um aceite antigo, já revogado.
    let server = server_dirs(&state.paths, pack);
    std::fs::create_dir_all(&server.game_dir).unwrap();
    std::fs::write(server.game_dir.join("eula.txt"), "eula=true\n").unwrap();

    let (sink, seen) = sink();
    let error = run_test(&state, pack, server_request(false), sink)
        .await
        .unwrap_err();
    assert_eq!(
        error.code,
        ErrorCode::Server(warden_server::ServerErrorCode::EulaNotAccepted)
    );
    assert!(!warden_server::eula::eula_file_accepts(&server.game_dir));
    assert!(seen.console_texts().is_empty(), "nada abriu");
    assert!(state.servers.current().is_none());
    assert!(state.tests.current().is_none());
    // Depois do aceite, a pergunta não volta (o teste segue sem ela).
    accept_eula(&state);
    assert!(eula_accepted_at(&state).is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t27_01_servidor_e_jogo_abrem_o_jogo_entra_e_param_juntos() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    accept_eula(&state);
    let root = dir.path().join("pack");
    write_pack(
        &root,
        &[
            ("config/a.toml", b"x = 1"),
            ("server.properties", b"difficulty=hard\nserver-ip=0.0.0.0\n"),
        ],
        "conectar",
    );
    let pack = register(&state, &root);
    let (task, seen) = spawn_test(&state, pack, server_request(false));
    wait_console(&seen, "joined the game").await;
    wait_console(&seen, "jogo conectado").await;

    let server = state.servers.current().expect("servidor aberto");
    assert_eq!(server.phase, ServerPhase::Ready);
    let port = server.port.unwrap();
    assert!(!port_is_free(port));
    let dirs = server_dirs(&state.paths, pack);
    let properties = std::fs::read_to_string(dirs.game_dir.join("server.properties")).unwrap();
    for line in [
        "difficulty=hard",
        "server-ip=127.0.0.1",
        "online-mode=false",
        "enable-rcon=false",
    ] {
        assert!(
            properties.lines().any(|l| l == line),
            "{line}: {properties}"
        );
    }
    assert!(std::fs::read_to_string(dirs.game_dir.join("config/a.toml")).is_ok());

    // As linhas do servidor vão com a origem própria; as do jogo, com a do jogo.
    let origins: Vec<(ConsoleOrigin, String)> = seen
        .events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|event| match event {
            OperationEvent::Console { lines } => Some(lines.clone()),
            _ => None,
        })
        .flatten()
        .map(|line| (line.origin, line.text))
        .collect();
    assert!(
        origins
            .iter()
            .any(|(origin, text)| *origin == ConsoleOrigin::Server && text.contains("Done ("))
    );
    assert!(origins.iter().any(|(origin, text)| *origin == ConsoleOrigin::Game && text.contains("jogo conectado")));

    state.servers.send_command(pack, "say oi").await.unwrap();
    wait_console(&seen, "Comando recebido: say oi").await;

    // "Parar jogo e servidor".
    state.tests.stop(pack).await.unwrap();
    let summary = tokio::time::timeout(Duration::from_secs(70), task)
        .await
        .expect("o teste não terminou")
        .unwrap()
        .unwrap();
    assert_eq!(summary.mode, TestMode::Server);
    assert_eq!(summary.outcome, Outcome::StoppedByUser);
    let side = summary.server.expect("lado do servidor");
    assert_eq!(side.outcome, Outcome::ClosedNormally);
    assert_eq!(side.game, ServerGame::Joined);
    assert!(side.ready_ms.is_some() && !side.stop_forced && !side.only);
    assert_eq!(side.port, port);
    // CA-T27-05: a porta foi liberada e nada ficou registrado.
    assert!(port_is_free(port));
    assert!(state.servers.current().is_none());
    assert!(state.tests.current().is_none());
    let session = crate::test_session::session_dir(&state.paths, pack, &summary.id).unwrap();
    let server_log = std::fs::read_to_string(server_log_path(session.path())).unwrap();
    assert!(server_log.contains("Stopping the server"));
    let texts = seen.console_texts();
    assert!(texts.iter().any(|text| text == "servidor:console.parando"));
    assert!(texts.iter().any(|text| text == "servidor:console.fechou"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t27_04_mod_de_cliente_derruba_o_servidor_e_so_cliente_fica_de_fora() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    accept_eula(&state);
    let root = dir.path().join("pack");
    write_pack(
        &root,
        &[
            (
                "mods/zoomcliente-1.0.jar",
                b"jar de cliente marcado como dos dois lados",
            ),
            ("mods/so-cliente.pw.toml", CLIENT_ONLY),
        ],
        "filhos 1",
    );
    std::fs::write(
        root.join(crate::server_session::FAKE_ARGS_FILE),
        "travar-cliente",
    )
    .unwrap();
    let pack = register(&state, &root);
    let (sink, _seen) = sink();
    let summary = run_test(&state, pack, server_request(true), sink)
        .await
        .unwrap();
    assert_eq!(summary.outcome, Outcome::Crashed);
    let side = summary.server.expect("lado do servidor");
    assert!(side.only);
    assert_eq!(side.outcome, Outcome::Crashed);
    assert_eq!(side.game, ServerGame::NotOpened);
    assert_eq!(side.ready_ms, None);
    let crash = side.crash.expect("Por que travou");
    assert_eq!(
        crash.client_class.as_deref(),
        Some("net.minecraft.client.gui.screens.Screen")
    );
    // O trecho começa na linha de erro, com o nível que o supervisor separou do texto.
    assert!(
        crash
            .excerpt
            .first()
            .is_some_and(|line| line.starts_with("[Server thread/ERROR]: ")),
        "{:?}",
        crash.excerpt
    );
    assert!(
        crash
            .mods
            .iter()
            .any(|item| item.name.contains("zoomcliente")),
        "{:?}",
        crash.mods
    );
    // O "Só cliente" não foi para o servidor; o resto foi.
    let dirs = server_dirs(&state.paths, pack);
    assert!(dirs.game_dir.join("mods/zoomcliente-1.0.jar").is_file());
    assert!(!dirs.game_dir.join("mods/so-cliente.jar").exists());
    assert!(!dirs.game_dir.join("mods/so-cliente.pw.toml").exists());
}

/// Um servidor que fecha antes do "Done" travou, mesmo com código 0 e sem crash report (o
/// `Main` do servidor registra a exceção do mod e retorna; comum no Fabric): o jogo não abre,
/// o "Por que travou" aparece e o pack não fica como testado com sucesso.
async fn assert_exit_zero_before_done_is_a_crash(only: bool) {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    let pack = ready_pack(&state, dir.path());
    std::fs::write(
        dir.path()
            .join("pack")
            .join(crate::server_session::FAKE_ARGS_FILE),
        "sair 0",
    )
    .unwrap();
    let (sink, seen) = sink();
    let summary = run_test(&state, pack, server_request(only), sink)
        .await
        .unwrap();
    assert_eq!(summary.outcome, Outcome::Crashed);
    assert_eq!(summary.exit_code, Some(0));
    let side = summary.server.expect("lado do servidor");
    assert_eq!(side.outcome, Outcome::Crashed);
    assert_eq!(side.exit_code, Some(0));
    assert_eq!(side.ready_ms, None);
    assert_eq!(side.game, ServerGame::NotOpened);
    assert_eq!(side.only, only);
    let crash = side.crash.expect("Por que travou");
    assert!(
        crash
            .excerpt
            .iter()
            .any(|line| line.contains("Starting minecraft server")),
        "{:?}",
        crash.excerpt
    );
    let texts = seen.console_texts();
    assert!(texts.iter().any(|text| text == "servidor:console.travou"));
    assert!(!texts.iter().any(|text| text == "servidor:console.fechou"));
    assert_eq!(
        state.packs.get(pack).unwrap().last_test.as_deref(),
        Some("crashed")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t27_04_so_o_servidor_que_sai_com_0_antes_do_done_travou() {
    assert_exit_zero_before_done_is_a_crash(true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t27_04_servidor_que_sai_com_0_antes_do_done_travou_e_o_jogo_nao_abre() {
    assert_exit_zero_before_done_is_a_crash(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn servidor_encerrado_pelo_warden_antes_do_done_nao_travou() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    let pack = ready_pack(&state, dir.path());
    std::fs::write(
        dir.path()
            .join("pack")
            .join(crate::server_session::FAKE_ARGS_FILE),
        "lento 600000",
    )
    .unwrap();
    let (task, seen) = spawn_test(&state, pack, server_request(true));
    wait_console(&seen, "Starting Minecraft server on").await;
    state.servers.kill_all().await;
    let summary = tokio::time::timeout(Duration::from_secs(60), task)
        .await
        .expect("o teste não terminou")
        .unwrap()
        .unwrap();
    assert_ne!(summary.outcome, Outcome::Crashed);
    let side = summary.server.expect("lado do servidor");
    assert_eq!(side.outcome, Outcome::StoppedByUser);
    assert_eq!(side.ready_ms, None);
    assert!(side.crash.is_none());
}

/// O `watch` só guarda o último valor: com o "Done" e a saída lidos em seguida, quem espera vê
/// só a saída. O relatório da leitura guarda o "Done"; o que ele muda no resultado está em
/// `resultado_do_servidor_considera_o_done_da_espera_e_o_da_leitura`.
#[tokio::test]
async fn done_seguido_da_saida_nao_perde_o_pronto() {
    let dir = tempfile::tempdir().unwrap();
    let tests =
        TestSessions::with_fake_game(dir.path(), server_class_dir(), PathBuf::from("java"), 21);
    let (sender, events) = tokio::sync::mpsc::unbounded_channel();
    sender
        .send(ServerEvent::Ready {
            elapsed_ms: 42,
            reported_ms: None,
        })
        .unwrap();
    drop(sender);
    let (ready_tx, ready_rx) = watch::channel(Readiness::Waiting);
    let report = pump(events, Arc::new(tests), Arc::new(|_| {}), 0, ready_tx).await;
    assert_eq!(*ready_rx.borrow(), Readiness::Exited);
    assert_eq!(report.ready_ms, Some(42));
}

/// A decisão do fim do servidor, em tabela. Não usa o servidor simulado: nele, a espera quase
/// sempre vê o "Done" antes da saída, e o caso em que só a leitura o viu não seria exercitado.
#[test]
fn resultado_do_servidor_considera_o_done_da_espera_e_o_da_leitura() {
    use Outcome::{ClosedNormally, Crashed, StoppedByUser};
    // (saída, parada à força, "Done" da espera, "Done" da leitura) => (resultado, pronto em)
    let cases = [
        // Saiu sozinho com 0: sem o "Done" travou; com ele, visto por qualquer um dos dois, não.
        ((ClosedNormally, false, None, None), (Crashed, None)),
        (
            (ClosedNormally, false, None, Some(42)),
            (ClosedNormally, Some(42)),
        ),
        (
            (ClosedNormally, false, Some(42), Some(42)),
            (ClosedNormally, Some(42)),
        ),
        // Parado pelo Warden: à força "fechou normalmente"; antes do "Done", não travou.
        (
            (StoppedByUser, true, Some(42), Some(42)),
            (ClosedNormally, Some(42)),
        ),
        ((StoppedByUser, false, None, None), (StoppedByUser, None)),
        // Travou depois do "Done": continua travado.
        ((Crashed, false, Some(42), Some(42)), (Crashed, Some(42))),
    ];
    for ((exit, forced, awaited, pumped), expected) in cases {
        assert_eq!(
            server_outcome(exit, forced, awaited, pumped),
            expected,
            "saída {exit:?}, à força {forced}, espera {awaited:?}, leitura {pumped:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn so_o_servidor_parar_manda_stop_e_fechar_o_warden_nao_deixa_orfao() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    accept_eula(&state);
    let root = dir.path().join("pack");
    write_pack(&root, &[("config/a.toml", b"x = 1")], "filhos 1");
    let pack = register(&state, &root);

    // "Só o servidor" e "Parar".
    let (task, seen) = spawn_test(&state, pack, server_request(true));
    wait_console(&seen, "servidor:console.pronto").await;
    let port = state.servers.current().unwrap().port.unwrap();
    assert_eq!(state.tests.current().unwrap().state, GamePhase::Running);
    state.tests.stop(pack).await.unwrap();
    let summary = tokio::time::timeout(Duration::from_secs(70), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(summary.outcome, Outcome::StoppedByUser);
    let side = summary.server.unwrap();
    assert!(side.only && !side.stop_forced);
    assert!(port_is_free(port));
    assert!(
        seen.console_texts()
            .iter()
            .any(|text| text.contains("Stopping the server"))
    );

    // CA-T27-05: "Fechar o Warden" com o servidor aberto.
    let (task, seen) = spawn_test(&state, pack, server_request(true));
    wait_console(&seen, "servidor:console.pronto").await;
    let port = state.servers.current().unwrap().port.unwrap();
    state.servers.kill_all().await;
    assert!(state.tests.stop_all(crate::test_session::QUIT_WAIT).await);
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(
        port_is_free(port),
        "nenhum java do servidor segurando a porta"
    );
    assert!(state.servers.current().is_none());
}

/// Os processos vivos com a pasta de trabalho dentro de `root` (o servidor e o jogo simulados
/// rodam nas pastas do teste). Só no Linux, pelo `/proc`; nos outros sistemas, a porta livre é
/// a prova.
fn processes_in(root: &Path) -> Vec<u32> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            let cwd = std::fs::read_link(entry.path().join("cwd")).ok()?;
            // Um zumbi (já morto, à espera do pai) não segura nada.
            let status = std::fs::read_to_string(entry.path().join("status")).ok()?;
            let zombie = status
                .lines()
                .any(|line| line.starts_with("State:") && line.contains('Z'));
            (cwd.starts_with(&root) && !zombie).then_some(pid)
        })
        .collect()
}

/// O que se via quando o `server-state` disse `exited`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ExitSeen {
    port: Option<u16>,
    port_free: bool,
    processes: Vec<u32>,
}

/// Grava, a cada `exited` do `server-state`, se a porta já estava livre e se sobrava processo.
fn watch_exits(state: &AppState, root: &Path) -> Arc<StdMutex<Vec<ExitSeen>>> {
    let seen: Arc<StdMutex<Vec<ExitSeen>>> = Arc::default();
    let log = Arc::clone(&seen);
    let root = root.to_path_buf();
    state.servers.connect(Arc::new(move |server| {
        if server.phase == ServerPhase::Exited {
            log.lock().unwrap().push(ExitSeen {
                port: server.port,
                port_free: server.port.is_none_or(port_is_free),
                processes: processes_in(&root),
            });
        }
    }));
    seen
}

/// Um teste com o servidor e o jogo que falha depois do "Done" não deixa nada aberto: o
/// servidor morreu, a porta está livre, nenhum processo sobrou, o registro está vazio (o
/// "Fechar o Warden" não tem o que encerrar) e o `exited` só saiu depois da morte.
async fn assert_nothing_left(state: &AppState, root: &Path, exits: &StdMutex<Vec<ExitSeen>>) {
    // Com o pânico, o encerramento segue numa tarefa: espera o registro sair.
    let deadline = Instant::now() + Duration::from_secs(30);
    while state.servers.current().is_some() {
        assert!(Instant::now() < deadline, "o registro do servidor não saiu");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let exits = exits.lock().unwrap().clone();
    assert_eq!(exits.len(), 1, "um exited só: {exits:?}");
    let exit = &exits[0];
    let port = exit.port.expect("o servidor abriu numa porta");
    assert!(exit.port_free, "exited com a porta ainda ocupada: {exit:?}");
    assert!(
        exit.processes.is_empty(),
        "exited com processo vivo: {exit:?}"
    );
    assert!(
        port_is_free(port),
        "nenhum java do servidor segurando a porta"
    );
    assert!(processes_in(root).is_empty(), "nenhum processo sobrou");
    assert!(state.tests.current().is_none());
    state.servers.kill_all().await;
}

/// Um pack em que o servidor fica pronto e o jogo (simulado) entraria nele.
fn ready_pack(state: &AppState, root: &Path) -> warden_core::PackId {
    accept_eula(state);
    let pack_root = root.join("pack");
    write_pack(&pack_root, &[("config/a.toml", b"x = 1")], "conectar");
    register(state, &pack_root)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn jogo_com_java_inexistente_nao_deixa_o_servidor_orfao() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("sem-java").join("java");
    let tweak = LaunchTweak {
        options: Arc::new(move |options| options.java.launcher.clone_from(&missing)),
        env: Vec::new(),
        refuse_command: false,
    };
    let Some(state) = server_state_with(dir.path(), Some(tweak)) else {
        return;
    };
    let pack = ready_pack(&state, dir.path());
    let exits = watch_exits(&state, dir.path());
    let (sink, seen) = sink();
    let error = tokio::time::timeout(
        Duration::from_secs(60),
        run_test(&state, pack, server_request(false), sink),
    )
    .await
    .expect("o teste não terminou")
    .unwrap_err();
    assert_eq!(
        error.code,
        ErrorCode::Launcher(warden_launcher::LauncherErrorCode::LaunchFailed)
    );
    assert!(
        seen.console_texts()
            .iter()
            .any(|text| text == "servidor:console.pronto"),
        "o servidor ficou pronto antes do jogo falhar"
    );
    assert_nothing_left(&state, dir.path(), &exits).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn falha_ao_preparar_o_jogo_depois_do_done_encerra_o_servidor() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let tweak = LaunchTweak {
        options: Arc::new(|_| {}),
        env: Vec::new(),
        refuse_command: true,
    };
    let Some(state) = server_state_with(dir.path(), Some(tweak)) else {
        return;
    };
    let pack = ready_pack(&state, dir.path());
    let exits = watch_exits(&state, dir.path());
    let (sink, seen) = sink();
    let error = tokio::time::timeout(
        Duration::from_secs(60),
        run_test(&state, pack, server_request(false), sink),
    )
    .await
    .expect("o teste não terminou")
    .unwrap_err();
    assert_eq!(
        error.code,
        ErrorCode::App(crate::error::AppErrorCode::Internal)
    );
    assert!(
        error
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("recusada")),
        "{error:?}"
    );
    assert!(
        seen.console_texts()
            .iter()
            .any(|text| text == "servidor:console.pronto")
    );
    assert_nothing_left(&state, dir.path(), &exits).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn panico_com_o_servidor_aberto_encerra_o_servidor_antes_do_exited() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let tweak = LaunchTweak {
        options: Arc::new(|_| panic!("pânico simulado ao preparar o jogo")),
        env: Vec::new(),
        refuse_command: false,
    };
    let Some(state) = server_state_with(dir.path(), Some(tweak)) else {
        return;
    };
    let pack = ready_pack(&state, dir.path());
    let exits = watch_exits(&state, dir.path());
    let (task, seen) = spawn_test(&state, pack, server_request(false));
    let joined = tokio::time::timeout(Duration::from_secs(60), task)
        .await
        .expect("o teste não terminou");
    assert!(joined.unwrap_err().is_panic());
    assert!(
        seen.console_texts()
            .iter()
            .any(|text| text == "servidor:console.pronto")
    );
    assert_nothing_left(&state, dir.path(), &exits).await;
}

/// Um mod trocado no pack enquanto outro baixa: o jogo e o servidor recebem a mesma versão.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pack_mudado_durante_o_download_chega_igual_ao_jogo_e_ao_servidor() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    accept_eula(&state);
    let gate = NetGate::start().await;
    answer_mod(&gate, "vale-1.jar");
    answer_mod(&gate, "vale-2.jar");
    let root = dir.path().join("pack");
    let slow = gate_mod(&gate, "lento.jar");
    let write = |vale: &str| {
        let vale = gate_mod(&gate, vale);
        let files: &[(&str, &[u8])] = &[
            ("mods/lento.pw.toml", slow.as_bytes()),
            ("mods/vale.pw.toml", vale.as_bytes()),
        ];
        write_pack(&root, files, "conectar");
    };
    write("vale-1.jar");
    let pack = register(&state, &root);
    let (task, seen) = spawn_test(&state, pack, server_request(false));
    wait_download(&gate, "lento.jar").await;
    // Uma edição fora do Warden, que não passa pela trava.
    write("vale-2.jar");
    answer_mod(&gate, "lento.jar");
    wait_console(&seen, "jogo conectado").await;
    state.tests.stop(pack).await.unwrap();
    let summary = tokio::time::timeout(LIMIT, task)
        .await
        .expect("o teste não terminou")
        .unwrap()
        .unwrap();
    assert_session_of(&state, pack, &root, &summary, 2);
    let game_dir = InstanceDirs::for_pack(&state.paths, pack).game_dir;
    let server = server_dirs(&state.paths, pack).game_dir;
    for mods in [game_dir.join("mods"), server.join("mods")] {
        assert!(mods.join("vale-2.jar").is_file(), "{}", mods.display());
        assert!(!mods.join("vale-1.jar").exists(), "{}", mods.display());
    }
}

/// "Só o servidor": o que muda durante o download manual vale para a sessão e para a memória do
/// servidor.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn so_o_servidor_guarda_o_pack_que_rodou() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let jar = b"jar do Entity Culling".to_vec();
    let curseforge = blocked_curseforge(448_233, 6_000_001, "entityculling-1.0.jar", &jar).await;
    let Some((state, pack, root)) = blocked_pack(dir.path(), &curseforge, &jar) else {
        return;
    };
    let state = with_server(state, None).unwrap();
    accept_eula(&state);
    let (task, seen) = spawn_test(&state, pack, server_request(true));
    let item = wait_manual_downloads(&state, pack).await;
    let mods = 41;
    change_pack(&state, pack, || {
        let meta = std::fs::read(root.join("mods/entityculling.pw.toml")).unwrap();
        let more: Vec<String> = (1..mods).map(|n| format!("mods/mod-{n}.jar")).collect();
        let mut files: Vec<(&str, &[u8])> = more
            .iter()
            .map(|path| (path.as_str(), path.as_bytes()))
            .collect();
        files.push(("mods/entityculling.pw.toml", &meta));
        write_pack(&root, &files, "acentos");
        set_pack_version(&root, "2.0.0");
    })
    .await;
    let chosen = dir.path().join("entityculling-1.0.jar");
    std::fs::write(&chosen, &jar).unwrap();
    state
        .manual_downloads
        .provide(pack, &item, chosen)
        .await
        .unwrap();
    wait_console(&seen, "servidor:console.pronto").await;
    state.tests.stop(pack).await.unwrap();
    let summary = tokio::time::timeout(LIMIT, task)
        .await
        .expect("o teste não terminou")
        .unwrap()
        .unwrap();
    assert_session_of(&state, pack, &root, &summary, mods);
    assert_eq!(
        summary.server.unwrap().memory_mb,
        warden_server::server_memory_mb(mods)
    );
}

// "Recarregar no jogo" com o servidor local aberto (SPEC T26, CA-T26-04).

const SCRIPT: &str = "kubejs/server_scripts/receitas.js";
const CLIENT_SCRIPT: &str = "kubejs/client_scripts/dicas.js";
const KUBEJS_6: &str = "mods/kubejs-forge-2001.6.5-build.26.jar";
const KUBEJS_7: &str = "mods/kubejs-neoforge-2101.7.1-build.181.jar";

/// Um pack com o KubeJS (pelo nome do arquivo) e dois scripts.
fn write_script_pack(root: &Path, kubejs: &str, script: &str, fake_args: &str) {
    write_pack(
        root,
        &[
            (kubejs, b"jar do KubeJS"),
            (SCRIPT, script.as_bytes()),
            (CLIENT_SCRIPT, b"dicas"),
        ],
        fake_args,
    );
}

/// Salva o script no pack e o leva ao teste aberto, como o editor.
async fn save_script(
    state: &AppState,
    pack: PackId,
    (path, before, after): (&str, &str, &str),
    overwrite: bool,
) -> InstanceCopy {
    let root = &state.packs.get(pack).unwrap().path;
    std::fs::write(root.join(path), after).unwrap();
    let before = super::super::tests::sha256(before.as_bytes());
    scripts::copy_impl(state, pack, path.into(), before, overwrite)
        .await
        .unwrap()
}

/// Recarrega o script e confere que foi pelo console do servidor, com a resposta dele.
async fn assert_reloads_in_server(state: &AppState, pack: PackId, command: &str) {
    let outcome = scripts::reload_impl(state, pack, SCRIPT.into())
        .await
        .unwrap();
    assert_eq!(
        outcome.route,
        ReloadRoute::ServerConsole {
            command: command.into()
        }
    );
    let answer = format!("Comando recebido: {command}");
    assert!(outcome.response.contains(&answer), "{:?}", outcome.response);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t26_04_so_o_servidor_recarrega_o_script_salvo_pelo_console() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    accept_eula(&state);
    let root = dir.path().join("pack");
    write_script_pack(&root, KUBEJS_6, "v1", "filhos 1");
    let pack = register(&state, &root);
    // Sobras de um teste antigo com o jogo: outro texto, um erro já resolvido e o servidor web.
    let client = InstanceDirs::for_pack(&state.paths, pack).game_dir;
    for (file, text) in [
        (SCRIPT, "v0"),
        (
            "logs/kubejs/server.log",
            "[05:43:00] [ERROR] ! receitas.js#1: erro do teste antigo\n",
        ),
        (
            "kubejs/config/web_server.json",
            r#"{"enabled":true,"port":61423,"auth":"token-de-teste"}"#,
        ),
    ] {
        let file = client.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let (task, seen) = spawn_test(&state, pack, server_request(true));
    wait_console(&seen, "servidor:console.pronto").await;

    // A interface sabe por aqui que a instância do jogo não faz parte do teste.
    assert!(state.servers.current().unwrap().server_only);

    // O texto salvo chega à pasta do servidor; a instância do jogo, fora deste teste, fica como
    // está. O script de cliente não tem para onde ir.
    let server = server_dirs(&state.paths, pack).game_dir;
    let copied = save_script(&state, pack, (SCRIPT, "v1", "v2"), false).await;
    assert_eq!(copied, InstanceCopy::Copied);
    assert_eq!(std::fs::read_to_string(server.join(SCRIPT)).unwrap(), "v2");
    assert_eq!(std::fs::read_to_string(client.join(SCRIPT)).unwrap(), "v0");
    let copied = save_script(&state, pack, (CLIENT_SCRIPT, "dicas", "outras"), false).await;
    assert_eq!(copied, InstanceCopy::NoInstance);

    assert_reloads_in_server(&state, pack, "kubejs reload server_scripts").await;
    // Só responde por essa pasta: o servidor da busca do culpado e o da validação do pacote
    // abrem em outras e não recebem a recarga.
    assert!(state.servers.phase_in(pack, &server).is_some());
    assert_eq!(state.servers.phase_in(pack, &client), None);

    // Os erros são os do servidor.
    let logs = server.join("logs/kubejs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(
        logs.join("server.log"),
        "[05:43:00] [ERROR] ! receitas.js#2: erro no servidor\n",
    )
    .unwrap();
    let problems = scripts::problems_impl(&state, pack).await.unwrap();
    let messages: Vec<&str> = problems
        .problems
        .iter()
        .map(|problem| problem.message.as_str())
        .collect();
    assert_eq!(messages, ["erro no servidor"]);

    // Com o KubeJS 7, sem o jogo aberto não há servidor web: também pelo console.
    write_script_pack(&root, KUBEJS_7, "v2", "filhos 1");
    assert_reloads_in_server(&state, pack, "reload").await;

    state.tests.stop(pack).await.unwrap();
    tokio::time::timeout(LIMIT, task)
        .await
        .expect("o teste não terminou")
        .unwrap()
        .unwrap();
    let outcome = scripts::reload_impl(&state, pack, SCRIPT.into())
        .await
        .unwrap();
    assert_eq!(outcome.route, ReloadRoute::NoGame);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t26_04_com_o_jogo_e_o_servidor_o_script_vai_para_os_dois() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    accept_eula(&state);
    let root = dir.path().join("pack");
    write_script_pack(&root, KUBEJS_6, "v1", "conectar");
    let pack = register(&state, &root);
    let (task, seen) = spawn_test(&state, pack, server_request(false));
    wait_console(&seen, "jogo conectado").await;
    let client = InstanceDirs::for_pack(&state.paths, pack).game_dir;
    let server = server_dirs(&state.paths, pack).game_dir;
    assert!(!state.servers.current().unwrap().server_only);
    let texts = || [&client, &server].map(|dir| std::fs::read_to_string(dir.join(SCRIPT)).unwrap());

    let copied = save_script(&state, pack, (SCRIPT, "v1", "v2"), false).await;
    assert_eq!(copied, InstanceCopy::Copied);
    assert_eq!(texts(), ["v2", "v2"]);
    assert_reloads_in_server(&state, pack, "kubejs reload server_scripts").await;

    // Mudado direto na instância: nada é gravado até a pessoa escolher.
    std::fs::write(client.join(SCRIPT), "da instância").unwrap();
    let copied = save_script(&state, pack, (SCRIPT, "v2", "v3"), false).await;
    assert_eq!(copied, InstanceCopy::InstanceChanged);
    assert_eq!(texts(), ["da instância", "v2"]);
    // Recarregar assim usa os scripts da instância, o que o teste aberto mostra: o arquivo
    // aberto e os outros, que o comando também recarrega. O de cliente não vai.
    let other = "kubejs/startup_scripts/sub/itens.js";
    std::fs::create_dir_all(client.join(other).parent().unwrap()).unwrap();
    std::fs::write(client.join(other), "outro").unwrap();
    std::fs::write(client.join(CLIENT_SCRIPT), "só do jogo").unwrap();
    assert_reloads_in_server(&state, pack, "kubejs reload server_scripts").await;
    assert_eq!(texts(), ["da instância", "da instância"]);
    assert!(server.join(other).is_file(), "o outro script não chegou");
    let client_script = std::fs::read_to_string(server.join(CLIENT_SCRIPT)).unwrap();
    assert_eq!(client_script, "dicas");
    let copied = save_script(&state, pack, (SCRIPT, "v2", "v3"), true).await;
    assert_eq!(copied, InstanceCopy::Copied);
    assert_eq!(texts(), ["v3", "v3"]);

    // Os erros juntam os dois lados, sem repetir; os de scripts de servidor são os do servidor.
    let same = "[05:43:00] [ERROR] ! itens.js#1: nos dois\n";
    for (dir, log, text) in [
        (&client, "startup", same),
        (&server, "startup", same),
        (
            &client,
            "client",
            "[05:43:00] [ERROR] ! dicas.js#1: no jogo\n",
        ),
        (
            &client,
            "server",
            "[05:43:00] [ERROR] ! receitas.js#1: antigo\n",
        ),
        (
            &server,
            "server",
            "[05:43:00] [ERROR] ! receitas.js#2: no servidor\n",
        ),
    ] {
        let logs = dir.join("logs/kubejs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join(format!("{log}.log")), text).unwrap();
    }
    let problems = scripts::problems_impl(&state, pack).await.unwrap();
    let mut messages: Vec<&str> = problems
        .problems
        .iter()
        .map(|problem| problem.message.as_str())
        .collect();
    messages.sort_unstable();
    assert_eq!(messages, ["no jogo", "no servidor", "nos dois"]);
    assert_eq!(problems.logs.len(), 3, "{:?}", problems.logs);

    state.tests.stop(pack).await.unwrap();
    tokio::time::timeout(LIMIT, task)
        .await
        .expect("o teste não terminou")
        .unwrap()
        .unwrap();
}

/// Os nomes dos arquivos de `kubejs/server_scripts/`, em ordem.
fn server_script_names(game: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(game.join("kubejs/server_scripts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort_unstable();
    names
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recarregar_com_o_jogo_apaga_do_servidor_o_script_que_saiu_da_instancia() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    accept_eula(&state);
    let root = dir.path().join("pack");
    write_script_pack(&root, KUBEJS_6, "v1", "conectar");
    let pack = register(&state, &root);
    let (task, seen) = spawn_test(&state, pack, server_request(false));
    wait_console(&seen, "jogo conectado").await;
    let client = InstanceDirs::for_pack(&state.paths, pack).game_dir;
    let server = server_dirs(&state.paths, pack).game_dir;

    // Renomeado na instância: o servidor não pode rodar os dois.
    let scripts = client.join("kubejs/server_scripts");
    std::fs::rename(client.join(SCRIPT), scripts.join("novas.js")).unwrap();
    std::fs::write(scripts.join("teste.js"), "só da instância").unwrap();
    assert_reloads_in_server(&state, pack, "kubejs reload server_scripts").await;
    assert_eq!(server_script_names(&server), ["novas.js", "teste.js"]);
    std::fs::remove_file(scripts.join("teste.js")).unwrap();
    assert_reloads_in_server(&state, pack, "kubejs reload server_scripts").await;
    assert_eq!(server_script_names(&server), ["novas.js"]);
    // O script de cliente, que o servidor não carrega, não é tocado.
    assert!(server.join(CLIENT_SCRIPT).is_file());

    state.tests.stop(pack).await.unwrap();
    tokio::time::timeout(LIMIT, task)
        .await
        .expect("o teste não terminou")
        .unwrap()
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn o_teste_com_servidor_comeca_so_com_os_scripts_do_pack() {
    let _one = ONE_SERVER.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let Some(state) = server_state(dir.path()) else {
        return;
    };
    accept_eula(&state);
    let root = dir.path().join("pack");
    write_script_pack(&root, KUBEJS_6, "v1", "filhos 1");
    let pack = register(&state, &root);
    let server = server_dirs(&state.paths, pack).game_dir;
    // O que uma recarga do teste anterior deixou: um script só da instância e o do pack mudado.
    for (file, text) in [
        ("kubejs/server_scripts/teste.js", "só da instância"),
        ("kubejs/startup_scripts/sub/itens.js", "só da instância"),
        ("scripts/antigo.zs", "só da instância"),
        (SCRIPT, "da instância"),
        ("kubejs/config/common.json", "{}"),
    ] {
        let file = server.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let (task, seen) = spawn_test(&state, pack, server_request(true));
    wait_console(&seen, "servidor:console.pronto").await;
    assert_eq!(server_script_names(&server), ["receitas.js"]);
    assert_eq!(std::fs::read_to_string(server.join(SCRIPT)).unwrap(), "v1");
    assert!(!server.join("kubejs/startup_scripts/sub/itens.js").exists());
    assert!(!server.join("scripts/antigo.zs").exists());
    assert!(server.join("kubejs/config/common.json").is_file());

    state.tests.stop(pack).await.unwrap();
    tokio::time::timeout(LIMIT, task)
        .await
        .expect("o teste não terminou")
        .unwrap()
        .unwrap();
}
