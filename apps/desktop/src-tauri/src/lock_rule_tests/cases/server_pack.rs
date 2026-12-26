//! O pacote para servidor: casos do pacote `pacote-de-servidor`.
//!
//! O pack de cada caso tem no máximo um mod: um da CurseForge ou um por link do portão.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use tempfile::TempDir;
use tokio::sync::Notify;
use warden_core::{CancellationToken, PackId};
use warden_export::{ServerPackOptions, ServerPackVariant};
use warden_instance::BOOTSTRAP;
use warden_packwiz::hash::hash_bytes;
use warden_packwiz::{CurseForgeFile, HashFormat, Loader, Metafile, PackManifest, Side};
use warden_packwiz_cli::RunContext;
use warden_versioning::publish::{PublishRequest, PublishTree};
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion};

use crate::commands::inventory::pack_root;
use crate::commands::server_pack::{
    STAGE_CHECK, ServerPackInfo, ServerPackRun, ServerPackRunRequest, analyze_impl, run,
};
use crate::error::AppError;
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::support::{case_state, pack_with_mods, packwiz, save_curseforge_key};
use crate::lock_rule_tests::templates::{Failure, to_the_end, uses_network, waits_without_lock};
use crate::operations::OperationKind;
use crate::operations::tests::channel_registry;
use crate::state::AppState;

const JAR: &[u8] = b"jar do mod";

/// Os instaladores do Fabric: o endereço do servidor do loader sai daqui.
const LOADER: (&str, &str) = ("GET", "/catalog/v2/versions/installer");
const CURSEFORGE_FILES: (&str, &str) = ("POST", "/v1/mods/files");
const CURSEFORGE_MODS: (&str, &str) = ("POST", "/v1/mods");
const LINK_JAR: (&str, &str) = ("GET", "/links/mod.jar");

struct Serving {
    dir: TempDir,
    gate: NetGate,
    state: AppState,
    pack: PackId,
}

impl Serving {
    /// Um pack com este mod (`None`: sem mods), o índice em dia e a chave da CurseForge no cofre.
    async fn with(metafile: impl FnOnce(&NetGate) -> Option<Metafile>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        let mut state = case_state(dir.path(), &gate);
        let installer = warden_http::parse_url(&gate.url("/installer/")).unwrap();
        let sessions = Arc::try_unwrap(state.tests).ok().unwrap();
        state.tests = Arc::new(sessions.with_installer_base(installer));
        save_curseforge_key(&state);
        let pack = pack_with_mods(&state, dir.path(), 0);
        let root = pack_root(&state, pack).unwrap();
        std::fs::write(root.join("pack.toml"), manifest("1.20.1", "1.0.0")).unwrap();
        if let Some(metafile) = metafile(&gate) {
            std::fs::write(root.join("mods/mod.pw.toml"), metafile.to_toml_string()).unwrap();
        }
        packwiz(&state)
            .refresh(&root, false, RunContext::new(&CancellationToken::new()))
            .await
            .unwrap();
        Self {
            dir,
            gate,
            state,
            pack,
        }
    }

    async fn with_curseforge_mod() -> Self {
        Self::with(|_| {
            Some(Metafile::curseforge(
                &CurseForgeFile {
                    name: "Mod da CurseForge".into(),
                    project_id: 100,
                    file_id: 200,
                    filename: "mod.jar".into(),
                    hash_format: HashFormat::Sha1,
                    hash: hash_bytes(HashFormat::Sha1, JAR),
                },
                Side::Both,
            ))
        })
        .await
    }

    async fn with_link_mod() -> Self {
        Self::with(|gate| {
            let hash = hash_bytes(HashFormat::Sha256, JAR);
            Some(Metafile::url("Mod por link", &gate.url(LINK_JAR.1), &hash).unwrap())
        })
        .await
    }

