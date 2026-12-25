//! Alarmes falsos das regras: cada caso traz o mod bom que não pode ser acusado e o problema
//! verdadeiro que continua sendo. Os jars vêm do corpus real da `warden-jarmeta`.

use warden_jarmeta::{DescriptorKind, Environment, VersionRange};

use super::*;
use crate::{Evidence, Severity, SuggestedFix};

/// Um item com os metadados reais de um jar do corpus (`forge-1.20.1-create`).
pub(super) fn corpus(name: &str) -> PackItem {
    let path = format!(
        "{}/../warden-jarmeta/tests/snapshots/corpus__{name}.snap",
        env!("CARGO_MANIFEST_DIR")
    );
    let snapshot = std::fs::read_to_string(path).unwrap();
    let json = snapshot.rsplit_once("---\n").unwrap().1;
    let mut item = item(name, Loader::Forge);
    item.jar = Some(serde_json::from_str(json).unwrap());
    item
}

/// O mesmo item noutro caminho do pack.
fn copy_of(item: &PackItem) -> PackItem {
    let mut copy = item.clone();
    copy.path = format!("mods/copia-{}", item.path.trim_start_matches("mods/"));
    copy
}

pub(super) fn context(
    loader: Loader,
    minecraft: &str,
    loader_version: &str,
    java: u16,
) -> PackContext {
    PackContext {
        minecraft: minecraft.into(),
        loader_version: loader_version.into(),
        java_major: java,
        minimum_java_major: None,
        ..pack(loader)
    }
}

pub(super) fn forge_1201() -> PackContext {
    context(Loader::Forge, "1.20.1", "47.4.0", 17)
}

fn fabric_1201() -> PackContext {
    context(Loader::Fabric, "1.20.1", "0.16.14", 17)
}

fn forge_1122() -> PackContext {
    context(Loader::Forge, "1.12.2", "14.23.5.2860", 8)
}

pub(super) fn neoforge_1211() -> PackContext {
    context(Loader::NeoForge, "1.21.1", "21.1.252", 21)
}

/// Os achados de uma regra na passagem completa.
pub(super) fn found(pack: PackContext, items: Vec<PackItem>, rule: &str) -> Vec<Finding> {
    let input = Input {
        pack,
        items,
        pass: Pass::Complete,
    };
    analyze(&input)
        .unwrap()
        .into_iter()
        .filter(|finding| finding.rule().as_str() == rule)
        .collect()
}

/// Create, Embeddium e Supplementaries trazem o `MixinExtras`; Iris, Mod Menu e Sodium trazem
/// módulos da Fabric API. O loader escolhe uma cópia de cada biblioteca.
#[test]
fn biblioteca_embutida_repetida_nao_e_mod_duplicado() {
    let forge = ["create", "embeddium", "supplementaries"]
        .map(|name| corpus(&format!("forge-1.20.1-{name}")));
    let duplicates = found(forge_1201(), forge.to_vec(), "E_DUPLICATE_ID");
    assert!(duplicates.is_empty(), "{duplicates:?}");

    let fabric = ["fabric-api", "iris", "modmenu", "sodium"]
        .map(|name| corpus(&format!("fabric-1.20.1-{name}")));
    let duplicates = found(fabric_1201(), fabric.to_vec(), "E_DUPLICATE_ID");
    assert!(duplicates.is_empty(), "{duplicates:?}");
}

/// O Kotlin for Forge e o Connector são invólucros: o mod deles vem do jar embutido, e o jar
/// duas vezes no pack continua sendo uma duplicata.
#[test]
fn mod_duas_vezes_no_pack_continua_duplicado() {
    for name in ["create", "kotlin-for-forge", "connector"] {
        let jar = corpus(&format!("forge-1.20.1-{name}"));
        let duplicates = found(
            forge_1201(),
            vec![jar.clone(), copy_of(&jar)],
            "E_DUPLICATE_ID",
        );
        assert_eq!(duplicates.len(), 1, "{name}: {duplicates:?}");
        assert_eq!(duplicates[0].severity(), Severity::Error);
    }
}

/// O JEI da 1.12.2 é Java 8 com uma classe perdida do Java 21.
#[test]
fn classe_perdida_mais_nova_nao_exige_outro_java() {
    let jei = corpus("forge-1.12.2-jei");
    let jar = jei.jar.as_ref().unwrap();
    assert_eq!(jar.class_version.map(|v| v.major), Some(52));
    assert_eq!(jar.max_class_version.map(|v| v.major), Some(65));
    let java = found(forge_1122(), vec![jei], "E_JAVA");
    assert!(java.is_empty(), "{java:?}");
}

