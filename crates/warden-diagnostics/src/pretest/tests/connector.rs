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

/// `fabric` é o nome antigo da Fabric API (`provides` do jar original).
#[test]
fn fabric_api_pedida_pelo_nome_antigo() {
    for (pack, connector, fabric_api) in packs() {
        let old = relating("antigo", "fabric", "required", "*");
        let missing = found(
            pack.clone(),
            vec![old.clone(), connector.clone(), fabric_api],
            "E_MISSING_DEP",
        );
        assert!(missing.is_empty(), "{missing:?}");
        let missing = found(pack, vec![old, connector], "E_MISSING_DEP");
        assert_eq!(missing.len(), 1, "{missing:?}");
    }
}

/// Um mod Fabric com uma relação com outro mod.
fn relating(id: &str, target: &str, kind: &str, range: &str) -> PackItem {
    let mut user = item(id, Loader::Fabric);
    user.jar.as_mut().unwrap().mods[0].dependencies.push(
        serde_json::from_value(json!({
            "id": target,
            "kind": kind,
            "range": {"dialect": "fabric", "predicates": [range]},
        }))
        .unwrap(),
    );
    user
}

/// Um mod Fabric embute a `minha-lib` numa versão, e o pack tem a nativa, `minha_lib`, noutra.
/// Os achados da regra para um terceiro mod Fabric, com os itens nas duas ordens.
fn with_two_copies(
    embedded: &str,
    native: &str,
    (kind, range): (&str, &str),
    rule: &str,
) -> [Vec<Finding>; 2] {
    let versioned = |id: &str, loader: Loader, version: &str| {
        let mut library = item(id, loader);
        library.jar.as_mut().unwrap().mods[0].version = Some(version.to_owned());
        library
    };
    let mut host = item("anfitriao", Loader::Fabric);
    host.jar
        .as_mut()
        .unwrap()
        .nested
        .push(warden_jarmeta::NestedJar {
            path: "META-INF/jars/minha-lib.jar".into(),
            declared_by: warden_jarmeta::DescriptorKind::FabricModJson,
            jarjar: None,
            metadata: versioned("minha-lib", Loader::Fabric, embedded)
                .jar
                .map(Box::new),
        });
    let mut items = vec![
        corpus("neoforge-1.21.1-connector"),
        host,
        versioned("minha_lib", Loader::NeoForge, native),
        relating("mod", "minha-lib", kind, range),
    ];
    let forward = found(neoforge_1211(), items.clone(), rule);
    items.reverse();
    [forward, found(neoforge_1211(), items, rule)]
}

/// A cópia embutida com o id exato não esconde a biblioteca nativa, que tem a outra grafia.
#[test]
fn copia_embutida_com_o_id_exato_nao_esconde_a_nativa() {
    for (relation, rule) in [
        (("required", ">=1.5"), "E_DEP_VERSION"),
        (("breaks", "<1.5"), "E_BREAKS"),
        (("conflicts", "<1.5"), "W_CONFLICTS"),
    ] {
        for findings in with_two_copies("1.0", "2.0", relation, rule) {
            assert!(findings.is_empty(), "{relation:?}: {findings:?}");
        }
    }
}

/// A nativa na faixa recusada é a acusada, mesmo com uma cópia boa embutida noutro mod.
#[test]
fn incompatibilidade_de_mod_fabric_confere_a_nativa() {
    for findings in with_two_copies("2.0", "1.0", ("breaks", "<1.5"), "E_BREAKS") {
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            findings[0].items().contains(&crate::ItemRef::Metafile {
                path: "mods/minha_lib.pw.toml".into()
            }),
            "{findings:?}"
        );
    }
}

/// A Fabric API original, do Fabric, que o Connector descarta: os jars reais das duas versões.
fn packs_with_original() -> [(PackContext, PackItem, PackItem, PackItem); 2] {
    let [neoforge, forge] = packs();
    [
        (
            neoforge.0,
            neoforge.1,
            neoforge.2,
            corpus("fabric-1.21.1-fabric-api"),
        ),
        (
            forge.0,
            forge.1,
            forge.2,
            corpus("fabric-1.20.1-fabric-api"),
        ),
    ]
}

fn paths(findings: &[Finding]) -> Vec<crate::ItemRef> {
    findings
        .iter()
        .flat_map(|finding| finding.items().to_vec())
        .collect()
}

fn reference(item: &PackItem) -> crate::ItemRef {
    crate::ItemRef::Metafile {
        path: item.path.clone(),
    }
}

fn adds_forgified() -> impl Fn(&crate::SuggestedFix) -> bool {
    |fix| {
        matches!(fix, crate::SuggestedFix::AddDependency { mod_id, .. }
            if mod_id == "forgified-fabric-api")
    }
}