    /// Um pack sem mods com a versão 1.0.0 publicada em `dono/vale`.
    async fn published() -> Self {
        let case = Self::with(|_| None).await;
        let github = json!({ "owner": "dono", "name": "vale", "private": false });
        case.state
            .packs
            .set_extra(case.pack, "github", Some(github))
            .unwrap();
        let root = pack_root(&case.state, case.pack).unwrap();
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
            mark_final: true,
        })
        .unwrap();
        let tree: PublishTree = ["pack.toml", "index.toml"]
            .map(|path| (path.to_owned(), std::fs::read(root.join(path)).unwrap()))
            .into();
        let prepared = repo
            .prepare_publication(&PublishRequest {
                version: "1.0.0",
                tree: &tree,
                notes: "",
                pack_name: "Vale",
                identity: &identity,
                when,
            })
            .unwrap();
        repo.record_publication(&prepared).unwrap();
        case
    }

    fn answer(&self, (method, path): (&str, &str), answer: Answer) {
        self.gate.answer(method, path, answer);
    }

    fn answer_loader(&self) {
        self.answer(LOADER, installers());
    }

    fn destination(&self) -> PathBuf {
        self.dir.path().join("servidor.zip")
    }

    fn analyze(
        self,
    ) -> (
        Held,
        impl Future<Output = Result<ServerPackInfo, AppError>> + Send + 'static,
    ) {
        let (held, state, pack) = self.split();
        (held, async move { analyze_impl(&state, pack).await })
    }

    fn generate(
        self,
        variant: ServerPackVariant,
        validate: bool,
    ) -> (
        Held,
        impl Future<Output = Result<ServerPackRun, AppError>> + Send + 'static,
    ) {
        let destination = self.destination();
        let (held, state, pack) = self.split();
        let command = async move {
            let request = ServerPackRunRequest {
                options: ServerPackOptions {
                    variant,
                    memory_mb: 2048,
                    confirm_third_party: true,
                },
                validate,
            };
            let kind = OperationKind::new("export.serverPack");
            let operation = state.operations.start(kind, Some(pack), true);
            let cli = packwiz(&state);
            // Na pilha, o futuro da geração inteira passa do limite do `clippy::large_futures`.
            let result =
                Box::pin(run(&state, pack, &destination, &request, &cli, &operation)).await;
            operation.finish(result)
        };
        (held, command)
    }

    fn split(self) -> (Held, Arc<AppState>, PackId) {
        let state = Arc::new(self.state);
        let held = Held {
            _dir: self.dir,
            gate: self.gate,
            state: Arc::clone(&state),
            pack: self.pack,
        };
        (held, state, self.pack)
    }
}

/// O que precisa viver enquanto o comando roda.
struct Held {
    _dir: TempDir,
    gate: NetGate,
    state: Arc<AppState>,
    pack: PackId,
}

impl Held {
    /// Molde A, com esta rota presa.
    async fn on<T: std::fmt::Debug + Send + 'static>(
        &self,
        route: (&str, &str),
        command: impl Future<Output = T> + Send + 'static,
    ) -> Result<(), Failure> {
        uses_network(&self.state.locks, &self.gate, self.pack, route, command).await
    }
}

fn installers() -> Answer {
    Answer::json(&json!([{ "version": "1.0.1", "stable": true }]))
}

fn manifest(minecraft: &str, version: &str) -> String {
    let mut manifest = PackManifest::new("Vale", minecraft);
    version.clone_into(&mut manifest.version);
    manifest.set_loader_version(Loader::Fabric, "0.16.10");
    manifest.to_toml_string()
}

/// Abrir a tela confere quais mods vão pedir o download manual.
pub(crate) async fn server_pack_analyze_curseforge() -> Result<(), Failure> {
    let (held, command) = Serving::with_curseforge_mod().await.analyze();
    held.on(CURSEFORGE_FILES, command).await
}

pub(crate) async fn server_pack_run_loader() -> Result<(), Failure> {
    let case = Serving::with_link_mod().await;
    let (held, command) = case.generate(ServerPackVariant::Embedded, false);
    held.on(LOADER, command).await
}

/// Pelo link: o bootstrap do packwiz-installer.
pub(crate) async fn server_pack_run_installer() -> Result<(), Failure> {
    let case = Serving::published().await;
    case.answer_loader();
    let (held, command) = case.generate(ServerPackVariant::Link, false);
    let jar = format!("/installer/{}", BOOTSTRAP.file_name);
    held.on(("GET", &jar), command).await
}

pub(crate) async fn server_pack_run_curseforge() -> Result<(), Failure> {
    let case = Serving::with_curseforge_mod().await;
    case.answer_loader();
    let (held, command) = case.generate(ServerPackVariant::Embedded, false);
    held.on(CURSEFORGE_FILES, command).await
}

pub(crate) async fn server_pack_run_jar() -> Result<(), Failure> {
    let case = Serving::with_link_mod().await;
    case.answer_loader();
    let (held, command) = case.generate(ServerPackVariant::Embedded, false);
    held.on(LINK_JAR, command).await
}

/// O autor não deixa outros apps baixarem o mod: a lista aparece e ninguém traz o arquivo.
pub(crate) async fn server_pack_run_manual_download() -> Result<(), Failure> {
    let case = Serving::with_curseforge_mod().await;
    case.answer_loader();
    case.answer(
        CURSEFORGE_FILES,
        Answer::json(&json!({"data": [{
            "id": 200, "modId": 100, "fileName": "mod.jar", "downloadUrl": null,
            "fileLength": JAR.len(), "hashes": []
        }]})),
    );
    case.answer(
        CURSEFORGE_MODS,
        Answer::json(&json!({"data": [{"id": 100, "allowModDistribution": false}]})),
    );
    let listed = Arc::new(Notify::new());
    let shown = Arc::clone(&listed);
    let notify = Arc::new(move |_| shown.notify_one());
    case.state.manual_downloads.connect(notify, None);
    let (held, command) = case.generate(ServerPackVariant::Embedded, false);
    let (locks, what) = (&held.state.locks, "o download manual");
    waits_without_lock(locks, held.pack, what, listed.notified(), command).await
}

