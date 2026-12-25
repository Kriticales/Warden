//! Exportações para `.mrpack`, zip da CurseForge e Prism: casos do pacote `exportacoes-e-prism`.
//!
//! O pack de cada caso tem um mod só: um da CurseForge, que o `.mrpack` e o Prism conferem nas
//! lojas, ou um por link, que o packwiz baixa do portão para embutir no arquivo.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use tempfile::TempDir;
use warden_core::{CancellationToken, PackId};
use warden_export::{
    ExportSource, FormatAnalysis, FormatChoices, FormatExportResult, LauncherFormat, PrismAnalysis,
    PrismOptions, PrismResult,
};
use warden_packwiz::hash::hash_bytes;
use warden_packwiz::{CurseForgeFile, HashFormat, Loader, Metafile, PackManifest, Side};
use warden_packwiz_cli::RunContext;

use super::setup;
use crate::commands::inventory::pack_root;
use crate::commands::{export_formats, prism};
use crate::error::AppError;
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::support::{packwiz, save_curseforge_key};
use crate::lock_rule_tests::templates::{Failure, to_the_end, uses_network};
use crate::state::AppState;

const JAR: &[u8] = b"jar do mod";

const CURSEFORGE_FILES: (&str, &str) = ("POST", "/v1/mods/files");
const CURSEFORGE_MODS: (&str, &str) = ("POST", "/v1/mods");
const MODRINTH_FILES: (&str, &str) = ("POST", "/v2/version_files");
/// O arquivo 200 na CDN da CurseForge, com o portão no lugar dela.
const CURSEFORGE_JAR: (&str, &str) = ("GET", "/v1/files/0/200/mod.jar");
const LINK_JAR: (&str, &str) = ("GET", "/links/mod.jar");

struct Exporting {
    dir: TempDir,
    gate: NetGate,
    state: Arc<AppState>,
    pack: PackId,
}

impl Exporting {
    /// Um pack com este mod, o índice em dia e a chave da CurseForge no cofre.
    async fn with(metafile: impl FnOnce(&NetGate) -> Metafile) -> Self {
        let (dir, gate, state, pack) = setup(0).await;
        save_curseforge_key(&state);
        let root = pack_root(&state, pack).unwrap();
        let mut manifest = PackManifest::new("Vale", "1.20.1");
        manifest.version = "1.0.0".into();
        manifest.set_loader_version(Loader::Fabric, "0.16.10");
        std::fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
        std::fs::write(
            root.join("mods/mod.pw.toml"),
            metafile(&gate).to_toml_string(),
        )
        .unwrap();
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
            Metafile::curseforge(
                &CurseForgeFile {
                    name: "Mod da CurseForge".into(),
                    project_id: 100,
                    file_id: 200,
                    filename: "mod.jar".into(),
                    hash_format: HashFormat::Sha1,
                    hash: hash_bytes(HashFormat::Sha1, JAR),
                },
                Side::Both,
            )
        })
        .await
    }

    async fn with_link_mod() -> Self {
        Self::with(|gate| {
            let hash = hash_bytes(HashFormat::Sha256, JAR);
            Metafile::url("Mod por link", &gate.url(LINK_JAR.1), &hash).unwrap()
        })
        .await
    }

    fn answer(&self, (method, path): (&str, &str), answer: Answer) {
        self.gate.answer(method, path, answer);
    }

    /// A CurseForge conhece o arquivo; com `blocked`, o autor não deixa outros apps baixarem.
    fn answer_curseforge(&self, blocked: bool) {
        let url = (!blocked).then_some("https://edge.forgecdn.net/files/0/200/mod.jar");
        self.answer(
            CURSEFORGE_FILES,
            Answer::json(&json!({"data": [{
                "id": 200, "modId": 100, "fileName": "mod.jar", "downloadUrl": url,
                "fileLength": JAR.len(), "hashes": []
            }]})),
        );
        self.answer(
            CURSEFORGE_MODS,
            Answer::json(&json!({"data": [{"id": 100, "allowModDistribution": !blocked}]})),
        );
    }

    fn destination(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn format_analyze(
        &self,
    ) -> impl Future<Output = Result<FormatAnalysis, AppError>> + Send + 'static {
        let (state, pack) = (Arc::clone(&self.state), self.pack);
        async move {
            let source = ExportSource::Current;
            export_formats::analyze_impl(&state, pack, &source, LauncherFormat::Mrpack).await
        }
    }

    fn format_run(
        &self,
        format: LauncherFormat,
    ) -> impl Future<Output = Result<FormatExportResult, AppError>> + Send + 'static {
        let (state, pack) = (Arc::clone(&self.state), self.pack);
        let destination = self.destination(&format!("vale.{}", format.extension()));
        async move {
            let choices = FormatChoices {
                confirm_embed: true,
                ..FormatChoices::default()
            };
            Box::pin(export_formats::run_impl(
                &state,
                pack,
                &ExportSource::Current,
                format,
                &choices,
                &destination,
            ))
            .await
        }
    }

    fn prism_analyze(
        &self,
    ) -> impl Future<Output = Result<PrismAnalysis, AppError>> + Send + 'static {
        let (state, pack) = (Arc::clone(&self.state), self.pack);
        async move { prism::analyze_impl(&state, pack, &ExportSource::Current).await }
    }

    fn prism_run(&self) -> impl Future<Output = Result<PrismResult, AppError>> + Send + 'static {
        let (state, pack) = (Arc::clone(&self.state), self.pack);
        let destination = self.destination("vale-prism.mrpack");
        async move {
            Box::pin(prism::run_impl(
                &state,
                pack,
                &ExportSource::Current,
                &PrismOptions::default(),
                &destination,
            ))
            .await
        }
    }

    /// Molde A, com esta rota presa.
    async fn held<T: std::fmt::Debug + Send + 'static>(
        &self,
        route: (&str, &str),
        command: impl Future<Output = T> + Send + 'static,
    ) -> Result<(), Failure> {
        uses_network(&self.state.locks, &self.gate, self.pack, route, command).await
    }
}

