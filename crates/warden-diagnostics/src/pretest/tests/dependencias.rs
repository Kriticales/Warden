//! A relação obrigatória que a loja declara, num pack em que nem todo item tem os metadados da
//! loja: arquivo do computador, link direto ou loja fora do ar (diag-pretest-grafo-7, app-diag-2).

use super::*;
use crate::{Severity, SuggestedFix};

const UNCONFIRMED: &str = "diagnostico.achados.dependenciaNaoConfirmada";

/// Um mod do Modrinth que, pela loja, exige o projeto `m-lib`.
fn user() -> PackItem {
    let mut user = item("usuario", Loader::NeoForge);
    user.api = Some(requiring(Source::Modrinth, "m-usuario", "m-lib"));
    user
}

/// A biblioteca `lib`, sem os metadados da loja.
fn library(projects: &[(Source, &str)]) -> PackItem {
    let mut library = item("lib", Loader::NeoForge);
    library.projects = projects
        .iter()
        .map(|(source, id)| (*source, (*id).to_owned()))
        .collect();
    library
}

/// O jar de `item` exige o mod `id`.
fn jar_requires(mut item: PackItem, id: &str) -> PackItem {
    item.jar.as_mut().unwrap().mods[0].dependencies.push(
        serde_json::from_value(json!({"id": id, "kind": "required", "range": {"dialect": "any"}}))
            .unwrap(),
    );
    item
}

/// Gravidade e frase de cada `E_MISSING_DEP`.
fn missing(pass: Pass, items: Vec<PackItem>) -> Vec<(Severity, String)> {
    let input = Input {
        pack: pack(Loader::NeoForge),
        pass,
        items,
    };
    analyze(&input)
        .unwrap()
        .iter()
        .filter(|finding| finding.rule().as_str() == "E_MISSING_DEP")
        .map(|finding| {
            assert!(
                matches!(finding.fixes(), [SuggestedFix::AddDependency { .. }]),
                "{finding:?}"
            );
            (finding.severity(), finding.title_key().to_owned())
        })
        .collect()
}

fn error() -> (Severity, String) {
    (Severity::Error, "diagnostics.pretest.e_missing_dep".into())
}

fn warning() -> (Severity, String) {
    (Severity::Warning, UNCONFIRMED.into())
}

/// O projeto gravado no `.pw.toml`, ou o equivalente noutra fonte, basta: a dependência está no
/// pack mesmo sem a resposta da loja.
#[test]
fn projeto_conhecido_sem_a_loja_atende_a_dependencia() {
    for projects in [
        &[(Source::Modrinth, "m-lib")][..],
        &[(Source::CurseForge, "1000"), (Source::Modrinth, "m-lib")],
    ] {
        for pass in [Pass::Quick, Pass::Complete] {
            let found = missing(pass, vec![user(), library(projects)]);
            assert!(found.is_empty(), "{projects:?}: {found:?}");
        }
    }
}

/// Um item que o Warden não ligou à loja do pedido pode ser a biblioteca: aviso, que não barra o
/// teste.
#[test]
fn item_sem_identificacao_faz_da_falta_um_aviso() {
    for projects in [&[][..], &[(Source::CurseForge, "1000")]] {
        let found = missing(Pass::Quick, vec![user(), library(projects)]);
        assert_eq!(found, [warning()], "{projects:?}");
    }
}

/// Quando todos os itens que poderiam ser a biblioteca são conhecidos, a falta continua erro.
#[test]
fn com_todos_os_itens_identificados_a_falta_continua_erro() {
    let mut known = library(&[]);
    known.api = Some(api_of(Source::CurseForge, "2000", None));
    let mut textures = library(&[]);
    textures.path = "resourcepacks/texturas.zip".into();
    for others in [
        vec![],
        vec![known],
        // Outro projeto da mesma loja, que só não respondeu.
        vec![library(&[(Source::Modrinth, "m-outra")])],
        // Um resource pack não é a biblioteca de um mod.
        vec![textures],
    ] {
        let found = missing(Pass::Quick, [vec![user()], others.clone()].concat());
        assert_eq!(found, [error()], "{others:?}");
    }
}

/// Com os jars lidos, o jar do mod mostra quem o atende: sem aviso à toa. E a falta de verdade é
/// erro, pela regra do jar.
#[test]
fn na_completa_o_jar_decide() {
    let user = jar_requires(user(), "lib");
    let found = missing(Pass::Complete, vec![user.clone(), library(&[])]);
    assert!(found.is_empty(), "{found:?}");

    let mut other = item("outra", Loader::NeoForge);
    other.path = "mods/outra.jar".into();
    let found = missing(Pass::Complete, vec![user.clone(), other.clone()]);
    assert!(found.contains(&error()), "{found:?}");

    // O item sem loja atende um pedido do jar; a loja declara dois projetos, e um falta.
    let mut two = user;
    let api = two.api.as_mut().unwrap();
    let mut second = api.relations[0].clone();
    second.project_id = "m-segunda".into();
    api.relations.push(second);
    let found = missing(Pass::Complete, vec![two, library(&[])]);
    assert_eq!(found, [warning(), warning()]);
}

/// Só a falta muda: um item conhecido sem os metadados não passa a contar como duplicado nem
/// como incompatível.
#[test]
fn projeto_sem_a_loja_nao_muda_duplicata_nem_incompativel() {
    let mut user = user();
    user.api.as_mut().unwrap().relations[0].kind = ApiRelationKind::Incompatible;
    let twin = library(&[(Source::Modrinth, "m-usuario"), (Source::Modrinth, "m-lib")]);
    assert!(quick(vec![user, twin]).is_empty());
}
