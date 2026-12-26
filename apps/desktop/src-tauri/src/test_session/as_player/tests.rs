//! "Testar como o jogador recebe" pelo app inteiro (CA-T13-14; ROADMAP L-07): o jogo simulado no
//! lugar do Minecraft, o bootstrap e o packwiz-installer **reais** (do `cargo xtask installer`) e
//! um servidor local que imita o `raw.githubusercontent.com`, a URL de download dos Releases e a
//! API do GitHub (que registra qualquer chamada).
//!
//! Sem Java (`WARDEN_TEST_JAVA` ou `JAVA_HOME`) ou sem os jars, avisam e passam; com
//! `WARDEN_REQUIRE_EXTERNALS=1` (CI), a falta dos jars é falha.

#![allow(clippy::print_stderr)] // aviso de teste pulado

use std::collections::BTreeMap;
use std::fs;
use std::future::poll_fn;
use std::pin::{Pin, pin};
use std::task::Poll;
use std::time::{Duration, Instant};

use warden_instance::player_install::{PlayerItemKind, PlayerSource};
use warden_launcher::outcome::Outcome;
use warden_launcher::session::SESSION_FILE;
use warden_project::registry::PackRecord;
use warden_versioning::publish::{PublishRequest, PublishTree};
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

use warden_core::PackId;
use warden_launcher::{EngineDirs, PortableMcEngine};

use super::super::tests::{
    Seen, class_dir, java, java_major, register, sink, spawn_test, wait_running, write_pack,
};
use super::*;
use crate::error::ErrorCode;
use crate::events::{GamePhase, OperationEvent};
use crate::operations::{OperationHandle, OperationState};
use crate::state::AppState;
use crate::state::tests::test_state;
use crate::test_session::fake::FakeGame;
use crate::test_session::{TestMode, TestRequest, TestSessions, session_dir, sessions_of};

/// Proxy HTTPS fechado: nada sai para a internet.
const NO_INTERNET: [&str; 2] = ["-Dhttps.proxyHost=127.0.0.1", "-Dhttps.proxyPort=9"];

/// O repositório simulado.
pub(crate) const REPO: &str = "dono/vale";

/// Os jars do `cargo xtask installer` (`externals.json`).
fn installer_jars() -> Option<(PathBuf, PathBuf)> {
    let dir = std::env::var_os("WARDEN_INSTALLER_CACHE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let base = if cfg!(windows) {
                PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                    .join("Warden-dev")
                    .join("cache")
            } else {
                std::env::var_os("XDG_CACHE_HOME")
                    .filter(|value| !value.is_empty())
                    .map(PathBuf::from)
                    .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))?
                    .join("Warden-dev")
            };
            Some(base.join("installer"))
        })?;
    let found = (
        dir.join(warden_instance::BOOTSTRAP.file_name),
        dir.join(warden_instance::INSTALLER.file_name),
    );
    if found.0.is_file() && found.1.is_file() {
        return Some(found);
    }
    assert!(
        std::env::var_os("WARDEN_REQUIRE_EXTERNALS").is_none_or(|value| value != "1"),
        "WARDEN_REQUIRE_EXTERNALS=1, mas os jars do instalador não estão em {dir:?} (rode \
         `cargo xtask installer`)"
    );
    eprintln!("sem os jars do instalador (cargo xtask installer): teste pulado");
    None
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Um metafile por link, com o jar no servidor simulado.
fn metafile(server: &MockServer, name: &str, file: &str, side: &str, extra: &str) -> String {
    format!(
        "name = \"{name}\"\nfilename = \"{file}\"\nside = \"{side}\"\n\n[download]\nurl = \"{}/files/{file}\"\nhash-format = \"sha256\"\nhash = \"{}\"\n{extra}",
        server.uri(),
        sha256_hex(file.as_bytes())
    )
}

/// A versão 1.0.0 salva, final e publicada com os arquivos de `tree` (a linha de publicação
/// local).
pub(crate) fn publish(root: &Path, tree: &PublishTree) {
    let identity = Identity::for_pack("Autor", None);
    let repo = PackRepo::init(root, InitialPoint::Created, &identity, Moment::now_utc()).unwrap();
    fs::write(root.join("README.md"), "Vale\n").unwrap();
    repo.save_version(&SaveVersion {
        version: "1.0.0",
        tag_message: "## 1.0.0\n",
        identity: &identity,
        when: Moment::now_utc(),
        mark_final: true,
    })
    .unwrap();
    let prepared = repo
        .prepare_publication(&PublishRequest {
            version: "1.0.0",
            tree,
            notes: "",
            pack_name: "Vale de Teste",
            identity: &identity,
            when: Moment::now_utc(),
        })
        .unwrap();
    repo.record_publication(&prepared).unwrap();
}

