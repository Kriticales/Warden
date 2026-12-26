//! Adicionar mods, pela tela e pela proposta da IA: casos do pacote `adicionar-mods`.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use warden_ai::proposals::{ProposalKind, ProposalSource};
use warden_ai::tools::ToolSource as _;
use warden_core::{CancellationToken, PackId};
use warden_packwiz::Metafile;
use warden_project::add::plan::AddPlanRequest;
use warden_project::add::{AddApplyRequest, AddChoice, ApplyItem};
use warden_project::search::SourceId;
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo};

use super::{CONVERSATION, PROPOSAL, save_proposal, setup};
use crate::ai_tools::PackTools;
use crate::ai_tools::proposals::{apply, review};
use crate::commands::add::{apply_impl, plan_impl};
use crate::commands::inventory::pack_root;
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::support::packwiz;
use crate::lock_rule_tests::templates::{Failure, to_the_end, uses_network};
use crate::state::AppState;

/// O primeiro pedido de Adicionar: os projetos escolhidos.
const PROJECTS: (&str, &str) = ("GET", "/v2/projects");
/// O segundo pedido do plano: as versões do projeto que servem para o pack.
const PROJECT_VERSIONS: (&str, &str) = ("GET", "/v2/project/NOVO0000/version");
/// O segundo pedido da gravação: as versões confirmadas.
const VERSIONS: (&str, &str) = ("GET", "/v2/versions");
/// O arquivo que o Adicionar cria.
const NEW: &str = "mods/mod-novo.pw.toml";

fn add_mod() -> ProposalKind {
    ProposalKind::AddMod {
        source: ProposalSource::Modrinth,
        project_id: "NOVO0000".into(),
    }
}

/// O projeto novo, com os campos que o cliente exige.
fn projects() -> Value {
    let mut project: Value = serde_json::from_str(include_str!(
        "../../../../../../crates/warden-modrinth/tests/fixtures/http/2026-10-04-project-sodium.json"
    ))
    .unwrap();
    project["id"] = json!("NOVO0000");
    project["slug"] = json!("mod-novo");
    project["title"] = json!("Mod Novo");
    json!([project])
}

/// A versão única do projeto novo, sem dependências.
fn versions() -> Value {
    json!([{
        "id": "VNOVO000", "project_id": "NOVO0000", "name": "1.0", "version_number": "1.0",
        "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
        "date_published": "2026-03-01T00:00:00Z", "changelog": "",
        "files": [{
            "hashes": { "sha1": "1".repeat(40), "sha512": "cd".repeat(64) },
            "url": "https://cdn.modrinth.com/data/NOVO0000/mod-novo.jar",
            "filename": "mod-novo.jar", "primary": true, "size": 10
        }],
        "dependencies": []
    }])
}

fn answer(gate: &NetGate, (method, path): (&str, &str), body: &Value) {
    gate.answer(method, path, Answer::json(body));
}

/// Todas as respostas do plano e da gravação. `on_write` roda quando a gravação pede a versão
/// nova: o plano só pergunta pelas versões dos mods do pack.
fn answer_all(gate: &NetGate, on_write: impl Fn() + Send + Sync + 'static) {
    answer(gate, PROJECTS, &projects());
    answer(gate, PROJECT_VERSIONS, &versions());
    gate.answer_with(VERSIONS.0, VERSIONS.1, move |request| {
        if !request.query.contains("VNOVO000") {
            return Answer::json(&json!([]));
        }
        on_write();
        Answer::json(&versions())
    });
}

fn request() -> AddApplyRequest {
    AddApplyRequest {
        items: vec![ApplyItem {
            source: SourceId::Modrinth,
            project_id: "NOVO0000".into(),
            version_id: "VNOVO000".into(),
            side: None,
            replaces: None,
        }],
    }
}

/// O último pedido do plano: a trava solta só no primeiro não basta.
pub(crate) async fn add_plan() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    answer(&gate, PROJECTS, &projects());
    let command = {
        let state = Arc::clone(&state);
        let request = AddPlanRequest {
            items: vec![AddChoice {
                source: SourceId::Modrinth,
                project_id: "NOVO0000".into(),
                version_id: None,
            }],
        };
        async move { plan_impl(&state, pack, &request, &CancellationToken::new()).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECT_VERSIONS, command).await
}

pub(crate) async fn add_apply() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    let command = {
        let state = Arc::clone(&state);
        async move { apply_impl(&state, pack, &request()).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

pub(crate) async fn add_apply_versions() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    answer(&gate, PROJECTS, &projects());
    let command = {
        let state = Arc::clone(&state);
        async move { apply_impl(&state, pack, &request()).await }
    };
    uses_network(&state.locks, &gate, pack, VERSIONS, command).await
}

fn assert_written(state: &AppState, pack: PackId) {
    let file = pack_root(state, pack).unwrap().join(NEW);
    let saved = Metafile::parse(&std::fs::read_to_string(file).unwrap())
        .unwrap()
        .value;
    assert_eq!(saved.modrinth_ids(), Some(("NOVO0000", "VNOVO000")));
}

/// Até o disco, sem nenhum pedido com a escrita na mão.
pub(crate) async fn add_apply_to_the_end() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    answer_all(&gate, || {});
    let command = {
        let state = Arc::clone(&state);
        async move { apply_impl(&state, pack, &request()).await }
    };
    let result = to_the_end(&gate, pack, command).await?.unwrap();
    assert_eq!(result.added[0].path, NEW);
    assert_written(&state, pack);
    Ok(())
}