/// A original não atende os mods Fabric: ela é acusada, a falta continua, e as duas correções
/// levam à Forgified.
#[test]
fn fabric_api_original_sem_a_forgified_e_acusada_e_nao_atende() {
    for (pack, connector, _, original) in packs_with_original() {
        let user = fabric_mod(&pack);
        let items = vec![user.clone(), connector, original.clone()];
        let loader = found(pack.clone(), items.clone(), "E_LOADER");
        assert_eq!(paths(&loader), [reference(&original)], "{loader:?}");
        assert_eq!(
            loader[0].title_key(),
            "diagnostico.achados.fabricApiOriginal"
        );
        assert!(loader[0].fixes().iter().any(adds_forgified()));
        assert!(
            loader[0]
                .fixes()
                .contains(&crate::SuggestedFix::RemoveItem {
                    item: reference(&original)
                })
        );
        let missing = found(pack, items, "E_MISSING_DEP");
        assert_eq!(paths(&missing), [reference(&user)], "{missing:?}");
        assert!(missing[0].fixes().iter().any(adds_forgified()));
    }
}

/// Com a Forgified no pack, a original é só um arquivo sem efeito: um aviso, que pede para remover.
#[test]
fn fabric_api_original_com_a_forgified_e_so_um_aviso() {
    for (pack, connector, forgified, original) in packs_with_original() {
        let items = vec![fabric_mod(&pack), connector, original.clone(), forgified];
        let loader = found(pack.clone(), items.clone(), "E_LOADER");
        assert_eq!(paths(&loader), [reference(&original)], "{loader:?}");
        assert_eq!(loader[0].severity(), crate::Severity::Warning);
        assert_eq!(
            loader[0].title_key(),
            "diagnostico.achados.fabricApiOriginalSobrando"
        );
        assert_eq!(
            loader[0].fixes(),
            [crate::SuggestedFix::RemoveItem {
                item: reference(&original)
            }]
        );
        let missing = found(pack, items, "E_MISSING_DEP");
        assert!(missing.is_empty(), "{missing:?}");
    }
}

/// Em cada loja, um mod que ela diz exigir a Fabric API original, a original e a Forgified.
/// `loaders`: as etiquetas do mod na loja.
fn from_stores(loaders: &[Loader]) -> [(PackItem, PackItem, PackItem); 2] {
    [
        (Source::Modrinth, "P7dR8mSH", "Aqlf1Shp"),
        (Source::CurseForge, "306612", "889079"),
    ]
    .map(|(source, original_id, forgified_id)| {
        let project = |name: &str, id: &str, loaders: &[Loader]| {
            let mut item = api_item(name, loaders.to_vec(), "1.21.1");
            let api = item.api.as_mut().unwrap();
            api.source = source;
            api.project_id = id.into();
            item
        };
        let mut user = project("continuity", "1IjD5062", loaders);
        user.api.as_mut().unwrap().relations = vec![ApiRelation {
            project_id: original_id.into(),
            kind: ApiRelationKind::Required,
            field: "dependencies".into(),
        }];
        (
            user,
            project("fabric-api", original_id, &[Loader::Fabric]),
            project("forgified-fabric-api", forgified_id, &[Loader::NeoForge]),
        )
    })
}

/// Os achados de erro da passagem rápida, só com os dados das lojas.
fn store_errors(mut items: Vec<PackItem>) -> Vec<Finding> {
    items.push(connector_from_store(
        Source::Modrinth,
        "u58R1TMW",
        Loader::NeoForge,
    ));
    let input = Input {
        pack: neoforge_1211(),
        items,
        pass: Pass::Quick,
    };
    let mut findings = analyze(&input).unwrap();
    findings.retain(|finding| finding.severity() == crate::Severity::Error);
    findings
}

/// A loja só conhece a relação com a original; quem atende o mod Fabric é a Forgified. Antes, com
/// ou sem a original sobrava um erro, e cada correção desfazia a outra. Um arquivo antigo da
/// CurseForge pode não ter etiqueta de loader.
#[test]
fn relacao_da_loja_com_a_fabric_api_e_atendida_pela_forgified() {
    for loaders in [&[Loader::Fabric, Loader::Quilt][..], &[]] {
        for (user, original, forgified) in from_stores(loaders) {
            let errors = store_errors(vec![user.clone(), forgified.clone()]);
            assert!(errors.is_empty(), "{errors:?}");
            let errors = store_errors(vec![user, original, forgified]);
            assert!(errors.is_empty(), "{errors:?}");
        }
    }
}

/// Sem a Forgified, a relação continua faltando, tenha o pack a original ou não, e a correção
/// adiciona a Forgified.
#[test]
fn relacao_da_loja_com_a_fabric_api_sem_a_forgified_aponta_para_ela() {
    for (user, original, _) in from_stores(&[Loader::Fabric]) {
        for others in [vec![], vec![original]] {
            let mut errors = store_errors([vec![user.clone()], others].concat());
            errors.retain(|finding| finding.rule().as_str() == "E_MISSING_DEP");
            assert_eq!(paths(&errors), [reference(&user)], "{errors:?}");
            assert!(errors[0].fixes().iter().all(adds_forgified()), "{errors:?}");
        }
    }
}