/// A validação espera o servidor que já está aberto, que aqui nunca fecha.
pub(crate) async fn server_pack_run_validation() -> Result<(), Failure> {
    let mut case = Serving::with(|_| None).await;
    case.answer_loader();
    let accepted = Some("2026-10-13T12:00:00Z".into());
    case.state.settings.set_eula_accepted_at(accepted).unwrap();
    let (registry, mut notices) = channel_registry();
    case.state.operations = registry;
    let kind = OperationKind::new("teste.servidor");
    let other = case.state.operations.start(kind, None, true);
    let servers = &case.state.servers;
    let _open = servers.begin(PackId::new(), &other).await.unwrap();
    let (held, command) = case.generate(ServerPackVariant::Embedded, true);
    let validating = async {
        while notices
            .recv()
            .await
            .unwrap()
            .stage
            .is_none_or(|stage| stage.id != STAGE_CHECK)
        {}
    };
    let (locks, what) = (&held.state.locks, "a validação");
    waits_without_lock(locks, held.pack, what, validating, command).await
}

/// O pack muda de Minecraft enquanto o Fabric responde: o pacote sai com o que foi copiado, no
/// zip e nos scripts.
pub(crate) async fn server_pack_run_to_the_end() -> Result<(), Failure> {
    let case = Serving::with_link_mod().await;
    let edited = pack_root(&case.state, case.pack).unwrap().join("pack.toml");
    case.gate.answer_with(LOADER.0, LOADER.1, move |_| {
        std::fs::write(&edited, manifest("1.21.1", "2.0.0")).unwrap();
        installers()
    });
    case.answer(LINK_JAR, Answer::bytes(JAR));
    let (held, command) = case.generate(ServerPackVariant::Embedded, false);
    let result = to_the_end(&held.gate, held.pack, command)
        .await?
        .unwrap()
        .result;
    assert_eq!(result.mods, 1);
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&result.path).unwrap()).unwrap();
    let script = std::io::read_to_string(zip.by_name("start.sh").unwrap()).unwrap();
    for copied in [
        "Servidor do pack Vale 1.0.0,",
        "Minecraft 1.20.1 com Fabric 0.16.10; precisa do Java 17",
        "/v2/versions/loader/1.20.1/0.16.10/1.0.1/server/jar",
    ] {
        assert!(script.contains(copied), "falta {copied:?} em:\n{script}");
    }
    Ok(())
}

mod tests {
    use super::Serving;

    #[tokio::test]
    async fn server_pack_analyze_curseforge() {
        super::server_pack_analyze_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn server_pack_run_loader() {
        super::server_pack_run_loader().await.unwrap();
    }

    #[tokio::test]
    async fn server_pack_run_installer() {
        super::server_pack_run_installer().await.unwrap();
    }

    #[tokio::test]
    async fn server_pack_run_curseforge() {
        super::server_pack_run_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn server_pack_run_jar() {
        super::server_pack_run_jar().await.unwrap();
    }

    #[tokio::test]
    async fn server_pack_run_manual_download() {
        super::server_pack_run_manual_download().await.unwrap();
    }

    #[tokio::test]
    async fn server_pack_run_validation() {
        super::server_pack_run_validation().await.unwrap();
    }

    #[tokio::test]
    async fn server_pack_run_to_the_end() {
        super::server_pack_run_to_the_end().await.unwrap();
    }

    /// As duas leituras da tela: o pack de agora e a última versão publicada.
    #[tokio::test]
    async fn a_analise_separa_o_pack_de_agora_da_versao_publicada() {
        let case = Serving::published().await;
        let root = crate::commands::inventory::pack_root(&case.state, case.pack).unwrap();
        let next = super::manifest("1.21.1", "1.1.0");
        std::fs::write(root.join("pack.toml"), next).unwrap();
        let (held, command) = case.analyze();
        let info = crate::lock_rule_tests::templates::no_network(&held.gate, held.pack, command)
            .await
            .unwrap()
            .unwrap();
        let published = info.published.unwrap();
        assert_eq!(info.current.minecraft, "1.21.1");
        assert_eq!(published.version, "1.0.0");
        assert_eq!(published.analysis.minecraft, "1.20.1");
        assert!(published.link.ends_with("/dono/vale/main/pack.toml"));
        assert_eq!(info.link_unavailable, None);
    }
}
