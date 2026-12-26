//! Mods iniciais e link colado da CurseForge: casos do pacote `mods-iniciais-e-link`.
//!
//! O detector não vê os pedidos do packwiz, que é outro processo: no link, quem prova é a trava,
//! com o packwiz preso no portão.

use std::sync::Arc;

use serde_json::{Value, json};
use tempfile::TempDir;
use warden_core::PackId;
use warden_project::add::link_curseforge::LinkTarget;
use warden_project::initial_mods::InitialModsRequest;
use warden_project::player_tools;

use crate::commands::add_curseforge::{import_impl, resolve_impl};
use crate::commands::initial_mods::apply_impl;
use crate::commands::inventory::pack_root;
use crate::error::AppError;
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::support::{packwiz, save_curseforge_key};
use crate::lock_rule_tests::templates::{Failure, to_the_end, uses_network};
use crate::state::AppState;

/// O primeiro pedido do plano: os projetos escolhidos.
const PROJECTS: (&str, &str) = ("GET", "/v2/projects");
/// O último pedido do plano: as versões do Crash Assistant que servem para o pack.
const PROJECT_VERSIONS: (&str, &str) = ("GET", "/v2/project/ix1qq8Ux/version");
/// O pedido da gravação: as versões do plano. Num pack sem mods, o plano não o faz.
const VERSIONS: (&str, &str) = ("GET", "/v2/versions");
/// O arquivo que os mods iniciais criam.
const NEW: &str = "mods/crash-assistant.pw.toml";

/// A busca pelo slug: o primeiro pedido do packwiz com um link de arquivo, e o do Warden com um
/// link de projeto.
const SEARCH: (&str, &str) = ("GET", "/v1/mods/search");
/// Os pedidos do packwiz com os IDs do projeto e do arquivo.
const CF_PROJECT: (&str, &str) = ("GET", "/v1/mods/238222");
const CF_FILE: (&str, &str) = ("GET", "/v1/mods/238222/files/4712345");
const PROJECT_LINK: &str = "https://www.curseforge.com/minecraft/mc-mods/jei";

type Setup = (TempDir, NetGate, Arc<AppState>, PackId);

/// Um pack sem mods, recém-criado: com o `project.toml` que os mods iniciais completam.
async fn new_pack() -> Setup {
    let setup = super::setup(0).await;
    let (_, _, state, pack) = &setup;
    let file = pack_root(state, *pack)
        .unwrap()
        .join(player_tools::PROJECT_FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, format!("schemaVersion = 1\nid = \"{pack}\"\n")).unwrap();
    setup
}

/// Um pack com um mod e a chave da CurseForge guardada.
async fn with_key() -> Setup {
    let setup = super::setup(1).await;
    save_curseforge_key(&setup.2);
    setup
}

fn answer(gate: &NetGate, (method, path): (&str, &str), body: &Value) {
    gate.answer(method, path, Answer::json(body));
}

/// O Crash Assistant, com os campos que o cliente exige.
fn projects() -> Value {
    let mut project: Value = serde_json::from_str(include_str!(
        "../../../../../../crates/warden-modrinth/tests/fixtures/http/2026-10-04-project-sodium.json"
    ))
    .unwrap();
    project["id"] = json!("ix1qq8Ux");
    project["slug"] = json!("crash-assistant");
    project["title"] = json!("Crash Assistant");
    json!([project])
}

/// A versão única dele, sem dependências.
fn versions() -> Value {
    json!([{
        "id": "VCRASH00", "project_id": "ix1qq8Ux", "name": "1.11.12",
        "version_number": "1.11.12", "version_type": "release", "game_versions": ["1.20.1"],
        "loaders": ["fabric"], "date_published": "2026-03-01T00:00:00Z", "changelog": "",
        "files": [{
            "hashes": { "sha1": "1".repeat(40), "sha512": "cd".repeat(64) },
            "url": "https://cdn.modrinth.com/data/ix1qq8Ux/crash-assistant.jar",
            "filename": "crash-assistant.jar", "primary": true, "size": 10
        }],
        "dependencies": []
    }])
}

/// Todas as respostas do plano e da gravação. `on_plan` roda quando o plano pede as versões.
fn answer_all(gate: &NetGate, on_plan: impl Fn() + Send + Sync + 'static) {
    answer(gate, PROJECTS, &projects());
    gate.answer_with(PROJECT_VERSIONS.0, PROJECT_VERSIONS.1, move |_| {
        on_plan();
        Answer::json(&versions())
    });
    answer(gate, VERSIONS, &versions());
}