/// Liga o Histórico do pack, que o ponto de segurança exige.
fn init_history(root: &Path) -> PackRepo {
    PackRepo::init(
        root,
        InitialPoint::Created,
        &Identity::for_pack("Autor", None),
        Moment::new(1_790_787_600, -180),
    )
    .unwrap();
    PackRepo::open(root).unwrap()
}

/// A proposta, da conferência até o disco, com o ponto de segurança.
pub(crate) async fn apply_add_mod_to_the_end() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    answer_all(&gate, || {});
    save_proposal(&state, pack, add_mod());
    let history = init_history(&pack_root(&state, pack).unwrap());
    let command = {
        let state = Arc::clone(&state);
        async move {
            let token = review(&state, pack, CONVERSATION, PROPOSAL).await?.token;
            Box::pin(apply(&state, pack, CONVERSATION, PROPOSAL, &token)).await
        }
    };
    let applied = to_the_end(&gate, pack, command).await?.unwrap();
    assert_written(&state, pack);
    let points = history.safety_points().unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(applied.safety_point.as_ref(), Some(&points[0].name));
    Ok(())
}

pub(crate) async fn proposal_add_mod() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let command = {
        let state = Arc::clone(&state);
        async move {
            let root = pack_root(&state, pack).unwrap();
            PackTools::new(&state, pack, root, None)
                .check_proposal(&add_mod())
                .await
        }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

pub(crate) async fn review_add_mod() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    save_proposal(&state, pack, add_mod());
    let command = {
        let state = Arc::clone(&state);
        async move { review(&state, pack, CONVERSATION, PROPOSAL).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

/// Para na conferência, antes de o código da prévia ser comparado.
pub(crate) async fn apply_add_mod() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    save_proposal(&state, pack, add_mod());
    let command = {
        let state = Arc::clone(&state);
        // Perto do limite do `clippy::large_futures`, que no Windows conta mais.
        async move { Box::pin(apply(&state, pack, CONVERSATION, PROPOSAL, "")).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

mod tests {
    use std::time::Duration;

    use warden_packwiz::{Loader, PackManifest};
    use warden_project::ProjectErrorCode;

    use super::*;
    use crate::error::AppError;

    /// Só para o teste não ficar preso com o defeito.
    const LIMIT: Duration = Duration::from_secs(20);

    /// Parar a conversa interrompe a consulta da proposta, que usava um cancelamento só dela.
    #[tokio::test]
    async fn parar_a_conversa_interrompe_a_consulta_da_proposta() {
        let (_dir, gate, state, pack) = setup(1).await;
        let cancel = CancellationToken::new();
        let checking = tokio::spawn({
            let (state, cancel) = (Arc::clone(&state), cancel.clone());
            async move {
                let root = pack_root(&state, pack).unwrap();
                PackTools::new(&state, pack, root, None)
                    .with_cancel(cancel)
                    .check_proposal(&add_mod())
                    .await
            }
        });
        gate.reached(PROJECTS.0, PROJECTS.1).await;
        cancel.cancel();
        let ended = tokio::time::timeout(LIMIT, checking).await;
        ended
            .expect("a consulta continuou depois de cancelada")
            .unwrap()
            .unwrap_err();
    }

    /// O pack mudou depois da conferência: nada é gravado, nem o ponto no Histórico.
    #[tokio::test]
    async fn proposta_recusada_nao_deixa_ponto_no_historico() {
        let (_dir, gate, state, pack) = setup(1).await;
        let root = pack_root(&state, pack).unwrap();
        let mut manifest = PackManifest::new("Vale", "1.21.1");
        manifest.set_loader_version(Loader::Fabric, "0.16.10");
        let changed = manifest.to_toml_string();
        answer_all(&gate, {
            let (file, changed) = (root.join("pack.toml"), changed.clone());
            move || std::fs::write(&file, &changed).unwrap()
        });
        save_proposal(&state, pack, add_mod());
        let history = init_history(&root);
        let token = review(&state, pack, CONVERSATION, PROPOSAL)
            .await
            .unwrap()
            .token;
        let applied = Box::pin(apply(&state, pack, CONVERSATION, PROPOSAL, &token)).await;
        let now = std::fs::read_to_string(root.join("pack.toml")).unwrap();
        assert_eq!(now, changed, "a gravação não consultou a versão");
        let points = history.safety_points().unwrap();
        assert!(points.is_empty(), "{points:?}");
        assert_eq!(
            applied.unwrap_err().code,
            AppError::new(ProjectErrorCode::PackChangedMeanwhile).code
        );
        assert!(!root.join(NEW).exists());
    }

    #[tokio::test]
    async fn planejar_solta_o_pack_durante_as_versoes() {
        super::add_plan().await.unwrap();
    }

    #[tokio::test]
    async fn adicionar_solta_o_pack_durante_os_projetos() {
        super::add_apply().await.unwrap();
    }

    #[tokio::test]
    async fn adicionar_solta_o_pack_durante_as_versoes() {
        super::add_apply_versions().await.unwrap();
    }

    #[tokio::test]
    async fn adicionar_grava_sem_rede() {
        super::add_apply_to_the_end().await.unwrap();
    }

    #[tokio::test]
    async fn a_ia_confere_a_proposta_de_adicionar_sem_prender_o_pack() {
        super::proposal_add_mod().await.unwrap();
    }

    #[tokio::test]
    async fn revisar_a_proposta_de_adicionar_nao_prende_o_pack() {
        super::review_add_mod().await.unwrap();
    }

    #[tokio::test]
    async fn aplicar_a_proposta_confere_de_novo_sem_prender_o_pack() {
        super::apply_add_mod().await.unwrap();
    }

    #[tokio::test]
    async fn aplicar_a_proposta_de_adicionar_grava_sem_rede() {
        super::apply_add_mod_to_the_end().await.unwrap();
    }
}
