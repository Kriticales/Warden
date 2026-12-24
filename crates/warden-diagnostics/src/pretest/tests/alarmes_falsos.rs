//! Alarmes falsos das regras: cada caso traz o mod bom que não pode ser acusado e o problema
//! verdadeiro que continua sendo. Os jars vêm do corpus real da `warden-jarmeta`.

use super::*;
use crate::Severity;

/// Um item com os metadados reais de um jar do corpus (`forge-1.20.1-create`).
fn corpus(name: &str) -> PackItem {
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

fn context(loader: Loader, minecraft: &str, loader_version: &str, java: u16) -> PackContext {
    PackContext {
        minecraft: minecraft.into(),
        loader_version: loader_version.into(),
        java_major: java,
        minimum_java_major: None,
        ..pack(loader)
    }
}

fn forge_1201() -> PackContext {
    context(Loader::Forge, "1.20.1", "47.4.0", 17)
}

fn fabric_1201() -> PackContext {
    context(Loader::Fabric, "1.20.1", "0.16.14", 17)
}

/// Os achados de uma regra na passagem completa.
fn found(pack: PackContext, items: Vec<PackItem>, rule: &str) -> Vec<Finding> {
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
