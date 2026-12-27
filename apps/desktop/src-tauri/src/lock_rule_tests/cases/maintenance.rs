//! Manutenção dos mods (T29): as três fontes da verificação.

use std::sync::Arc;

use serde_json::{Value, json};
use warden_packwiz::{CurseForgeFile, HashFormat, IndexEntry, Metafile, PackIndex, Side};

use super::setup;
use crate::commands::inventory::pack_root;
use crate::commands::maintenance::check;
use crate::commands::updates::tests::answer;
use crate::lock_rule_tests::support::save_curseforge_key;
use crate::lock_rule_tests::templates::{Failure, uses_network};

/// Um pack com um mod da CurseForge (projeto 400, arquivo 500) no lugar dos mods do Modrinth.
fn only_curseforge(root: &std::path::Path) {
    let metafile = Metafile::curseforge(
        &CurseForgeFile {
            name: "Mod CF".into(),
            project_id: 400,
            file_id: 500,
            filename: "mod-cf-500.jar".into(),
            hash_format: HashFormat::Sha1,
            hash: "ab".repeat(20),
        },
        Side::Both,
    )
    .to_toml_string();
    let file = "mods/mod-cf.pw.toml";
    std::fs::write(root.join(file), &metafile).unwrap();
    let hash = crate::bisect_session::tests::sha256(metafile.as_bytes());
    let mut entry = IndexEntry::new(file, &hash);
    entry.metafile = true;
    let mut index = PackIndex::default();
    index.files.push(entry);
    std::fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
}

/// Verifica a manutenção de um pack de um mod só e confere a trava durante `phase`.
async fn maintenance(phase: (&str, &str), curse: bool) -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    if curse {
        save_curseforge_key(&state);
        only_curseforge(&pack_root(&state, pack).unwrap());
        let nothing: Value = json!({ "data": [] });
        answer(&gate, ("POST", "/v1/mods"), &nothing);
    } else {
        answer(&gate, ("GET", "/v2/projects"), &json!([]));
    }
    let command = {
        let state = Arc::clone(&state);
        async move { check(&state, pack, true).await }
    };
    uses_network(&state.locks, &gate, pack, phase, command).await
}

/// O segundo pedido ao Modrinth.
pub(crate) async fn modrinth_hashes() -> Result<(), Failure> {
    maintenance(("POST", "/v2/version_files"), false).await
}

/// O segundo pedido à CurseForge.
pub(crate) async fn curseforge_files() -> Result<(), Failure> {
    maintenance(("POST", "/v1/mods/files"), true).await
}

/// O catálogo da Mojang, pedido junto com os lotes.
pub(crate) async fn minecraft_catalog() -> Result<(), Failure> {
    maintenance(("GET", "/catalog/mc/game/version_manifest_v2.json"), false).await
}

mod tests {
    #[tokio::test]
    async fn modrinth_hashes() {
        super::modrinth_hashes().await.unwrap();
    }

    #[tokio::test]
    async fn curseforge_files() {
        super::curseforge_files().await.unwrap();
    }

    #[tokio::test]
    async fn minecraft_catalog() {
        super::minecraft_catalog().await.unwrap();
    }
}