/// O que não passa pelo Connector segue a relação como a loja a declara: um mod nativo, também
/// quando o arquivo dele serve aos dois loaders, e qualquer mod num pack Fabric.
#[test]
fn relacao_da_loja_com_a_fabric_api_fora_do_connector_nao_muda() {
    for (user, original, _) in from_stores(&[Loader::Fabric, Loader::NeoForge]) {
        let target = original.api.as_ref().unwrap().project_id.clone();
        let errors = store_errors(vec![user.clone()]);
        assert!(
            matches!(errors[0].fixes(), [crate::SuggestedFix::AddDependency { mod_id, .. }]
                if *mod_id == target),
            "{errors:?}"
        );
        let mut pack = neoforge_1211();
        pack.loader = Loader::Fabric;
        assert!(quick_rules(pack.clone(), vec![user.clone(), original]).is_empty());
        assert_eq!(quick_rules(pack, vec![user]), ["E_MISSING_DEP"]);
    }
}

/// Um mod Fabric que embute a original não é de outro loader, e a cópia não atende ninguém (nem o
/// que vem dentro dela). Um módulo que ele embute direto o Connector carrega.
#[test]
fn fabric_api_original_embutida_nao_e_acusada_nem_atende() {
    for (pack, connector, _, original) in packs_with_original() {
        let nested = |path: &str, item: PackItem| warden_jarmeta::NestedJar {
            path: path.into(),
            declared_by: warden_jarmeta::DescriptorKind::FabricModJson,
            jarjar: None,
            metadata: item.jar.map(Box::new),
        };
        let mut host = item("anfitriao", Loader::Fabric);
        let jars = &mut host.jar.as_mut().unwrap().nested;
        jars.push(nested("META-INF/jars/fabric-api.jar", original));
        jars.push(nested(
            "META-INF/jars/modulo.jar",
            item("fabric-modulo-v1", Loader::Fabric),
        ));
        let items = vec![
            host,
            connector,
            relating("completo", "fabric-api", "required", "*"),
            relating("base", "fabric-api-base", "required", "*"),
            relating("modular", "fabric-modulo-v1", "required", "*"),
        ];
        let loader = found(pack.clone(), items.clone(), "E_LOADER");
        assert!(loader.is_empty(), "{loader:?}");
        let missing = found(pack, items.clone(), "E_MISSING_DEP");
        assert_eq!(
            paths(&missing),
            [reference(&items[2]), reference(&items[3])],
            "{missing:?}"
        );
    }
}

/// Antes de baixar os jars, a original é reconhecida pelo projeto na loja; e, com o jar, as duas
/// provas ficam num achado só.
#[test]
fn fabric_api_original_pela_loja() {
    for (source, project) in [
        (Source::Modrinth, "P7dR8mSH"),
        (Source::CurseForge, "306612"),
    ] {
        let mut original = corpus("fabric-1.21.1-fabric-api");
        let mut api = api_item("fabric-api", vec![Loader::Fabric], "1.21.1").api;
        if let Some(api) = &mut api {
            api.source = source;
            api.project_id = project.into();
        }
        original.api = api;
        let connector = connector_from_store(Source::Modrinth, "u58R1TMW", Loader::NeoForge);
        let items = vec![original.clone(), connector];
        for (pass, evidence) in [(Pass::Quick, 1), (Pass::Complete, 2)] {
            let input = Input {
                pack: neoforge_1211(),
                items: items.clone(),
                pass,
            };
            let mut loader = analyze(&input).unwrap();
            loader.retain(|finding| finding.rule().as_str() == "E_LOADER");
            assert_eq!(paths(&loader), [reference(&original)], "{loader:?}");
            assert_eq!(loader[0].evidence().len(), evidence, "{loader:?}");
        }
    }
}

/// Num pack Fabric, a original é a certa.
#[test]
fn fabric_api_original_num_pack_fabric_atende() {
    let mut pack = neoforge_1211();
    pack.loader = Loader::Fabric;
    pack.loader_version = "0.16.14".into();
    let items = vec![fabric_mod(&pack), corpus("fabric-1.21.1-fabric-api")];
    for rule in ["E_LOADER", "E_MISSING_DEP"] {
        let findings = found(pack.clone(), items.clone(), rule);
        assert!(findings.is_empty(), "{findings:?}");
    }
}

/// Um mod do próprio loader que pede a `fabric_api` num pack com o Connector: a original o
/// Connector não carrega, então a correção também é a Forgified. Sem o Connector, fica o id.
#[test]
fn mod_do_loader_que_pede_a_fabric_api_com_o_connector_aponta_para_a_forgified() {
    for (pack, connector, _) in packs() {
        let mut user = item("meumod", pack.loader);
        user.jar.as_mut().unwrap().mods[0].dependencies.push(
            serde_json::from_value(json!({
                "id": "fabric_api",
                "kind": "required",
                "range": {"dialect": "maven", "spec": "[0,)"},
            }))
            .unwrap(),
        );
        let missing = found(pack.clone(), vec![user.clone(), connector], "E_MISSING_DEP");
        assert!(
            missing[0].fixes().iter().all(adds_forgified()),
            "{missing:?}"
        );

        let missing = found(pack, vec![user], "E_MISSING_DEP");
        assert!(
            matches!(missing[0].fixes(), [crate::SuggestedFix::AddDependency { mod_id, .. }]
                if mod_id == "fabric_api"),
            "{missing:?}"
        );
    }
}