/// O repositório [`REPO`] ligado ao pack.
pub(crate) fn link_repository(state: &AppState, pack: PackId) {
    let (owner, name) = REPO.split_once('/').unwrap();
    let link = serde_json::json!({ "owner": owner, "name": name, "private": false });
    state.packs.set_extra(pack, "github", Some(link)).unwrap();
}

/// O Java do computador e os jars do instalador (`(nome, bytes)`). Falha se faltarem: os casos da
/// trava do pack não pulam.
pub(crate) fn real_installer() -> (PathBuf, [(&'static str, Vec<u8>); 2]) {
    let java = java().expect("falta o Java: defina WARDEN_TEST_JAVA ou JAVA_HOME");
    let (bootstrap, installer) =
        installer_jars().expect("faltam os jars do instalador: rode `cargo xtask installer`");
    let jars = [
        (warden_instance::BOOTSTRAP.file_name, bootstrap),
        (warden_instance::INSTALLER.file_name, installer),
    ];
    (
        java,
        jars.map(|(name, path)| (name, fs::read(path).unwrap())),
    )
}

/// O pack, o app e o "GitHub" simulado.
struct Ctx {
    _dir: tempfile::TempDir,
    state: Arc<AppState>,
    server: MockServer,
    root: PathBuf,
    pack: PackId,
}

impl Ctx {
    /// O pack (Sodium, Crash Assistant marcado como ferramenta do jogador, Zoom opcional
    /// desligado e uma config), registrado; `published`: com o link do GitHub e a versão 1.0.0
    /// publicada, servida pelo `raw` simulado.
    async fn start(published: bool) -> Option<Self> {
        let java = java().or_else(|| {
            eprintln!("sem Java (WARDEN_TEST_JAVA ou JAVA_HOME): teste pulado");
            None
        })?;
        let (bootstrap, installer) = installer_jars()?;
        let dir = tempfile::tempdir().unwrap();
        let server = MockServer::start().await;
        Mock::given(path_regex("^/api/"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;
        for (jar, file) in [
            (warden_instance::BOOTSTRAP, &bootstrap),
            (warden_instance::INSTALLER, &installer),
        ] {
            Mock::given(method("GET"))
                .and(path(format!("/releases/{}", jar.file_name)))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(fs::read(file).unwrap()))
                .mount(&server)
                .await;
        }
        for file in ["sodium.jar", "crash.jar", "zoom.jar"] {
            Mock::given(method("GET"))
                .and(path(format!("/files/{file}")))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(file.as_bytes().to_vec()))
                .mount(&server)
                .await;
        }

        let mut state = test_state(dir.path());
        let engine = PortableMcEngine::new(EngineDirs::under(&dir.path().join("shared")), None);
        let major = java_major(&java);
        let mut sessions = TestSessions::with_engine(
            Arc::new(engine),
            Some(FakeGame::new(class_dir(), java, major)),
        );
        sessions.player.installer_base =
            Some(Url::parse(&format!("{}/releases/", server.uri())).unwrap());
        sessions.player.jvm_args = NO_INTERNET.iter().map(|arg| (*arg).to_owned()).collect();
        sessions.player.raw_base = Some(Url::parse(&format!("{}/raw/", server.uri())).unwrap());
        sessions.player.packwiz = crate::commands::inventory::tests::packwiz_binary()
            .map(|binary| crate::commands::inventory::tests::test_packwiz(&state, binary));
        state.tests = Arc::new(sessions);

        let root = dir.path().join("pack");
        let sodium = metafile(&server, "Sodium", "sodium.jar", "client", "");
        let crash = metafile(&server, "Crash Assistant", "crash.jar", "client", "");
        let zoom = metafile(
            &server,
            "Zoom",
            "zoom.jar",
            "client",
            "\n[option]\noptional = true\ndefault = false\n",
        );
        write_pack(
            &root,
            &[
                ("config/sodium.json", b"{}\n"),
                ("mods/sodium.pw.toml", sodium.as_bytes()),
                ("mods/crash.pw.toml", crash.as_bytes()),
                ("mods/zoom.pw.toml", zoom.as_bytes()),
            ],
            "filhos 1",
        );
        fs::create_dir_all(root.join(".warden")).unwrap();
        fs::write(
            root.join(".warden/project.toml"),
            "[player-tools]\ncrash-assistant = \"mods/crash.pw.toml\"\n",
        )
        .unwrap();
        let record = PackRecord {
            id: PackId::new(),
            name: "Vale de Teste".into(),
            path: root.clone(),
            last_test: None,
            extra: BTreeMap::new(),
        };
        let pack = record.id;
        state.packs.insert(record).unwrap();
        let ctx = Self {
            _dir: dir,
            state: Arc::new(state),
            server,
            root,
            pack,
        };
        if published {
            link_repository(&ctx.state, pack);
            publish(&ctx.root, &ctx.tree());
        }
        Some(ctx)
    }

    /// Os arquivos do pack que vão para o GitHub (sem `.warden/` e sem o arquivo do jogo
    /// simulado).
    fn tree(&self) -> PublishTree {
        let paths = [
            "pack.toml",
            "index.toml",
            "config/sodium.json",
            "mods/sodium.pw.toml",
            "mods/crash.pw.toml",
            "mods/zoom.pw.toml",
        ];
        paths
            .into_iter()
            .map(|path| (path.to_owned(), fs::read(self.root.join(path)).unwrap()))
            .collect()
    }

    /// O `raw` simulado entrega `tree`.
    async fn serve_raw(&self, tree: &PublishTree) {
        for (relative, bytes) in tree {
            Mock::given(method("GET"))
                .and(path(format!("/raw/{REPO}/main/{relative}")))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.clone()))
                .with_priority(1)
                .mount(&self.server)
                .await;
        }
    }

    /// A instância de teste normal do pack, com um mundo e uma config mudada.
    fn work_instance(&self) -> PathBuf {
        let game = InstanceDirs::for_pack(&self.state.paths, self.pack).game_dir;
        fs::create_dir_all(game.join("saves/Mundo")).unwrap();
        fs::write(game.join("saves/Mundo/level.dat"), "mundo").unwrap();
        fs::create_dir_all(game.join("config")).unwrap();
        fs::write(game.join("config/sodium.json"), "{\"local\": true}\n").unwrap();
        game
    }

    /// A instância limpa do teste em andamento.
    fn clean_game_dir(&self) -> Option<PathBuf> {
        fs::read_dir(self.state.paths.tmp_dir())
            .ok()?
            .flatten()
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(warden_instance::CLEAN_PREFIX)
            })
            .map(|entry| entry.path().join("minecraft"))
    }

    /// Testa como o jogador recebe, espera o jogo abrir, roda `while_open` e para o jogo.
    async fn run(&self, while_open: impl FnOnce(&Path)) -> (TestSessionSummary, Arc<Seen>) {
        let request = TestRequest {
            mode: TestMode::AsPlayer,
            ..TestRequest::default()
        };
        let (task, seen) = spawn_test(&self.state, self.pack, request);
        let deadline = Instant::now() + Duration::from_secs(60);
        while !self
            .state
            .tests
            .current()
            .is_some_and(|game| game.state == GamePhase::Running)
        {
            if task.is_finished() {
                let result = task.await.unwrap();
                panic!("o teste terminou antes de abrir: {result:?}");
            }
            assert!(Instant::now() < deadline, "o jogo não abriu em 60 s");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        wait_running(&self.state, &seen).await;
        while_open(
            &self
                .clean_game_dir()
                .expect("instância limpa durante o jogo"),
        );
        self.state.tests.stop(self.pack).await.unwrap();
        let summary = tokio::time::timeout(Duration::from_secs(20), task)
            .await
            .expect("o teste não terminou")
            .unwrap()
            .unwrap();
        (summary, seen)
    }

    fn report(&self, summary: &TestSessionSummary) -> PlayerReport {
        let dir = session_dir(&self.state.paths, self.pack, &summary.id).unwrap();
        report_of(&dir.read_record().unwrap()).expect("resultado na sessão")
    }
}

