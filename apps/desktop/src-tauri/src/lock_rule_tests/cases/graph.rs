//! Grafo de dependências, raio-x, prévia da busca do culpado e proposta de mudar o lado
//! (app-diag-4 e app-sessao-culpado-servidor-6): leem o pack só do disco. Só o grafo consulta o
//! Modrinth, já sem a trava, pelas dependências dos mods sem jar na instância.

use std::fmt::Debug;
use std::future::Future;
use std::sync::Arc;

use serde_json::json;
use tempfile::TempDir;
use warden_ai::proposals::{ProposalKind, ProposalSide};
use warden_ai::tools::ToolSource as _;
use warden_core::PackId;

use crate::ai_tools::PackTools;
use crate::bisect_session;
use crate::commands::graph::{dependents_impl, focus_impl, orphans_impl, why_impl};
use crate::commands::inventory::pack_root;
use crate::commands::xray::xray_mod_impl;
use crate::error::AppError;
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::support::{case_state, pack_with_mods};
use crate::lock_rule_tests::templates::{Failure, no_network, uses_network};
use crate::state::AppState;

const MOD: &str = "mods/mod-0.pw.toml";

/// Dois mods do Modrinth sem jar: com todos os jars na instância o grafo não chegaria à rede.
async fn setup() -> (TempDir, NetGate, Arc<AppState>, PackId) {
    let dir = tempfile::tempdir().unwrap();
    let gate = NetGate::start().await;
    let state = case_state(dir.path(), &gate);
    let pack = pack_with_mods(&state, dir.path(), 2);
    (dir, gate, Arc::new(state), pack)
}

/// A fase de rede do grafo: `/v2/versions`. Os projetos têm resposta para que o inventário, se
/// voltar a consultar o Modrinth, chegue às versões com a trava na mão.
async fn graph_case<T, F>(command: impl FnOnce(Arc<AppState>, PackId) -> F) -> Result<(), Failure>
where
    T: Debug + Send + 'static,
    F: Future<Output = Result<T, AppError>> + Send + 'static,
{
    let (_dir, gate, state, pack) = setup().await;
    gate.answer("GET", "/v2/projects", Answer::json(&json!([])));
    let command = command(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, ("GET", "/v2/versions"), command).await
}

pub(crate) async fn graph_dependents() -> Result<(), Failure> {
    graph_case(|state, pack| async move { dependents_impl(&state, pack, &[MOD.to_owned()]).await })
        .await
}

pub(crate) async fn graph_focus() -> Result<(), Failure> {
    graph_case(|state, pack| async move { focus_impl(&state, pack, None, 1).await }).await
}

pub(crate) async fn graph_orphans() -> Result<(), Failure> {
    graph_case(|state, pack| async move { orphans_impl(&state, pack).await }).await
}

pub(crate) async fn graph_why_in_pack() -> Result<(), Failure> {
    graph_case(|state, pack| async move { why_impl(&state, pack, MOD).await }).await
}

pub(crate) async fn xray_mod() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    let command = async move { xray_mod_impl(&state, pack, MOD).await };
    let view = no_network(&gate, pack, command).await?.unwrap();
    assert_eq!(view.names[MOD], "Mod 0");
    Ok(())
}

/// `bisect_plan`: a entrada do grafo da busca (a mesma que a busca monta ao começar).
pub(crate) async fn bisect_plan() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    let command = async move { bisect_session::plan(&state, pack).await };
    let plan = no_network(&gate, pack, command).await?.unwrap();
    assert_eq!(plan.searched, 2);
    Ok(())
}

/// A proposta "mudar o lado" da IA.
pub(crate) async fn proposal_set_side() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    let command = async move {
        let root = pack_root(&state, pack).unwrap();
        PackTools::new(&state, pack, root, None)
            .check_proposal(&ProposalKind::SetSide {
                path: MOD.to_owned(),
                side: ProposalSide::Client,
            })
            .await
    };
    let summary = no_network(&gate, pack, command).await?.unwrap();
    assert_eq!(summary.target.as_deref(), Some("Mod 0"));
    assert_eq!(summary.from.as_deref(), Some("both"));
    assert_eq!(summary.to.as_deref(), Some("client"));
    Ok(())
}

mod tests {
    #[tokio::test]
    async fn graph_dependents() {
        super::graph_dependents().await.unwrap();
    }

    #[tokio::test]
    async fn graph_focus() {
        super::graph_focus().await.unwrap();
    }

    #[tokio::test]
    async fn graph_orphans() {
        super::graph_orphans().await.unwrap();
    }

    #[tokio::test]
    async fn graph_why_in_pack() {
        super::graph_why_in_pack().await.unwrap();
    }

    #[tokio::test]
    async fn xray_mod() {
        super::xray_mod().await.unwrap();
    }

    #[tokio::test]
    async fn bisect_plan() {
        super::bisect_plan().await.unwrap();
    }

    #[tokio::test]
    async fn proposal_set_side() {
        super::proposal_set_side().await.unwrap();
    }
}
