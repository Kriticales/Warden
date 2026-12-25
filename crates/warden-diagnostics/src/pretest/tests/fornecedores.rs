//! Um id com vários donos (a biblioteca própria e as cópias embutidas noutros mods): qual deles
//! as regras de versão, `breaks` e `conflicts` conferem.

use super::alarmes_falsos::{context, found};
use super::*;
use crate::SuggestedFix;

fn fabric() -> PackContext {
    context(Loader::Fabric, "1.21.1", "0.16.14", 21)
}

fn library(version: Option<&str>) -> PackItem {
    let mut library = item("biblioteca", Loader::Fabric);
    library.jar.as_mut().unwrap().mods[0].version = version.map(str::to_owned);
    library
}

/// Um mod que traz a biblioteca embutida.
fn embedding(id: &str, version: &str) -> PackItem {
    let mut host = item(id, Loader::Fabric);
    host.jar
        .as_mut()
        .unwrap()
        .nested
        .push(warden_jarmeta::NestedJar {
            path: "META-INF/jars/biblioteca.jar".into(),
            declared_by: warden_jarmeta::DescriptorKind::FabricModJson,
            jarjar: None,
            metadata: library(Some(version)).jar.map(Box::new),
        });
    host
}

fn relating(mut item: PackItem, kind: &str, range: &str) -> PackItem {
    item.jar.as_mut().unwrap().mods[0].dependencies.push(
        serde_json::from_value(json!({
            "id": "biblioteca",
            "kind": kind,
            "range": {"dialect": "fabric", "predicates": [range]},
        }))
        .unwrap(),
    );
    item
}

/// Os achados da regra com os itens na ordem dada e na contrária.
fn both_orders(items: Vec<PackItem>, rule: &str) -> [Vec<Finding>; 2] {
    let reversed = items.iter().rev().cloned().collect();
    [
        found(fabric(), items, rule),
        found(fabric(), reversed, rule),
    ]
}

fn paths(finding: &Finding) -> Vec<&str> {
    finding
        .items()
        .iter()
        .filter_map(|item| match item {
            crate::ItemRef::Metafile { path } => Some(path.as_str()),
            _ => None,
        })
        .collect()
}

/// O `AppleSkin` embute o Cloth Config velho, e o pack tem o novo como item próprio.
#[test]
fn copia_embutida_velha_nao_acusa_quem_a_biblioteca_propria_atende() {
    for (kind, rule) in [
        ("required", "E_DEP_VERSION"),
        ("optional", "E_DEP_VERSION"),
        ("recommends", "W_CONFLICTS"),
    ] {
        let user = relating(item("mod", Loader::Fabric), kind, ">=1.5");
        let items = vec![embedding("anfitriao", "1.0"), library(Some("2.0")), user];
        for findings in both_orders(items, rule) {
            assert!(findings.is_empty(), "{kind}: {findings:?}");
        }
    }
}

#[test]
fn versao_ilegivel_de_um_dono_nao_acusa() {
    let user = relating(item("mod", Loader::Fabric), "required", ">=1.5");
    let items = vec![embedding("anfitriao", "1.0"), library(None), user];
    for findings in both_orders(items, "E_DEP_VERSION") {
        assert!(findings.is_empty(), "{findings:?}");
    }
}

#[test]
fn todas_as_copias_velhas_apontam_a_biblioteca_propria() {
    let user = relating(item("mod", Loader::Fabric), "required", ">=1.5");
    let items = vec![embedding("anfitriao", "1.0"), library(Some("1.0")), user];
    for findings in both_orders(items, "E_DEP_VERSION") {
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(
            paths(&findings[0]),
            ["mods/mod.pw.toml", "mods/biblioteca.pw.toml"]
        );
        assert_eq!(
            findings[0].fixes(),
            [SuggestedFix::UpdateItem {
                item: crate::ItemRef::Metafile {
                    path: "mods/biblioteca.pw.toml".into()
                }
            }]
        );
    }
}

#[test]
fn incompatibilidade_confere_a_biblioteca_propria() {
    for (kind, rule) in [("breaks", "E_BREAKS"), ("conflicts", "W_CONFLICTS")] {
        // A própria está fora da faixa incompatível; a cópia velha não é a que manda.
        let user = relating(item("mod", Loader::Fabric), kind, "<1.5");
        let items = vec![embedding("anfitriao", "1.0"), library(Some("2.0")), user];
        for findings in both_orders(items, rule) {
            assert!(findings.is_empty(), "{kind}: {findings:?}");
        }
        // A própria está na faixa: é ela a acusada, mesmo com uma cópia boa embutida.
        let user = relating(item("mod", Loader::Fabric), kind, "<1.5");
        let items = vec![embedding("anfitriao", "2.0"), library(Some("1.0")), user];
        for findings in both_orders(items, rule) {
            assert_eq!(findings.len(), 1, "{kind}: {findings:?}");
            assert_eq!(
                paths(&findings[0]),
                ["mods/mod.pw.toml", "mods/biblioteca.pw.toml"]
            );
        }
    }
}

/// Só com cópias embutidas, o loader escolhe uma que sirva; o problema é não haver nenhuma.
#[test]
fn incompatibilidade_so_com_copias_embutidas() {
    let user = relating(item("mod", Loader::Fabric), "breaks", "<1.5");
    let items = vec![embedding("velho", "1.0"), embedding("novo", "2.0"), user];
    for findings in both_orders(items, "E_BREAKS") {
        assert!(findings.is_empty(), "{findings:?}");
    }
    let user = relating(item("mod", Loader::Fabric), "breaks", "<1.5");
    let items = vec![embedding("velho", "1.0"), user];
    for findings in both_orders(items, "E_BREAKS") {
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(
            paths(&findings[0]),
            ["mods/mod.pw.toml", "mods/velho.pw.toml"]
        );
    }
}

/// Um substituto que fornece o id da biblioteca e recusa a original: a cópia embutida noutro mod
/// não carrega, porque o loader já tem quem atenda o id.
#[test]
fn substituto_da_biblioteca_nao_acusa_a_copia_embutida() {
    let mut fork = relating(item("mod", Loader::Fabric), "breaks", "*");
    fork.jar.as_mut().unwrap().mods[0]
        .provides
        .push("biblioteca".into());
    for findings in both_orders(vec![embedding("velho", "1.0"), fork.clone()], "E_BREAKS") {
        assert!(findings.is_empty(), "{findings:?}");
    }
    // A original como item próprio continua acusada.
    for findings in both_orders(vec![library(Some("1.0")), fork], "E_BREAKS") {
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(
            paths(&findings[0]),
            ["mods/mod.pw.toml", "mods/biblioteca.pw.toml"]
        );
    }
}

/// Um mod que recusa a biblioteca e traz uma cópia dela não é incompatível com ele mesmo.
#[test]
fn mod_nao_e_incompativel_com_o_que_ele_mesmo_traz() {
    let user = relating(embedding("mod", "1.0"), "breaks", "*");
    let findings = found(fabric(), vec![user], "E_BREAKS");
    assert!(findings.is_empty(), "{findings:?}");
}
