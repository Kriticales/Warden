//! Adicionar mods, pela tela e pela proposta da IA: casos do pacote `adicionar-mods`.

use std::sync::Arc;

use warden_ai::proposals::{ProposalKind, ProposalSource};
use warden_ai::tools::ToolSource as _;
use warden_project::add::{AddApplyRequest, ApplyItem};
use warden_project::search::SourceId;

use super::{CONVERSATION, PROPOSAL, save_proposal, setup};
use crate::ai_tools::PackTools;
use crate::ai_tools::proposals::{apply, review};
use crate::commands::add::apply_impl;
use crate::commands::inventory::pack_root;
use crate::lock_rule_tests::templates::{Failure, uses_network};

/// O primeiro pedido de Adicionar: os projetos escolhidos.
const PROJECTS: (&str, &str) = ("GET", "/v2/projects");

fn add_mod() -> ProposalKind {
    ProposalKind::AddMod {
        source: ProposalSource::Modrinth,
        project_id: "NOVO0000".into(),
    }
}

pub(crate) async fn add_apply() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let command = {
        let state = Arc::clone(&state);
        let request = AddApplyRequest {
            items: vec![ApplyItem {
                source: SourceId::Modrinth,
                project_id: "NOVO0000".into(),
                version_id: "VNOVO000".into(),
                side: None,
                replaces: None,
            }],
        };
        async move { apply_impl(&state, pack, &request).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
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
