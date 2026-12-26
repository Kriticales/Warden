//! Verificar, revisar e aplicar atualizações: casos do pacote `atualizacoes`.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use warden_packwiz::{CurseForgeFile, HashFormat, IndexEntry, Metafile, PackIndex, Side};

use super::setup;
use crate::commands::inventory::pack_root;
use crate::commands::updates::tests::{
    INSTALLED, MOD, NEWEST, VERSIONS, answer, installed, save_report, selection, versions,
};
use crate::commands::updates::{CheckTrigger, apply_impl, check_impl, plan_impl};
use crate::lock_rule_tests::gate::Answer;
use crate::lock_rule_tests::support::{packwiz, save_curseforge_key};
use crate::lock_rule_tests::templates::{Failure, to_the_end, uses_network};

/// O segundo pedido ao Modrinth: a trava solta só no primeiro não basta.
pub(crate) async fn check_modrinth() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    answer(&gate, INSTALLED, &installed());
    let command = {
        let state = Arc::clone(&state);
        async move { check_impl(&state, pack, CheckTrigger::Auto).await }
    };
    uses_network(&state.locks, &gate, pack, NEWEST, command).await
}

/// Um mod da CurseForge no pack: projeto 400, arquivo 500.
fn add_curseforge_mod(root: &Path) {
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

fn curseforge_projects() -> Value {
    json!({ "data": [{
        "id": 400, "gameId": 432, "name": "Mod CF", "slug": "mod-cf", "links": {},
        "summary": "", "status": 4, "downloadCount": 1, "isFeatured": false,
        "primaryCategoryId": 0, "categories": [], "classId": 6, "authors": [], "logo": null,
        "screenshots": [], "mainFileId": 0, "latestFiles": [], "isAvailable": true,
        "latestFilesIndexes": [{
            "gameVersion": "1.20.1", "fileId": 600, "filename": "mod-cf-600.jar",
            "releaseType": 1, "gameVersionTypeId": 1, "modLoader": 4
        }]
    }] })
}

/// O segundo pedido à CurseForge: os arquivos novos.
pub(crate) async fn check_curseforge() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(0).await;
    save_curseforge_key(&state);
    add_curseforge_mod(&pack_root(&state, pack).unwrap());
    answer(&gate, ("POST", "/v1/mods"), &curseforge_projects());
    let command = {
        let state = Arc::clone(&state);
        async move { check_impl(&state, pack, CheckTrigger::Manual).await }
    };
    let files = ("POST", "/v1/mods/files");
    uses_network(&state.locks, &gate, pack, files, command).await
}

pub(crate) async fn plan_versions() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    save_report(&state, pack);
    let command = {
        let state = Arc::clone(&state);
        async move { plan_impl(&state, pack, &[MOD.to_owned()]).await }
    };
    uses_network(&state.locks, &gate, pack, VERSIONS, command).await
}

/// O último pedido da revisão, depois das notas: o nome da dependência nova.
pub(crate) async fn plan_names() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    save_report(&state, pack);
    answer(&gate, VERSIONS, &versions());
    let notes = ("GET", "/v2/project/PROJ0000/version");
    answer(&gate, notes, &json!([]));
    let command = {
        let state = Arc::clone(&state);
        async move { plan_impl(&state, pack, &[MOD.to_owned()]).await }
    };
    uses_network(&state.locks, &gate, pack, ("GET", "/v2/projects"), command).await
}

pub(crate) async fn apply_versions() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    save_report(&state, pack);
    let command = {
        let state = Arc::clone(&state);
        async move { apply_impl(&state, pack, &selection()).await }
    };
    uses_network(&state.locks, &gate, pack, VERSIONS, command).await
}

/// Até o disco: a versão nova e o que a pessoa mudou no item durante a consulta.
pub(crate) async fn apply_to_the_end() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    save_report(&state, pack);
    let file = pack_root(&state, pack).unwrap().join(MOD);
    let edited = file.clone();
    gate.answer_with(VERSIONS.0, VERSIONS.1, move |_| {
        let text = std::fs::read_to_string(&edited).unwrap();
        let mut metafile = Metafile::parse(&text).unwrap().value;
        metafile.name = "Nome do dono".into();
        metafile.side = Side::Client;
        std::fs::write(&edited, metafile.to_toml_string()).unwrap();
        Answer::json(&versions())
    });
    let command = async move { apply_impl(&state, pack, &selection()).await };
    let applied = to_the_end(&gate, pack, command).await?.unwrap();
    assert_eq!(applied.updated.len(), 1);
    let saved = Metafile::parse(&std::fs::read_to_string(file).unwrap())
        .unwrap()
        .value;
    assert_eq!(saved.modrinth_ids(), Some(("PROJ0000", "VNEW0000")));
    assert_eq!(saved.name, "Nome do dono");
    assert_eq!(saved.side, Side::Client);
    Ok(())
}

mod tests {
    #[tokio::test]
    async fn verificar_solta_o_pack_durante_o_modrinth() {
        super::check_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn verificar_solta_o_pack_durante_a_curseforge() {
        super::check_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn revisar_solta_o_pack_durante_as_versoes() {
        super::plan_versions().await.unwrap();
    }

    #[tokio::test]
    async fn revisar_solta_o_pack_durante_as_notas_e_os_nomes() {
        super::plan_names().await.unwrap();
    }

    #[tokio::test]
    async fn atualizar_solta_o_pack_durante_as_versoes() {
        super::apply_versions().await.unwrap();
    }

    #[tokio::test]
    async fn atualizar_grava_sem_rede_e_mantem_a_edicao_feita_na_espera() {
        super::apply_to_the_end().await.unwrap();
    }
}