fn warnings(seen: &Seen) -> Vec<AppErrorCode> {
    seen.events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|event| match event {
            OperationEvent::Warning { error } => match error.code {
                ErrorCode::App(code) => Some(code),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// CA-T13-14 pelo app: o pack publicado, instalado do zero pelo link com o bootstrap real e sem
/// nenhuma chamada à API do GitHub, numa instância limpa (sem os mundos e as configs da
/// instância de trabalho) que tem o Crash Assistant e é apagada no fim; os registros ficam na
/// sessão.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t13_14_pelo_link_publicado_numa_instancia_limpa() {
    let Some(ctx) = Ctx::start(true).await else {
        return;
    };
    ctx.serve_raw(&ctx.tree()).await;
    let work = ctx.work_instance();
    let (summary, seen) = ctx
        .run(|game| {
            assert!(
                game.join("mods/crash.jar").is_file(),
                "Crash Assistant (D16)"
            );
            assert!(game.join("mods/sodium.jar").is_file());
            assert!(
                !game.join("saves").exists(),
                "sem os mundos da instância de trabalho"
            );
            assert_eq!(
                fs::read_to_string(game.join("config/sodium.json")).unwrap(),
                "{}\n",
                "a config veio do pack, não da instância de trabalho"
            );
            fs::create_dir_all(game.join("logs")).unwrap();
            fs::write(game.join("logs/latest.log"), "linha do jogo\n").unwrap();
        })
        .await;
    assert_eq!(summary.mode, TestMode::AsPlayer);
    assert_eq!(summary.pack_version.as_deref(), Some("1.0.0"));
    assert!(warnings(&seen).is_empty(), "{:?}", warnings(&seen));

    let report = ctx.report(&summary);
    match &report.source {
        PlayerSource::Published { link, version } => {
            assert!(link.ends_with("/raw/dono/vale/main/pack.toml"), "{link}");
            assert_eq!(version.as_deref(), Some("1.0.0"));
        }
        PlayerSource::Local => panic!("devia vir do link publicado"),
    }
    assert!(!report.outdated);
    assert_eq!(report.crash_assistant, Some(true));
    let kinds: Vec<_> = report
        .items
        .iter()
        .map(|item| (item.kind, item.path.as_str(), item.default_on))
        .collect();
    assert_eq!(
        kinds,
        [(PlayerItemKind::Optional, "mods/zoom.jar", Some(false))]
    );

    // A instância temporária sumiu; os registros ficaram na sessão.
    assert!(
        ctx.clean_game_dir().is_none(),
        "a instância limpa é apagada no fim"
    );
    let session = session_dir(&ctx.state.paths, ctx.pack, &summary.id).unwrap();
    assert_eq!(
        fs::read_to_string(
            session
                .path()
                .join(warden_instance::KEPT_DIR)
                .join("logs/latest.log")
        )
        .unwrap(),
        "linha do jogo\n"
    );
    assert!(session.output_log().is_file());
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(session.path().join(SESSION_FILE)).unwrap()).unwrap();
    assert_eq!(json["mode"], "asPlayer");
    assert!(
        json["packTree"].is_null(),
        "não conta como teste da pasta local"
    );
    assert!(
        json.get("capture").is_none(),
        "sem captura numa instância que some"
    );
    assert_eq!(sessions_of(&ctx.state.paths, ctx.pack).unwrap()[0], summary);

    // A instância de trabalho não mudou.
    assert!(work.join("saves/Mundo/level.dat").is_file());
    assert_eq!(
        fs::read_to_string(work.join("config/sodium.json")).unwrap(),
        "{\"local\": true}\n"
    );

    // Nenhuma chamada à API do GitHub; o pack veio do raw.
    let requests = ctx.server.received_requests().await.unwrap();
    assert!(
        !requests
            .iter()
            .any(|request| request.url.path().starts_with("/api/")),
        "chamou a API do GitHub"
    );
    let raw_pack = format!("/raw/{REPO}/main/pack.toml");
    assert!(
        requests
            .iter()
            .any(|request| request.url.path() == raw_pack)
    );
}

/// Como a pessoa termina o teste com a janela do Crash Assistant na tela.
#[derive(Debug, Clone, Copy)]
enum Ending {
    CloseWindow,
    StopGame,
    CancelOperation,
}

/// CA-T13-16 (`launcher-6`): o jogo trava com a janela do Crash Assistant aberta. Ela e a
/// instância limpa ficam até a pessoa fechar a janela, clicar em "Parar jogo" ou cancelar.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t13_16_travou_com_a_janela_do_crash_assistant_aberta() {
    let Some(ctx) = Ctx::start(true).await else {
        return;
    };
    ctx.serve_raw(&ctx.tree()).await;
    fs::write(ctx.root.join(super::super::fake::ARGS_FILE), "janela 1").unwrap();
    for ending in [
        Ending::CloseWindow,
        Ending::StopGame,
        Ending::CancelOperation,
    ] {
        let request = TestRequest {
            mode: TestMode::AsPlayer,
            ..TestRequest::default()
        };
        let (task, seen) = spawn_test(&ctx.state, ctx.pack, request);
        let deadline = Instant::now() + Duration::from_secs(90);
        while !seen
            .console_texts()
            .contains(&"console.janelaAberta".to_owned())
        {
            assert!(
                !task.is_finished(),
                "{ending:?}: o teste terminou com a janela aberta: {:?}",
                seen.console_texts()
            );
            assert!(
                Instant::now() < deadline,
                "{ending:?}: sem o aviso da janela"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            seen.console_texts().contains(&"console.travou".to_owned()),
            "avisa que o jogo fechou"
        );
        let current = ctx.state.tests.current().expect("o teste continua ativo");
        assert_eq!(current.state, GamePhase::Running);
        let game_dir = ctx.clean_game_dir().expect("a instância limpa continua");
        assert!(game_dir.join("janela-aberta.txt").is_file());

        match ending {
            Ending::CloseWindow => {
                fs::write(game_dir.join("fechar-janela.txt"), "").unwrap();
            }
            Ending::StopGame => ctx.state.tests.stop(ctx.pack).await.unwrap(),
            Ending::CancelOperation => {
                ctx.state
                    .operations
                    .cancel(current.operation_id.unwrap())
                    .unwrap();
            }
        }
        let summary = tokio::time::timeout(Duration::from_secs(10), task)
            .await
            .expect("o teste não terminou")
            .unwrap()
            .unwrap();
        assert_eq!(summary.outcome, Outcome::Crashed, "{ending:?}");
        assert!(
            ctx.clean_game_dir().is_none(),
            "{ending:?}: instância apagada"
        );
        assert!(ctx.state.tests.current().is_none());
    }
}

/// "Por que travou" do "como o jogador recebe" (`app-sessao-teste-2`): a análise lê os registros da
/// instância limpa que travou, mesmo sem nenhum teste normal do pack; sem a análise gravada, lê a
/// cópia que ficou na sessão, nunca a instância de trabalho.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn por_que_travou_le_os_registros_da_instancia_do_jogador() {
    use crate::commands::diagnostics::crash::{SESSION_FIELD, crash_of_session};

    const REPORT: &str = "crash-reports/crash-teste-client.txt";
    let Some(ctx) = Ctx::start(true).await else {
        return;
    };
    ctx.serve_raw(&ctx.tree()).await;
    fs::write(ctx.root.join(super::super::fake::ARGS_FILE), "crash").unwrap();
    let request = TestRequest {
        mode: TestMode::AsPlayer,
        ..TestRequest::default()
    };
    let (sink, seen) = sink();
    let summary = crate::test_session::run_test(&ctx.state, ctx.pack, request, sink)
        .await
        .unwrap();
    assert_eq!(summary.outcome, Outcome::Crashed);
    assert!(warnings(&seen).is_empty(), "{:?}", warnings(&seen));

    let session = session_dir(&ctx.state.paths, ctx.pack, &summary.id).unwrap();
    let mut record = session.read_record().unwrap();
    let stored = record.extra.remove(SESSION_FIELD);
    let stored = stored.expect("a análise fica gravada na sessão");
    let sources = stored["sources"].as_array().unwrap();
    let names: Vec<_> = sources
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, [REPORT, "output.log"]);
    assert_eq!(stored["foundCause"], true);

    // A instância de trabalho, com um travamento que não é desta sessão.
    let work = ctx.work_instance();
    fs::create_dir_all(work.join("crash-reports")).unwrap();
    fs::write(
        work.join("crash-reports/crash-outro-client.txt"),
        "---- Minecraft Crash Report ----\n",
    )
    .unwrap();
    session.write_record(&record).unwrap();
    let diagnosis = crash_of_session(&ctx.state, ctx.pack, &summary.id).await;
    let diagnosis = diagnosis.unwrap();
    let names: Vec<_> = diagnosis.sources.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, [REPORT, "output.log"]);

    // Sem a cópia (o jogo não deixou registros): só o que é da sessão.
    fs::remove_dir_all(session.path().join(warden_instance::KEPT_DIR)).unwrap();
    let diagnosis = crash_of_session(&ctx.state, ctx.pack, &summary.id).await;
    let diagnosis = diagnosis.unwrap();
    let names: Vec<_> = diagnosis.sources.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["output.log"]);
}