fn request() -> InitialModsRequest {
    InitialModsRequest {
        tools: vec!["crash-assistant".into()],
        kit: None,
    }
}

/// O último pedido do plano: a trava solta só no primeiro não basta.
pub(crate) async fn plan() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = new_pack().await;
    packwiz(&state);
    answer(&gate, PROJECTS, &projects());
    let command = {
        let state = Arc::clone(&state);
        async move { apply_impl(&state, pack, &request()).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECT_VERSIONS, command).await
}

pub(crate) async fn versions_to_write() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = new_pack().await;
    packwiz(&state);
    answer(&gate, PROJECTS, &projects());
    answer(&gate, PROJECT_VERSIONS, &versions());
    let command = {
        let state = Arc::clone(&state);
        async move { apply_impl(&state, pack, &request()).await }
    };
    uses_network(&state.locks, &gate, pack, VERSIONS, command).await
}

/// As duas gravações até o disco, sem nenhum pedido com a escrita na mão.
pub(crate) async fn apply_to_the_end() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = new_pack().await;
    packwiz(&state);
    answer_all(&gate, || {});
    let command = {
        let state = Arc::clone(&state);
        async move { apply_impl(&state, pack, &request()).await }
    };
    let result = to_the_end(&gate, pack, command).await?.unwrap();
    assert_eq!(result.added[0].path, NEW);
    assert!(result.crash_assistant_config);
    assert_eq!(result.player_tools, ["crash-assistant"]);
    let root = pack_root(&state, pack).unwrap();
    assert!(root.join(NEW).is_file());
    assert!(root.join(player_tools::CRASH_ASSISTANT_CONFIG).is_file());
    assert_eq!(player_tools::read(&root).unwrap()[0].path, NEW);
    Ok(())
}

fn resolve(
    state: &Arc<AppState>,
    pack: PackId,
    url: String,
) -> impl Future<Output = Result<LinkTarget, AppError>> + Send + 'static {
    let state = Arc::clone(state);
    async move { resolve_impl(&state, pack, &url).await }
}

fn import(
    state: &Arc<AppState>,
    pack: PackId,
) -> impl Future<Output = Result<LinkTarget, AppError>> + Send + 'static {
    let state = Arc::clone(state);
    async move { import_impl(&state, pack, "238222", "4712345").await }
}

pub(crate) async fn resolve_project_link() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = with_key().await;
    let command = resolve(&state, pack, PROJECT_LINK.into());
    uses_network(&state.locks, &gate, pack, SEARCH, command).await
}

pub(crate) async fn resolve_file_link() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = with_key().await;
    packwiz(&state);
    let command = resolve(&state, pack, format!("{PROJECT_LINK}/files/4712345"));
    uses_network(&state.locks, &gate, pack, SEARCH, command).await
}

pub(crate) async fn import_link() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = with_key().await;
    packwiz(&state);
    uses_network(&state.locks, &gate, pack, CF_PROJECT, import(&state, pack)).await
}

mod tests {
    use std::pin::Pin;
    use std::time::Duration;

    use warden_packwiz::{Loader, PackManifest};
    use warden_project::ProjectErrorCode;

    use super::*;

    /// Só para o teste não ficar preso com o defeito.
    const LIMIT: Duration = Duration::from_secs(20);

    /// O Minecraft mudou depois do plano: as versões escolhidas são do antigo. Nada é gravado, nem
    /// a primeira das duas transações.
    #[tokio::test]
    async fn pack_que_muda_durante_o_plano_dos_mods_iniciais_recusa_sem_gravar() {
        let (_dir, gate, state, pack) = new_pack().await;
        let root = pack_root(&state, pack).unwrap();
        let mut manifest = PackManifest::new("Vale", "1.21.1");
        manifest.set_loader_version(Loader::Fabric, "0.16.10");
        let changed = manifest.to_toml_string();
        answer_all(&gate, {
            let (file, changed) = (root.join("pack.toml"), changed.clone());
            move || std::fs::write(&file, &changed).unwrap()
        });
        let project = std::fs::read_to_string(root.join(player_tools::PROJECT_FILE)).unwrap();
        let error = apply_impl(&state, pack, &request())
            .await
            .expect_err("gravou o plano do Minecraft antigo");
        assert_eq!(
            error.code,
            AppError::new(ProjectErrorCode::PackChangedMeanwhile).code
        );
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        assert_eq!(read("pack.toml"), changed);
        assert!(!root.join(NEW).exists());
        assert!(!root.join(player_tools::CRASH_ASSISTANT_CONFIG).exists());
        assert_eq!(read(player_tools::PROJECT_FILE), project);
    }

