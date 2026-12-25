//! Trocar de versão, pela tela, pela proposta da IA e nas notas das versões que ela lê: casos do
//! pacote `trocar-versao-e-ia`.

use std::sync::Arc;

use serde_json::{Value, json};
use warden_ai::proposals::ProposalKind;
use warden_ai::tools::ToolSource as _;

use super::{CONVERSATION, PROPOSAL, save_proposal, setup};
use crate::ai_tools::PackTools;
use crate::ai_tools::proposals::{apply, review};
use crate::commands::inventory::pack_root;
use crate::commands::versions_change::change_impl;
use crate::lock_rule_tests::gate::Answer;
use crate::lock_rule_tests::templates::{Failure, uses_network};

const MOD: &str = "mods/mod-0.pw.toml";
/// O primeiro pedido de Trocar de versão: o projeto do item.
const PROJECTS: (&str, &str) = ("GET", "/v2/projects");

fn change_version() -> ProposalKind {
    ProposalKind::ChangeVersion {
        path: MOD.into(),
        version: "VNOVO000".into(),
    }
}

/// O projeto do mod do pack, com os campos que o cliente exige.
fn project() -> Value {
    let mut project: Value = serde_json::from_str(include_str!(
        "../../../../../../crates/warden-modrinth/tests/fixtures/http/2026-10-04-project-sodium.json"
    ))
    .unwrap();
    project["id"] = json!("PROJ0000");
    project["slug"] = json!("mod-0");
    project
}

pub(crate) async fn item_version_change() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let command = {
        let state = Arc::clone(&state);
        async move { change_impl(&state, pack, MOD, Some("VERS0000"), "VNOVO000").await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

async fn check(change: ProposalKind) -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let command = {
        let state = Arc::clone(&state);
        async move {
            let root = pack_root(&state, pack).unwrap();
            PackTools::new(&state, pack, root, None)
                .check_proposal(&change)
                .await
        }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

pub(crate) async fn proposal_change_version() -> Result<(), Failure> {
    check(change_version()).await
}

pub(crate) async fn proposal_update_mod() -> Result<(), Failure> {
    check(ProposalKind::UpdateMod { path: MOD.into() }).await
}

pub(crate) async fn review_change_version() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    save_proposal(&state, pack, change_version());
    let command = {
        let state = Arc::clone(&state);
        async move { review(&state, pack, CONVERSATION, PROPOSAL).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

/// Para na conferência, antes de o código da prévia ser comparado.
pub(crate) async fn apply_change_version() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    save_proposal(&state, pack, change_version());
    let command = {
        let state = Arc::clone(&state);
        // Perto do limite do `clippy::large_futures`, que no Windows conta mais.
        async move { Box::pin(apply(&state, pack, CONVERSATION, PROPOSAL, "")).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

/// A lista de mods da IA consulta os projetos antes, sem a trava: com a resposta dela, a fase
/// seguinte são as versões do projeto.
pub(crate) async fn tool_get_mod_changelog() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    gate.answer("GET", "/v2/projects", Answer::json(&json!([project()])));
    gate.answer("GET", "/v2/versions", Answer::json(&json!([])));
    let command = {
        let state = Arc::clone(&state);
        async move {
            let root = pack_root(&state, pack).unwrap();
            PackTools::new(&state, pack, root, None)
                .call("get_mod_changelog", &json!({ "mod_id": "mod-0" }))
                .await
                .map(|output| output.items.len())
        }
    };
    let versions = ("GET", "/v2/project/PROJ0000/version");
    uses_network(&state.locks, &gate, pack, versions, command).await
}