#[test]
fn mod_compilado_para_java_mais_novo_continua_erro() {
    let mut new = item("novo", Loader::NeoForge);
    new.jar.as_mut().unwrap().class_version = Some(ClassVersion {
        major: 65,
        minor: 0,
    });
    let mut pack = neoforge_1211();
    pack.java_major = 17;
    let java = found(pack, vec![new], "E_JAVA");
    assert_eq!(java.len(), 1, "{java:?}");
    assert_eq!(java[0].severity(), Severity::Error);
    assert_eq!(
        java[0].fixes(),
        [SuggestedFix::ChangeJava { major: Some(21) }]
    );
}

fn with_mcversion(text: &str) -> PackItem {
    let mut item = item("antigo", Loader::Forge);
    let meta = &mut item.jar.as_mut().unwrap().mods[0];
    meta.source = DescriptorKind::McmodInfo;
    meta.minecraft = Some(VersionRange::Exact {
        version: text.into(),
    });
    item
}

/// O `mcversion` é texto livre, que o Forge antigo não confere: `AppleSkin` e Baubles da 1.12.2
/// escrevem "1.12".
#[test]
fn mcversion_da_mesma_linha_nao_bloqueia() {
    for name in ["appleskin", "baubles"] {
        let jar = corpus(&format!("forge-1.12.2-{name}"));
        let wrong = found(forge_1122(), vec![jar], "E_MCVERSION");
        assert!(wrong.is_empty(), "{name}: {wrong:?}");
    }
    for text in ["1.8-1.12.2", "1.12.2-14.23.5.2864", "[1.12,1.13)", "1.12.x"] {
        let wrong = found(forge_1122(), vec![with_mcversion(text)], "E_MCVERSION");
        assert!(wrong.is_empty(), "{text}: {wrong:?}");
    }
}

#[test]
fn mcversion_de_outra_linha_continua_erro_e_de_outra_correcao_e_aviso() {
    for (text, severity) in [
        ("1.7.10", Severity::Error),
        ("1.11.2", Severity::Error),
        ("1.12.1", Severity::Warning),
    ] {
        let wrong = found(forge_1122(), vec![with_mcversion(text)], "E_MCVERSION");
        assert_eq!(wrong.len(), 1, "{text}: {wrong:?}");
        assert_eq!(wrong[0].severity(), severity, "{text}");
    }
}