/// CA-T13-14: com o `pack.toml` antigo sendo servido (o cache de até 5 minutos do GitHub), o
/// teste avisa que o GitHub ainda entrega a versão anterior.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ca_t13_14_pack_toml_antigo_avisa_versao_anterior() {
    let Some(ctx) = Ctx::start(true).await else {
        return;
    };
    let mut old = ctx.tree();
    let pack_toml = String::from_utf8(old["pack.toml"].clone()).unwrap();
    assert!(pack_toml.contains("version = \"1.0.0\""), "{pack_toml}");
    old.insert(
        "pack.toml".into(),
        pack_toml
            .replace("version = \"1.0.0\"", "version = \"0.9.0\"")
            .into_bytes(),
    );
    ctx.serve_raw(&old).await;
    let (summary, seen) = ctx.run(|_| {}).await;
    assert!(
        warnings(&seen).contains(&AppErrorCode::TestPlayerOldVersion),
        "{:?}",
        warnings(&seen)
    );
    let report = ctx.report(&summary);
    assert!(report.outdated);
    assert_eq!(report.received_version.as_deref(), Some("0.9.0"));
    assert_eq!(summary.pack_version.as_deref(), Some("0.9.0"));
}

/// Pack não publicado: o Warden exporta o estado atual e serve só em `127.0.0.1`, com o aviso.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pack_nao_publicado_vem_do_pack_exportado_agora() {
    let Some(ctx) = Ctx::start(false).await else {
        return;
    };
    if ctx.state.tests.player.packwiz.is_none() {
        eprintln!("sem o sidecar do packwiz: teste pulado");
        return;
    }
    let (summary, seen) = ctx
        .run(|game| {
            assert!(game.join("mods/crash.jar").is_file());
        })
        .await;
    assert_eq!(
        warnings(&seen),
        [AppErrorCode::TestPlayerLocalSource],
        "avisa que o pack exportado agora é servido só neste computador"
    );
    let report = ctx.report(&summary);
    assert_eq!(report.source, PlayerSource::Local);
    assert!(!report.outdated);
    assert_eq!(report.crash_assistant, Some(true));
    let kinds: Vec<_> = report
        .items
        .iter()
        .map(|item| (item.kind, item.path.as_str()))
        .collect();
    assert_eq!(kinds, [(PlayerItemKind::Optional, "mods/zoom.jar")]);
    assert!(
        !ctx.state.paths.cache_dir().join("staging").exists()
            || fs::read_dir(ctx.state.paths.cache_dir().join("staging"))
                .unwrap()
                .next()
                .is_none(),
        "a cópia exportada não fica para trás"
    );
}

