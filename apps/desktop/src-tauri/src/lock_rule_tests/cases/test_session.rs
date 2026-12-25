//! O Testar e a busca do culpado: casos do pacote `testar-sem-segurar-o-pack`.
//!
//! O Java e o jogo são simulados ([`simulate_game`]), menos nos casos da fase do Java. Nenhum
//! caso chega a abrir o jogo.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tempfile::TempDir;
use warden_bisect::Symptom;
use warden_core::PackId;
use warden_instance::InstanceDirs;
use warden_packwiz::{CurseForgeFile, HashFormat, IndexEntry, Metafile, PackIndex, Side};

use crate::bisect_session::tests::{fabric_jar, sha256, write_ready_world};
use crate::bisect_session::{BisectRequest, BisectSink, BisectView, RunMode};
use crate::commands::inventory::pack_root;
use crate::error::AppError;
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::support::{
    case_state, java_on_gate, pack_with_mods, save_curseforge_key, simulate_game,
};
use crate::lock_rule_tests::templates::{Failure, no_network, uses_network, waits_unlocked};
use crate::state::AppState;
use crate::test_session::{TestMode, TestRequest, TestSessionSummary, TestSink, run_test};

/// Consultar a CurseForge pelos arquivos que faltam.
const CURSEFORGE_FILES: (&str, &str) = ("POST", "/v1/mods/files");
/// Baixar o jar de [`gate_jar`].
const JAR: (&str, &str) = ("GET", "/files/vale.jar");
/// A primeira consulta de quem instala um servidor.
const SERVER_VERSIONS: (&str, &str) = ("GET", "/catalog/mc/game/version_manifest_v2.json");
/// A primeira consulta de quem baixa um Java 17.
const JAVA: (&str, &str) = ("GET", "/java/assets/latest/17/hotspot");

struct Setup {
    _dir: TempDir,
    gate: NetGate,
    state: Arc<AppState>,
    pack: PackId,
}

/// Um pack Fabric 1.20.1 sem mods, com a EULA aceita e a chave da CurseForge guardada. `java`: o
/// Java vem do portão, e não do jogo simulado.
async fn setup(java: bool) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let gate = NetGate::start().await;
    let mut state = case_state(dir.path(), &gate);
    if java {
        java_on_gate(&mut state, &gate);
    } else {
        simulate_game(&mut state, dir.path(), &gate);
    }
    state
        .settings
        .set_eula_accepted_at(Some("2026-12-25T12:00:00Z".into()))
        .unwrap();
    save_curseforge_key(&state);
    let pack = pack_with_mods(&state, dir.path(), 0);
    Setup {
        _dir: dir,
        gate,
        state: Arc::new(state),
        pack,
    }
}

impl Setup {
    /// Põe um único arquivo no pack.
    fn only_file(&self, path: &str, bytes: &[u8]) {
        let root = pack_root(&self.state, self.pack).unwrap();
        std::fs::write(root.join(path), bytes).unwrap();
        let mut entry = IndexEntry::new(path, &sha256(bytes));
        entry.metafile = path.ends_with(".pw.toml");
        let mut index = PackIndex::default();
        index.files.push(entry);
        std::fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
    }

    /// Um mod da CurseForge (os do Modrinth iriam direto ao download, no endereço real).
    fn curseforge_mod(&self) {
        let file = CurseForgeFile {
            name: "Mod da CurseForge".into(),
            project_id: 448_233,
            file_id: 6_000_001,
            filename: "mod-1.0.jar".into(),
            hash_format: HashFormat::Sha1,
            hash: "ab".repeat(20),
        };
        let metafile = Metafile::curseforge(&file, Side::Both).to_toml_string();
        self.only_file("mods/mod-curseforge.pw.toml", metafile.as_bytes());
    }

