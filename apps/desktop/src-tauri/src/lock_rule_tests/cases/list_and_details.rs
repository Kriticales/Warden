//! A lista de Mods, os detalhes de um item e o plano de remover: casos do pacote
//! `lista-e-detalhes`.

use std::sync::Arc;

use serde_json::json;
use warden_ai::proposals::ProposalKind;
use warden_ai::tools::ToolSource as _;

use super::setup;
use crate::ai_tools::PackTools;
use crate::commands::inventory::{pack_root, remove_plan_impl};
use crate::lock_rule_tests::gate::Answer;
use crate::lock_rule_tests::templates::{Failure, uses_network};

const MOD: &str = "mods/mod-0.pw.toml";

pub(crate) async fn remove_plan_inventory() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(2).await;
    let command = {
        let state = Arc::clone(&state);
        async move { remove_plan_impl(&state, pack, &[MOD.to_owned()]).await }
    };
    uses_network(&state.locks, &gate, pack, ("GET", "/v2/projects"), command).await
}

/// As dependências dos mods sem jar na instância, para o grafo.
pub(crate) async fn remove_plan_dependencies() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(2).await;
    gate.answer("GET", "/v2/projects", Answer::json(&json!([])));
    let command = {
        let state = Arc::clone(&state);
        async move { remove_plan_impl(&state, pack, &[MOD.to_owned()]).await }
    };
    uses_network(&state.locks, &gate, pack, ("GET", "/v2/versions"), command).await
}

/// A proposta "remover" da IA: o mesmo plano.
pub(crate) async fn proposal_remove_mod() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(2).await;
    gate.answer("GET", "/v2/projects", Answer::json(&json!([])));
    let command = {
        let state = Arc::clone(&state);
        async move {
            let root = pack_root(&state, pack).unwrap();
            PackTools::new(&state, pack, root, None)
                .check_proposal(&ProposalKind::RemoveMod { path: MOD.into() })
                .await
        }
    };
    uses_network(&state.locks, &gate, pack, ("GET", "/v2/versions"), command).await
}
