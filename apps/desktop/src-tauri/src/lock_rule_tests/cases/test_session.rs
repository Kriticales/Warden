//! O Testar e a busca do culpado: casos do pacote `testar-sem-segurar-o-pack`.

use std::sync::Arc;

use warden_bisect::Symptom;
use warden_core::PackId;
use warden_packwiz::{CurseForgeFile, HashFormat, IndexEntry, Metafile, PackIndex, Side};

use super::setup;
use crate::bisect_session::{BisectRequest, BisectSink, RunMode, run, tests::sha256};
use crate::commands::inventory::pack_root;
use crate::lock_rule_tests::support::save_curseforge_key;
use crate::lock_rule_tests::templates::{Failure, uses_network};
use crate::state::AppState;

/// Põe no pack um mod da CurseForge, o único dele. Os do Modrinth iriam direto ao download, no
/// endereço real.
fn only_curseforge_mod(state: &AppState, pack: PackId) {
    let root = pack_root(state, pack).unwrap();
    let file = CurseForgeFile {
        name: "Mod da CurseForge".into(),
        project_id: 448_233,
        file_id: 6_000_001,
        filename: "mod-1.0.jar".into(),
        hash_format: HashFormat::Sha1,
        hash: "ab".repeat(20),
    };
    let metafile = Metafile::curseforge(&file, Side::Both).to_toml_string();
    std::fs::write(root.join("mods/mod-curseforge.pw.toml"), &metafile).unwrap();
    let mut index = PackIndex::default();
    let mut entry = IndexEntry::new("mods/mod-curseforge.pw.toml", &sha256(metafile.as_bytes()));
    entry.metafile = true;
    index.files.push(entry);
    std::fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
}

/// A cópia do pack para a base da busca, a primeira coisa que ela faz: a mesma nos três
/// objetivos. Com o servidor local há outra cópia, pela mesma função, depois do Java.
pub(crate) async fn bisect_base() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(0).await;
    save_curseforge_key(&state);
    only_curseforge_mod(&state, pack);
    let command = {
        let state = Arc::clone(&state);
        let request = BisectRequest {
            symptom: Symptom::CrashOnOpen,
            origin_crash: None,
            suspects: Vec::new(),
            server: false,
        };
        let sink = BisectSink {
            events: Arc::new(|_| ()),
            game_state: Arc::new(|_| ()),
        };
        async move { run(&state, pack, RunMode::Start(request), sink).await }
    };
    uses_network(
        &state.locks,
        &gate,
        pack,
        ("POST", "/v1/mods/files"),
        command,
    )
    .await
}