/// JEI, Iris e `XaeroPlus` para NeoForge 1.21.1 declaram `[1.21,1.21.1)`: o loader aceita na
/// 1.21.1 os mods da 1.21.
#[test]
fn faixa_da_1_21_serve_no_neoforge_1_21_1() {
    for name in ["jei", "iris", "xaeroplus"] {
        let jar = corpus(&format!("neoforge-1.21.1-{name}"));
        for rule in ["E_MCVERSION", "E_LOADERVERSION"] {
            let wrong = found(neoforge_1211(), vec![jar.clone()], rule);
            assert!(wrong.is_empty(), "{name}: {wrong:?}");
        }
    }
    let mut old = item("antigo", Loader::NeoForge);
    old.jar.as_mut().unwrap().mods[0].loader_version = Some(VersionRange::maven("[21.0,21.1)"));
    let wrong = found(neoforge_1211(), vec![old], "E_LOADERVERSION");
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn faixa_que_o_loader_recusa_continua_erro() {
    let with_range = |range: &str| {
        let mut item = item("outro", Loader::NeoForge);
        item.jar.as_mut().unwrap().mods[0].minecraft = Some(VersionRange::maven(range));
        item
    };
    for range in ["[1.20.1]", "[1.21.4,)"] {
        let wrong = found(neoforge_1211(), vec![with_range(range)], "E_MCVERSION");
        assert_eq!(wrong.len(), 1, "{range}: {wrong:?}");
        assert_eq!(wrong[0].severity(), Severity::Error);
    }
    // A tolerância é da 1.21.1, não de qualquer versão.
    let pack = context(Loader::NeoForge, "1.21.4", "21.4.156", 21);
    let wrong = found(pack, vec![with_range("[1.21,1.21.1)")], "E_MCVERSION");
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    let mut newer = item("novo", Loader::NeoForge);
    newer.jar.as_mut().unwrap().mods[0].loader_version = Some(VersionRange::maven("[22,)"));
    let wrong = found(neoforge_1211(), vec![newer], "E_LOADERVERSION");
    assert_eq!(wrong.len(), 1, "{wrong:?}");
}

/// O mesmo item com a etiqueta da loja: os loaders e as versões do Minecraft do arquivo.
pub(super) fn tagged(mut item: PackItem, loaders: Vec<Loader>, game_versions: &[&str]) -> PackItem {
    item.api = Some(ApiMetadata {
        source: Source::Modrinth,
        url: "https://api.modrinth.com/v2/version/etiqueta".into(),
        project_id: "etiqueta".into(),
        project_slug: None,
        game_versions: game_versions.iter().map(ToString::to_string).collect(),
        loaders,
        release: ReleaseChannel::Release,
        relations: vec![],
        archived: false,
        download_blocked: false,
        client_side: None,
        server_side: None,
        equivalents: Vec::new(),
    });
    item
}

/// O autor marca o arquivo só como 1.21 na loja, e o NeoForge 1.21.1 o carrega.
#[test]
fn etiqueta_1_21_da_loja_serve_onde_o_loader_tolera() {
    let bare = |loader| {
        let mut item = item("etiquetado", loader);
        item.jar = None;
        tagged(item, vec![loader], &["1.21"])
    };
    let forge = context(Loader::Forge, "1.21.1", "52.1.0", 21);
    for (pack, item) in [
        (neoforge_1211(), bare(Loader::NeoForge)),
        (forge, bare(Loader::Forge)),
        (
            neoforge_1211(),
            tagged(
                corpus("neoforge-1.21.1-jei"),
                vec![Loader::NeoForge],
                &["1.21"],
            ),
        ),
    ] {
        let wrong = found(pack, vec![item], "E_MCVERSION");
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}

#[test]
fn etiqueta_da_loja_que_o_loader_recusa_continua_erro() {
    let neoforge_1214 = context(Loader::NeoForge, "1.21.4", "21.4.156", 21);
    let fabric_1211 = context(Loader::Fabric, "1.21.1", "0.16.14", 21);
    // O Forge 52.0.0 ainda não tinha a tolerância.
    let forge_5200 = context(Loader::Forge, "1.21.1", "52.0.0", 21);
    for (pack, loaders, game_version) in [
        (neoforge_1211(), vec![Loader::NeoForge], "1.20.1"),
        (neoforge_1214, vec![Loader::NeoForge], "1.21"),
        (fabric_1211, vec![Loader::Fabric], "1.21"),
        (forge_5200, vec![Loader::Forge], "1.21"),
        // Resource packs e shaders chegam sem loader, e a tabela é só dos mods do loader.
        (neoforge_1211(), vec![], "1.21"),
        (neoforge_1211(), vec![Loader::Fabric], "1.21"),
    ] {
        let mut item = item("etiquetado", pack.loader);
        item.jar = None;
        let case = format!("{loaders:?} {game_version} em {}", pack.minecraft);
        let wrong = found(
            pack,
            vec![tagged(item, loaders, &[game_version])],
            "E_MCVERSION",
        );
        assert_eq!(wrong.len(), 1, "{case}: {wrong:?}");
        assert_eq!(wrong[0].severity(), Severity::Error, "{case}");
    }
}

/// A etiqueta tolerada não esconde o jar que o loader recusa.
#[test]
fn etiqueta_tolerada_nao_esconde_o_erro_do_jar() {
    let mut item = item("etiquetado", Loader::NeoForge);
    item.jar.as_mut().unwrap().mods[0].minecraft = Some(VersionRange::maven("[1.20.1]"));
    let item = tagged(item, vec![Loader::NeoForge], &["1.21"]);
    let wrong = found(neoforge_1211(), vec![item], "E_MCVERSION");
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    assert_eq!(wrong[0].severity(), Severity::Error);
    assert!(
        matches!(wrong[0].evidence(), [Evidence::JarMetadata { .. }]),
        "{:?}",
        wrong[0].evidence()
    );
}

/// A tolerância entrou no meio da linha 1.20.1: `[47.1,47.2)` só carrega da 47.2.16 em diante.
#[test]
fn tolerancia_do_forge_1_20_1_comeca_na_47_2_16() {
    let mut old = item("antigo", Loader::Forge);
    old.jar.as_mut().unwrap().mods[0].loader_version = Some(VersionRange::maven("[47.1,47.2)"));
    for (loader_version, expected) in [("47.2.0", 1), ("47.2.14", 1), ("47.2.16", 0), ("47.4.0", 0)]
    {
        let pack = context(Loader::Forge, "1.20.1", loader_version, 17);
        let wrong = found(pack, vec![old.clone()], "E_LOADERVERSION");
        assert_eq!(wrong.len(), expected, "{loader_version}: {wrong:?}");
    }
}

/// O Embeddium declara também `rubidium`, para os mods que procuram por ele.
#[test]
fn embeddium_sozinho_nao_disputa_com_ele_mesmo() {
    let embeddium = corpus("forge-1.20.1-embeddium");
    let exclusive = found(forge_1201(), vec![embeddium.clone()], "E_EXCLUSIVE");
    assert!(exclusive.is_empty(), "{exclusive:?}");

    // Com o Rubidium de verdade no pack, o conflito existe em qualquer ordem.
    let rubidium = item("rubidium", Loader::Forge);
    for items in [
        vec![embeddium.clone(), rubidium.clone()],
        vec![rubidium, embeddium],
    ] {
        let exclusive = found(forge_1201(), items, "E_EXCLUSIVE");
        assert_eq!(exclusive.len(), 1, "{exclusive:?}");
        assert_eq!(exclusive[0].items().len(), 2);
    }
}

/// O Sodium a partir da 0.6 fornece `indium` (`provides`).
#[test]
fn sodium_que_fornece_indium_nao_conflita_com_ele_mesmo() {
    let mut sodium = item("sodium", Loader::Fabric);
    let meta = &mut sodium.jar.as_mut().unwrap().mods[0];
    meta.version = Some("0.8.0+mc1.21.1".into());
    meta.provides.push("indium".into());
    let pack = || context(Loader::Fabric, "1.21.1", "0.16.14", 21);
    let conflict = found(pack(), vec![sodium.clone()], "E_KNOWN_CONFLICT");
    assert!(conflict.is_empty(), "{conflict:?}");

    let indium = item("indium", Loader::Fabric);
    for items in [
        vec![sodium.clone(), indium.clone()],
        vec![indium.clone(), sodium.clone()],
    ] {
        let conflict = found(pack(), items, "E_KNOWN_CONFLICT");
        assert_eq!(conflict.len(), 1, "{conflict:?}");
        assert_eq!(conflict[0].items().len(), 2);
    }

    // Antes da 0.6 os dois são feitos para andar juntos.
    let meta = &mut sodium.jar.as_mut().unwrap().mods[0];
    meta.version = Some("0.5.13+mc1.20.1".into());
    meta.provides.clear();
    let conflict = found(pack(), vec![sodium, indium], "E_KNOWN_CONFLICT");
    assert!(conflict.is_empty(), "{conflict:?}");
}

/// A Fabric API vale nos dois lados, com módulos embutidos só de cliente.
#[test]
fn modulo_embutido_de_cliente_nao_muda_o_lado_do_mod() {
    let side = found(
        fabric_1201(),
        vec![corpus("fabric-1.20.1-fabric-api")],
        "W_SIDE",
    );
    assert!(side.is_empty(), "{side:?}");
}

#[test]
fn mod_so_de_cliente_nos_dois_lados_continua_avisado_uma_vez() {
    let sodium = corpus("fabric-1.20.1-sodium");
    let side = found(fabric_1201(), vec![sodium.clone()], "W_SIDE");
    assert_eq!(side.len(), 1, "{side:?}");
    assert_eq!(
        side[0].fixes(),
        [SuggestedFix::SetSide {
            item: side[0].items()[0].clone(),
            side: crate::model::SideChoice::Client,
        }]
    );
    let mut client = sodium;
    client.side = Side::Client;
    assert!(found(fabric_1201(), vec![client], "W_SIDE").is_empty());
}

/// Um jar com dois mods só é de um lado se os dois forem.
#[test]
fn jar_com_varios_mods_so_tem_lado_quando_todos_concordam() {
    let mut item = item("primeiro", Loader::Fabric);
    let mods = &mut item.jar.as_mut().unwrap().mods;
    mods[0].environment = Environment::Client;
    mods.push(meta("segundo", Loader::Fabric));
    let side = found(fabric_1201(), vec![item.clone()], "W_SIDE");
    assert!(side.is_empty(), "{side:?}");

    item.jar.as_mut().unwrap().mods[1].environment = Environment::Client;
    let side = found(fabric_1201(), vec![item], "W_SIDE");
    assert_eq!(side.len(), 1, "{side:?}");
}