    /// O mesmo mod, com a CurseForge dizendo que o autor bloqueou o download por outros apps.
    fn blocked_mod(&self) {
        self.curseforge_mod();
        let data = json!({ "data": [{
                "id": 6_000_001,
                "gameId": 432,
                "modId": 448_233,
                "isAvailable": true,
                "displayName": "mod-1.0.jar",
                "fileName": "mod-1.0.jar",
                "releaseType": 1,
                "fileStatus": 4,
                "hashes": [{ "value": "ab".repeat(20), "algo": 1 }],
                "fileDate": "2026-09-19T11:47:57.347Z",
                "fileLength": 10,
                "downloadCount": 7,
                "downloadUrl": null,
                "gameVersions": ["1.20.1"],
                "dependencies": [],
                "fileFingerprint": 1,
        }] });
        self.gate
            .answer("POST", CURSEFORGE_FILES.1, Answer::json(&data));
        self.answer_project();
        // "Verificar o pack" procura o mesmo arquivo no Modrinth.
        self.gate
            .answer("POST", "/v2/version_files", Answer::json(&json!({})));
    }

    fn answer_project(&self) {
        let data = json!({ "data": [{
                "id": 448_233,
                "gameId": 432,
                "name": "Mod da CurseForge",
                "slug": "mod-da-curseforge",
                "links": { "websiteUrl": "https://www.curseforge.com/minecraft/mc-mods/mod" },
                "summary": "",
                "status": 4,
                "downloadCount": 1,
                "classId": 6,
                "authors": [],
                "allowModDistribution": false,
                "isAvailable": true,
        }] });
        self.gate.answer("POST", "/v1/mods", Answer::json(&data));
    }

    /// Um mod com o jar no portão. `side`: `both` ou `server`.
    fn gate_jar(&self, side: &str) {
        let metafile = format!(
            "name = \"Vale\"\nfilename = \"vale.jar\"\nside = \"{side}\"\n\n[download]\n\
             url = \"{}\"\nhash-format = \"sha256\"\nhash = \"{}\"\n",
            self.gate.url(JAR.1),
            "ab".repeat(32)
        );
        self.only_file("mods/vale.pw.toml", metafile.as_bytes());
    }

    /// Um mod guardado no pack: a busca tem o que procurar e a cópia não usa a rede.
    fn local_mod(&self) {
        self.only_file("mods/alfa.jar", &fabric_jar("alfa", &[]));
    }

    async fn uses_network<T: std::fmt::Debug + Send + 'static>(
        &self,
        route: (&str, &str),
        command: impl Future<Output = T> + Send + 'static,
    ) -> Result<(), Failure> {
        uses_network(&self.state.locks, &self.gate, self.pack, route, command).await
    }

    /// O comando para na lista dos downloads manuais.
    async fn waits_for_downloads<T: std::fmt::Debug + Send + 'static>(
        &self,
        command: impl Future<Output = T> + Send + 'static,
    ) -> Result<(), Failure> {
        let listed = async {
            while self.state.manual_downloads.list(self.pack).is_empty() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let wait = ("os downloads manuais".to_owned(), listed);
        waits_unlocked(&self.state.locks, &self.gate, self.pack, wait, command).await
    }

    fn test(
        &self,
        mode: TestMode,
        server_only: bool,
    ) -> impl Future<Output = Result<TestSessionSummary, AppError>> + Send + 'static {
        let (state, pack) = (Arc::clone(&self.state), self.pack);
        let request = TestRequest {
            mode,
            server_only,
            ignore_pack_errors: true,
            ..TestRequest::default()
        };
        let sink = TestSink {
            events: Arc::new(|_| ()),
            game_state: Arc::new(|_| ()),
        };
        Box::pin(async move { run_test(&state, pack, request, sink).await })
    }

    fn bisect(
        &self,
        symptom: Symptom,
        server: bool,
    ) -> impl Future<Output = Result<BisectView, AppError>> + Send + 'static {
        let (state, pack) = (Arc::clone(&self.state), self.pack);
        let request = BisectRequest {
            symptom,
            origin_crash: None,
            suspects: Vec::new(),
            server,
        };
        let sink = BisectSink {
            events: Arc::new(|_| ()),
            game_state: Arc::new(|_| ()),
        };
        let mode = RunMode::Start(request);
        async move { crate::bisect_session::run(&state, pack, mode, sink).await }
    }
}