/// O link que não responde vira erro claro, antes de baixar o instalador.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn link_publicado_fora_do_ar_vira_erro() {
    let Some(ctx) = Ctx::start(true).await else {
        return;
    };
    let request = TestRequest {
        mode: TestMode::AsPlayer,
        ..TestRequest::default()
    };
    let (task, _) = spawn_test(&ctx.state, ctx.pack, request);
    let error = task.await.unwrap().unwrap_err();
    assert_eq!(
        error.code,
        ErrorCode::App(AppErrorCode::TestPlayerLinkUnreachable)
    );
    assert_eq!(error.params["status"], "404");
    assert!(ctx.clean_game_dir().is_none());
}

#[test]
fn andamento_das_linhas_do_instalador() {
    let progress = installer_progress("(3/12) Downloaded sodium").unwrap();
    assert_eq!(progress, Progress::items(3, Some(12)));
    assert_eq!(installer_progress("Validating existing files..."), None);
    assert_eq!(installer_progress("(a/b) x"), None);
}

#[test]
fn bloqueados_sem_lugar_viram_erro_com_os_nomes() {
    let error = blocked_error(&[
        BlockedNotice {
            path: "mods/culling.jar".into(),
            page_url: None,
        },
        BlockedNotice {
            path: "mods/sub/b.jar".into(),
            page_url: None,
        },
    ]);
    assert_eq!(error.params["count"], "2");
    assert_eq!(error.params["names"], "culling.jar, b.jar");
}