/// O `.mrpack` procura primeiro o mesmo arquivo no Modrinth.
pub(crate) async fn export_format_analyze_modrinth() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    case.held(MODRINTH_FILES, case.format_analyze()).await
}

pub(crate) async fn export_format_analyze_curseforge() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    case.answer(MODRINTH_FILES, Answer::json(&json!({})));
    case.held(CURSEFORGE_FILES, case.format_analyze()).await
}

pub(crate) async fn export_format_run_modrinth() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    let command = case.format_run(LauncherFormat::Mrpack);
    case.held(MODRINTH_FILES, command).await
}

pub(crate) async fn export_format_run_curseforge() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    case.answer(MODRINTH_FILES, Answer::json(&json!({})));
    let command = case.format_run(LauncherFormat::Mrpack);
    case.held(CURSEFORGE_FILES, command).await
}

/// `packwiz modrinth export` baixa o jar que vai embutido.
pub(crate) async fn export_format_run_mrpack_jar() -> Result<(), Failure> {
    let case = Exporting::with_link_mod().await;
    let command = case.format_run(LauncherFormat::Mrpack);
    case.held(LINK_JAR, command).await
}

/// `packwiz curseforge export` baixa o jar que vai embutido.
pub(crate) async fn export_format_run_zip_jar() -> Result<(), Failure> {
    let case = Exporting::with_link_mod().await;
    let command = case.format_run(LauncherFormat::Curseforge);
    case.held(LINK_JAR, command).await
}

pub(crate) async fn export_format_run_to_the_end() -> Result<(), Failure> {
    for format in [LauncherFormat::Mrpack, LauncherFormat::Curseforge] {
        let case = Exporting::with_link_mod().await;
        case.answer(LINK_JAR, Answer::bytes(JAR));
        let command = case.format_run(format);
        let result = to_the_end(&case.gate, case.pack, command).await?.unwrap();
        assert_eq!(result.validation.embedded_jars, ["overrides/mods/mod.jar"]);
        assert!(result.path.is_file());
    }
    Ok(())
}

pub(crate) async fn prism_analyze_curseforge() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    case.held(CURSEFORGE_FILES, case.prism_analyze()).await
}

/// Com o mod bloqueado, a análise procura a troca no Modrinth.
pub(crate) async fn prism_analyze_modrinth() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    case.answer_curseforge(true);
    case.held(MODRINTH_FILES, case.prism_analyze()).await
}

pub(crate) async fn prism_run_curseforge() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    case.held(CURSEFORGE_FILES, case.prism_run()).await
}

pub(crate) async fn prism_run_modrinth() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    case.answer_curseforge(true);
    case.held(MODRINTH_FILES, case.prism_run()).await
}

pub(crate) async fn prism_run_jar() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    case.answer_curseforge(false);
    case.held(CURSEFORGE_JAR, case.prism_run()).await
}

pub(crate) async fn prism_run_to_the_end() -> Result<(), Failure> {
    let case = Exporting::with_curseforge_mod().await;
    case.answer_curseforge(false);
    case.answer(CURSEFORGE_JAR, Answer::bytes(JAR));
    let result = to_the_end(&case.gate, case.pack, case.prism_run())
        .await?
        .unwrap();
    assert_eq!((result.files, result.overrides), (1, 0));
    assert!(result.path.is_file());
    Ok(())
}

mod tests {
    #[tokio::test]
    async fn export_format_analyze_modrinth() {
        super::export_format_analyze_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn export_format_analyze_curseforge() {
        super::export_format_analyze_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn export_format_run_modrinth() {
        super::export_format_run_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn export_format_run_curseforge() {
        super::export_format_run_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn export_format_run_mrpack_jar() {
        super::export_format_run_mrpack_jar().await.unwrap();
    }

    #[tokio::test]
    async fn export_format_run_zip_jar() {
        super::export_format_run_zip_jar().await.unwrap();
    }

    #[tokio::test]
    async fn export_format_run_to_the_end() {
        super::export_format_run_to_the_end().await.unwrap();
    }

    #[tokio::test]
    async fn prism_analyze_curseforge() {
        super::prism_analyze_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn prism_analyze_modrinth() {
        super::prism_analyze_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn prism_run_curseforge() {
        super::prism_run_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn prism_run_modrinth() {
        super::prism_run_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn prism_run_jar() {
        super::prism_run_jar().await.unwrap();
    }

    #[tokio::test]
    async fn prism_run_to_the_end() {
        super::prism_run_to_the_end().await.unwrap();
    }
}