async fn test_curseforge(mode: TestMode, server_only: bool) -> Result<(), Failure> {
    let setup = setup(false).await;
    setup.blocked_mod();
    // "Verificar o pack" faz a mesma consulta antes da cópia, seguida da consulta do projeto: a
    // dela é respondida, e a da cópia fica presa.
    let (files, projects) = (CURSEFORGE_FILES, ("POST", "/v1/mods"));
    setup.gate.hold(projects.0, projects.1);
    let copying = async {
        setup.gate.reached(projects.0, projects.1).await;
        setup.gate.hold(files.0, files.1);
        setup.answer_project();
        setup.gate.reached(files.0, files.1).await;
    };
    let what = "a consulta da cópia à CurseForge".to_owned();
    let command = setup.test(mode, server_only);
    let Setup {
        state, gate, pack, ..
    } = &setup;
    waits_unlocked(&state.locks, gate, *pack, (what, copying), command).await
}

async fn test_jar(mode: TestMode, side: &str, server_only: bool) -> Result<(), Failure> {
    let setup = setup(false).await;
    setup.gate_jar(side);
    let command = setup.test(mode, server_only);
    setup.uses_network(JAR, command).await
}

async fn test_manual(mode: TestMode, server_only: bool) -> Result<(), Failure> {
    let setup = setup(false).await;
    setup.blocked_mod();
    let command = setup.test(mode, server_only);
    setup.waits_for_downloads(command).await
}

pub(crate) async fn normal_curseforge() -> Result<(), Failure> {
    test_curseforge(TestMode::Normal, false).await
}

pub(crate) async fn normal_jar() -> Result<(), Failure> {
    test_jar(TestMode::Normal, "both", false).await
}

pub(crate) async fn normal_manual() -> Result<(), Failure> {
    test_manual(TestMode::Normal, false).await
}

pub(crate) async fn performance_curseforge() -> Result<(), Failure> {
    test_curseforge(TestMode::Performance, false).await
}

pub(crate) async fn performance_jar() -> Result<(), Failure> {
    test_jar(TestMode::Performance, "both", false).await
}

pub(crate) async fn performance_manual() -> Result<(), Failure> {
    test_manual(TestMode::Performance, false).await
}

pub(crate) async fn server_curseforge() -> Result<(), Failure> {
    test_curseforge(TestMode::Server, false).await
}

/// Um mod só do servidor: a cópia do jogo não o pede.
pub(crate) async fn server_jar() -> Result<(), Failure> {
    test_jar(TestMode::Server, "server", false).await
}

pub(crate) async fn server_manual() -> Result<(), Failure> {
    test_manual(TestMode::Server, false).await
}

pub(crate) async fn server_only_jar() -> Result<(), Failure> {
    test_jar(TestMode::Server, "server", true).await
}

pub(crate) async fn server_only_manual() -> Result<(), Failure> {
    test_manual(TestMode::Server, true).await
}

pub(crate) async fn server_install() -> Result<(), Failure> {
    let setup = setup(false).await;
    let command = setup.test(TestMode::Server, false);
    setup.uses_network(SERVER_VERSIONS, command).await
}

/// O Java é escolhido antes da cópia, do mesmo jeito em todos os modos.
pub(crate) async fn test_java() -> Result<(), Failure> {
    let setup = setup(true).await;
    let command = setup.test(TestMode::Normal, false);
    setup.uses_network(JAVA, command).await
}

/// A cópia do pack para a base da busca, a primeira coisa que ela faz: a mesma nos três
/// objetivos.
pub(crate) async fn bisect_curseforge() -> Result<(), Failure> {
    let setup = setup(false).await;
    setup.curseforge_mod();
    let command = setup.bisect(Symptom::CrashOnOpen, false);
    setup.uses_network(CURSEFORGE_FILES, command).await
}

pub(crate) async fn bisect_jar() -> Result<(), Failure> {
    let setup = setup(false).await;
    setup.gate_jar("both");
    let command = setup.bisect(Symptom::CrashOnOpen, false);
    setup.uses_network(JAR, command).await
}

