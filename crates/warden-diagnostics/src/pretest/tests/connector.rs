//! Packs Forge e NeoForge com o Sinytra Connector: os mods Fabric dele não são de outro loader,
//! e o que eles pedem é procurado como o Connector procura. Os jars vêm do corpus real da
//! `warden-jarmeta`.

use super::alarmes_falsos::{corpus, forge_1201, found, neoforge_1211, tagged};
use super::*;

/// Os dois packs com o Connector de verdade: nos dois jars, o mod dele está num jar embutido.
fn packs() -> [(PackContext, PackItem, PackItem); 2] {
    [
        (
            neoforge_1211(),
            corpus("neoforge-1.21.1-connector"),
            corpus("neoforge-1.21.1-forgified-fabric-api"),
        ),
        (
            forge_1201(),
            corpus("forge-1.20.1-connector"),
            corpus("forge-1.20.1-forgified-fabric-api"),
        ),
    ]
}

/// Um mod só Fabric, também na etiqueta da loja, que exige a Fabric API e o Fabric Loader.
fn fabric_mod(pack: &PackContext) -> PackItem {
    let mut fabric = tagged(
        item("continuity", Loader::Fabric),
        vec![Loader::Fabric],
        &[&pack.minecraft],
    );
    let meta = &mut fabric.jar.as_mut().unwrap().mods[0];
    meta.loader_version = Some(warden_jarmeta::VersionRange::fabric(">=0.15.10 <1.0.0"));
    for id in ["fabric-api", "fabricloader", "fabric-loader"] {
        meta.dependencies.push(
            serde_json::from_value(json!({
                "id": id,
                "kind": "required",
                "range": {"dialect": "fabric", "predicates": ["*"]},
            }))
            .unwrap(),
        );
    }
    fabric
}

/// O item do Connector como a loja o descreve, sem o jar.
fn connector_from_store(source: Source, project_id: &str, loader: Loader) -> PackItem {
    let mut connector = api_item("connector", vec![loader], "1.21.1");
    let api = connector.api.as_mut().unwrap();
    api.source = source;
    api.project_id = project_id.into();
    connector.jar = None;
    connector
}

fn quick_rules(pack: PackContext, items: Vec<PackItem>) -> Vec<String> {
    let input = Input {
        pack,
        items,
        pass: Pass::Quick,
    };
    codes(&analyze(&input).unwrap())
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[test]
fn mod_fabric_com_o_connector_real_nao_e_de_outro_loader() {
    for (pack, connector, _) in packs() {
        let items = vec![fabric_mod(&pack), connector];
        let loader = found(pack, items, "E_LOADER");
        assert!(loader.is_empty(), "{loader:?}");
    }
}

#[test]
fn mod_fabric_sem_o_connector_continua_de_outro_loader() {
    for (pack, _, fabric_api) in packs() {
        let items = vec![fabric_mod(&pack), fabric_api];
        let loader = found(pack, items, "E_LOADER");
        assert_eq!(loader.len(), 1, "{loader:?}");
    }
}

/// Antes de baixar os jars, o Connector é reconhecido pelo projeto na loja.
#[test]
fn passagem_rapida_reconhece_o_connector_pela_loja() {
    for (source, project) in [
        (Source::Modrinth, "u58R1TMW"),
        (Source::CurseForge, "890127"),
    ] {
        let connector = connector_from_store(source, project, Loader::NeoForge);
        let rules = quick_rules(
            neoforge_1211(),
            vec![fabric_mod(&neoforge_1211()), connector],
        );
        assert!(!rules.contains(&"E_LOADER".to_owned()), "{rules:?}");
    }
    // O mesmo número noutra loja é outro projeto.
    let other = connector_from_store(Source::Modrinth, "890127", Loader::NeoForge);
    let rules = quick_rules(neoforge_1211(), vec![fabric_mod(&neoforge_1211()), other]);
    assert!(rules.contains(&"E_LOADER".to_owned()), "{rules:?}");
}

/// O Connector só carrega mods Fabric: um do Quilt no NeoForge, ou um do Forge num pack Fabric,
/// continua errado.
#[test]
fn connector_nao_libera_os_outros_loaders() {
    let connector = connector_from_store(Source::Modrinth, "u58R1TMW", Loader::NeoForge);
    let quilt = api_item("quilt", vec![Loader::Quilt], "1.21.1");
    let rules = quick_rules(neoforge_1211(), vec![connector.clone(), quilt]);
    assert!(rules.contains(&"E_LOADER".to_owned()), "{rules:?}");

    let mut fabric = neoforge_1211();
    fabric.loader = Loader::Fabric;
    let rules = quick_rules(fabric, vec![connector]);
    assert!(rules.contains(&"E_LOADER".to_owned()), "{rules:?}");
}

/// `fabricloader >=0.15` é a versão do Fabric Loader, não a do NeoForge nem a do Forge.
#[test]
fn versao_do_fabric_loader_nao_e_comparada_com_a_do_loader_do_pack() {
    for (pack, connector, _) in packs() {
        let items = vec![fabric_mod(&pack), connector];
        let version = found(pack, items, "E_LOADERVERSION");
        assert!(version.is_empty(), "{version:?}");
    }
}

/// A Forgified Fabric API se chama `fabric_api`; os mods Fabric pedem `fabric-api`.
#[test]
fn fabric_api_atendida_pela_forgified() {
    for (pack, connector, fabric_api) in packs() {
        let items = vec![fabric_mod(&pack), connector, fabric_api];
        let missing = found(pack, items, "E_MISSING_DEP");
        assert!(missing.is_empty(), "{missing:?}");
    }
}

#[test]
fn fabric_api_ausente_com_o_connector_continua_faltando() {
    for (pack, connector, _) in packs() {
        let items = vec![fabric_mod(&pack), connector];
        let missing = found(pack, items, "E_MISSING_DEP");
        assert_eq!(missing.len(), 1, "{missing:?}");
    }
}

/// Entre mods nativos o loader não troca `-` por `_`: são ids diferentes.
#[test]
fn id_parecido_so_vale_para_pedido_de_mod_fabric() {
    let mut native = item("nativo", Loader::NeoForge);
    native.jar.as_mut().unwrap().mods[0].dependencies.push(
        serde_json::from_value(json!({
            "id": "fabric-api", "kind": "required", "range": {"dialect": "any"},
        }))
        .unwrap(),
    );
    let items = vec![native, corpus("neoforge-1.21.1-forgified-fabric-api")];
    let missing = found(neoforge_1211(), items, "E_MISSING_DEP");
    assert_eq!(missing.len(), 1, "{missing:?}");
}