    /// A cópia do pack vale até o packwiz terminar, sem a trava, e some no fim.
    #[tokio::test]
    async fn importar_o_link_termina_sem_a_trava_e_apaga_a_copia() {
        let (_dir, gate, state, pack) = with_key().await;
        let project = json!({
            "id": 238_222, "gameId": 432, "name": "Just Enough Items", "slug": "jei",
            "links": { "websiteUrl": PROJECT_LINK }, "summary": "", "status": 4,
            "downloadCount": 1, "classId": 6, "primaryCategoryId": 423,
            "authors": [{ "id": 1, "name": "mezz" }], "latestFilesIndexes": [],
            "dateCreated": "2020-01-01T00:00:00Z", "dateModified": "2026-10-01T00:00:00Z",
            "allowModDistribution": true, "isAvailable": true
        });
        let file = json!({
            "id": 4_712_345, "gameId": 432, "modId": 238_222, "isAvailable": true,
            "displayName": "jei.jar", "fileName": "jei.jar", "releaseType": 1, "fileStatus": 4,
            "hashes": [{ "value": "1".repeat(40), "algo": 1 }],
            "fileDate": "2026-09-19T11:47:57.347Z", "fileLength": 10, "downloadCount": 1,
            "downloadUrl": "https://edge.forgecdn.net/files/4712/345/jei.jar",
            "gameVersions": ["1.20.1", "Fabric"], "dependencies": [], "isServerPack": false,
            "fileFingerprint": 1
        });
        answer(&gate, CF_PROJECT, &json!({ "data": project }));
        answer(&gate, CF_FILE, &json!({ "data": file }));
        let target = to_the_end(&gate, pack, import(&state, pack))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(target.project_id, "238222");
        assert_eq!(target.file_id.as_deref(), Some("4712345"));
        let operation = state.operations.list()[0].id;
        assert!(!state.paths.staging_dir(operation).exists());
    }

    /// Fechar a tela enquanto outra operação grava no pack não espera a vez.
    #[tokio::test]
    async fn cancelar_o_link_que_espera_o_pack_termina_na_hora() {
        for file_link in [true, false] {
            let (_dir, _gate, state, pack) = with_key().await;
            let writing = state.locks.write(pack).await;
            let url = format!("{PROJECT_LINK}/files/4712345");
            let mut command: Pin<Box<dyn Future<Output = _>>> = if file_link {
                Box::pin(resolve(&state, pack, url))
            } else {
                Box::pin(import(&state, pack))
            };
            // Uma volta só: o comando para no pedido da trava.
            tokio::select! {
                biased;
                ended = &mut command => panic!("não esperou a escrita: {ended:?}"),
                () = std::future::ready(()) => {}
            }
            let operation = state.operations.list()[0].id;
            state.operations.cancel(operation).unwrap();
            let ended = tokio::time::timeout(LIMIT, command).await;
            let error = ended.expect("continuou na fila").unwrap_err();
            assert!(error.is_cancelled(), "{error:?}");
            drop(writing);
        }
    }

    #[tokio::test]
    async fn os_mods_iniciais_soltam_o_pack_durante_o_plano() {
        super::plan().await.unwrap();
    }

    #[tokio::test]
    async fn os_mods_iniciais_soltam_o_pack_durante_as_versoes() {
        super::versions_to_write().await.unwrap();
    }

    #[tokio::test]
    async fn os_mods_iniciais_gravam_sem_rede() {
        super::apply_to_the_end().await.unwrap();
    }

    #[tokio::test]
    async fn o_link_de_projeto_nao_prende_o_pack() {
        super::resolve_project_link().await.unwrap();
    }

    #[tokio::test]
    async fn o_link_de_arquivo_solta_o_pack_durante_o_packwiz() {
        super::resolve_file_link().await.unwrap();
    }

    #[tokio::test]
    async fn importar_o_link_solta_o_pack_durante_o_packwiz() {
        super::import_link().await.unwrap();
    }
}