pub(crate) async fn bisect_manual() -> Result<(), Failure> {
    let setup = setup(false).await;
    setup.blocked_mod();
    let command = setup.bisect(Symptom::CrashOnOpen, false);
    setup.waits_for_downloads(command).await
}

/// Com o servidor local, a base dele é copiada junto: um mod só do servidor baixa ali.
pub(crate) async fn bisect_server_jar() -> Result<(), Failure> {
    let setup = setup(false).await;
    setup.gate_jar("server");
    let command = setup.bisect(Symptom::CrashOnWorld, true);
    setup.uses_network(JAR, command).await
}

pub(crate) async fn bisect_server_install() -> Result<(), Failure> {
    let setup = setup(false).await;
    setup.local_mod();
    write_ready_world(&setup.state, setup.pack, "1.20.1");
    let command = setup.bisect(Symptom::CrashOnWorld, true);
    setup.uses_network(SERVER_VERSIONS, command).await
}

/// O mundo de teste vem de um servidor sem mods, instalado na hora.
pub(crate) async fn bisect_world() -> Result<(), Failure> {
    let setup = setup(false).await;
    setup.local_mod();
    let command = setup.bisect(Symptom::CrashOnWorld, false);
    setup.uses_network(SERVER_VERSIONS, command).await
}

pub(crate) async fn bisect_java() -> Result<(), Failure> {
    let setup = setup(true).await;
    setup.local_mod();
    let command = setup.bisect(Symptom::CrashOnOpen, false);
    setup.uses_network(JAVA, command).await
}

pub(crate) async fn delete_worlds() -> Result<(), Failure> {
    let setup = setup(false).await;
    let saves = InstanceDirs::for_pack(&setup.state.paths, setup.pack)
        .game_dir
        .join("saves");
    std::fs::create_dir_all(saves.join("Mundo")).unwrap();
    let command = {
        let (state, pack) = (Arc::clone(&setup.state), setup.pack);
        async move { crate::commands::test::delete_worlds_impl(&state, pack).await }
    };
    let removed = no_network(&setup.gate, setup.pack, command).await?;
    assert_eq!(removed.unwrap(), 1);
    Ok(())
}

mod tests {
    #[tokio::test]
    async fn normal_curseforge() {
        super::normal_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn normal_jar() {
        super::normal_jar().await.unwrap();
    }

    #[tokio::test]
    async fn normal_manual() {
        super::normal_manual().await.unwrap();
    }

    #[tokio::test]
    async fn performance_curseforge() {
        super::performance_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn performance_jar() {
        super::performance_jar().await.unwrap();
    }

    #[tokio::test]
    async fn performance_manual() {
        super::performance_manual().await.unwrap();
    }

    #[tokio::test]
    async fn server_curseforge() {
        super::server_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn server_jar() {
        super::server_jar().await.unwrap();
    }

    #[tokio::test]
    async fn server_manual() {
        super::server_manual().await.unwrap();
    }

    #[tokio::test]
    async fn server_only_jar() {
        super::server_only_jar().await.unwrap();
    }

    #[tokio::test]
    async fn server_only_manual() {
        super::server_only_manual().await.unwrap();
    }

    #[tokio::test]
    async fn server_install() {
        super::server_install().await.unwrap();
    }

    #[tokio::test]
    async fn test_java() {
        super::test_java().await.unwrap();
    }

    #[tokio::test]
    async fn bisect_curseforge() {
        super::bisect_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn bisect_jar() {
        super::bisect_jar().await.unwrap();
    }

    #[tokio::test]
    async fn bisect_manual() {
        super::bisect_manual().await.unwrap();
    }

    #[tokio::test]
    async fn bisect_server_jar() {
        super::bisect_server_jar().await.unwrap();
    }

    #[tokio::test]
    async fn bisect_server_install() {
        super::bisect_server_install().await.unwrap();
    }

    #[tokio::test]
    async fn bisect_world() {
        super::bisect_world().await.unwrap();
    }

    #[tokio::test]
    async fn bisect_java() {
        super::bisect_java().await.unwrap();
    }

    #[tokio::test]
    async fn delete_worlds() {
        super::delete_worlds().await.unwrap();
    }
}