/// O pack registrado e ligado ao repositório, sem Java nem instalador: para os passos do teste que
/// só leem o pack.
struct Reading {
    _dir: tempfile::TempDir,
    state: AppState,
    pack: PackId,
    root: PathBuf,
    operation: OperationHandle,
}

impl Reading {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let root = dir.path().join("pack");
        write_pack(&root, &[("config/a.txt", b"1\n")], "");
        let pack = register(&state, &root);
        link_repository(&state, pack);
        let operation = state
            .operations
            .start(crate::test_session::TEST_START, Some(pack), true);
        Self {
            _dir: dir,
            state,
            pack,
            root,
            operation,
        }
    }

    fn runner(&self) -> Runner<'_> {
        Runner {
            state: &self.state,
            pack_id: self.pack,
            request: TestRequest::default(),
            profile: crate::test_profiles::resolve(&self.state, self.pack, None).unwrap(),
            sink: sink().0,
            handle: &self.operation,
        }
    }

    /// Dá um passo em `reading` e confere que ela parou na fila da trava do pack.
    async fn assert_queued<T>(&self, mut reading: Pin<&mut impl Future<Output = T>>) {
        let queued = poll_fn(|cx| Poll::Ready(reading.as_mut().poll(cx).is_pending())).await;
        assert!(queued, "terminou sem esperar a gravação em curso");
        let operation = self.state.operations.get(self.operation.id()).unwrap();
        assert_eq!(
            operation.state,
            OperationState::WaitingForLock,
            "leu o pack sem esperar a gravação em curso"
        );
    }
}

