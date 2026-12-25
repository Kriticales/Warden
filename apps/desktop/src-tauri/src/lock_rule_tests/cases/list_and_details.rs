//! A lista de Mods, os detalhes de um item e o plano de remover: casos do pacote
//! `lista-e-detalhes`.

use std::sync::Arc;

use serde_json::json;
use warden_ai::proposals::ProposalKind;
use warden_ai::tools::ToolSource as _;
use warden_packwiz::{CurseForgeFile, HashFormat, Metafile, Side};

use super::setup;
use crate::ai_tools::PackTools;
use crate::commands::inventory::{
    inventory_list_impl, item_details_impl, pack_root, remove_plan_impl,
};
use crate::lock_rule_tests::gate::Answer;
use crate::lock_rule_tests::support::save_curseforge_key;
use crate::lock_rule_tests::templates::{Failure, uses_network};

const MOD: &str = "mods/mod-0.pw.toml";

/// Os projetos dos mods, que não estão no cache.
pub(crate) async fn inventory_list() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(2).await;
    let command = {
        let state = Arc::clone(&state);
        async move { inventory_list_impl(&state, pack).await }
    };
    uses_network(&state.locks, &gate, pack, ("GET", "/v2/projects"), command).await
}

pub(crate) async fn item_details_modrinth() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let command = {
        let state = Arc::clone(&state);
        async move { item_details_impl(&state, pack, MOD).await }
    };
    let route = ("GET", "/v2/project/PROJ0000");
    uses_network(&state.locks, &gate, pack, route, command).await
}

pub(crate) async fn item_details_curseforge() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    save_curseforge_key(&state);
    // O mod passa a ser da CurseForge. O inventário não confere o hash do índice.
    let file = CurseForgeFile {
        name: "Mod 0".into(),
        filename: "mod-0-1.0.0.jar".into(),
        project_id: 10,
        file_id: 20,
        hash_format: HashFormat::Sha1,
        hash: "ab".repeat(20),
    };
    let metafile = Metafile::curseforge(&file, Side::Both).to_toml_string();
    std::fs::write(pack_root(&state, pack).unwrap().join(MOD), metafile).unwrap();
    let command = {
        let state = Arc::clone(&state);
        async move { item_details_impl(&state, pack, MOD).await }
    };
    uses_network(&state.locks, &gate, pack, ("GET", "/v1/mods/10"), command).await
}

/// As dependências dos mods sem jar na instância, para o grafo. Os projetos têm resposta para que o
/// inventário, se voltar a consultar o Modrinth, chegue às versões com a trava na mão.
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

mod tests {
    #[tokio::test]
    async fn inventory_list() {
        super::inventory_list().await.unwrap();
    }

    #[tokio::test]
    async fn item_details_modrinth() {
        super::item_details_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn item_details_curseforge() {
        super::item_details_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn remove_plan_dependencies() {
        super::remove_plan_dependencies().await.unwrap();
    }

    #[tokio::test]
    async fn proposal_remove_mod() {
        super::proposal_remove_mod().await.unwrap();
    }
}