/// A publicação testada fica na sessão: a origem espera a gravação em curso e a vê inteira.
#[tokio::test]
async fn a_origem_espera_a_gravacao_em_curso_no_pack() {
    let ctx = Reading::new();
    let runner = ctx.runner();
    let writing = ctx.state.locks.write(ctx.pack).await;
    let mut origin = pin!(runner.origin());
    ctx.assert_queued(origin.as_mut()).await;

    let tree = ["pack.toml", "index.toml"]
        .map(|name| (name.to_owned(), fs::read(ctx.root.join(name)).unwrap()));
    publish(&ctx.root, &tree.into());
    drop(writing);
    match origin.await.unwrap().source {
        PlayerSource::Published { version, .. } => assert_eq!(version.as_deref(), Some("1.0.0")),
        PlayerSource::Local => panic!("a publicação terminou antes da leitura"),
    }
}

/// O resultado fica na sessão: a comparação espera a gravação em curso, com o índice pela metade.
#[tokio::test]
async fn a_comparacao_espera_a_gravacao_em_curso_no_pack() {
    let ctx = Reading::new();
    let runner = ctx.runner();
    let index = ctx.root.join("index.toml");
    let whole = fs::read(&index).unwrap();
    let writing = ctx.state.locks.write(ctx.pack).await;
    fs::write(&index, "[[files").unwrap();
    let installed = Installed {
        received: Received::default(),
        blocked: Vec::new(),
    };
    let game_dir = ctx.root.join("../jogo");
    let mut report = pin!(runner.report(game_dir, installed, PlayerSource::Local, None, None));
    ctx.assert_queued(report.as_mut()).await;

    fs::write(&index, whole).unwrap();
    drop(writing);
    let report = report.await.unwrap();
    let missing: Vec<&str> = report.items.iter().map(|item| item.path.as_str()).collect();
    assert_eq!(missing, ["config/a.txt"]);
}

/// Cancelar o teste encerra na hora a espera pela trava antes da exportação.
#[tokio::test]
async fn cancelar_encerra_a_espera_da_exportacao() {
    let ctx = Reading::new();
    let runner = ctx.runner();
    let _writing = ctx.state.locks.write(ctx.pack).await;
    ctx.state.operations.cancel(ctx.operation.id()).unwrap();
    let staging = ctx.root.join("../saida");
    let error = tokio::time::timeout(Duration::from_secs(10), runner.export_now(&staging))
        .await
        .expect("a exportação continuou na fila depois de cancelada")
        .unwrap_err();
    assert!(error.is_cancelled(), "{error:?}");
}
