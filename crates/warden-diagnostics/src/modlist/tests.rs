use std::collections::BTreeMap;

use super::*;
use crate::RedactionProfile;
use crate::player_redact::{redact, redactor};

const TABLE: &str = "\tMinecraft Version: 1.20.1\n\tMod List: \n";
const END: &str = "\tForge: net.minecraftforge:47.4.0\n";

fn row(file: &str, id: &str, version: &str) -> String {
    format!(
        "\t\t{file:<50.50}|{id:<30.30}|{id:<30.30}|{version:<20.20}|DONE      |Manifest: NOSIGNATURE\n"
    )
}

fn release(version: &str) -> Release {
    Release {
        version: version.to_owned(),
        published: None,
        minecraft: "1.20.1".to_owned(),
        loader: Some(LogLoader::Forge),
        outdated: false,
    }
}

fn saved(filename: &str, modules: &[(&str, &str)]) -> SavedMod {
    let jar = if modules.is_empty() {
        JarMods::Unread
    } else {
        JarMods::Listed(
            modules
                .iter()
                .map(|(id, version)| ((*id).to_owned(), Some((*version).to_owned())))
                .collect::<BTreeMap<_, _>>(),
        )
    };
    SavedMod {
        name: filename.to_owned(),
        filename: filename.to_owned(),
        optional: false,
        jar,
    }
}

fn candidate(version: &str, mods: Vec<SavedMod>) -> Candidate {
    Candidate {
        release: release(version),
        pack_sha256: std::iter::once(format!("hash-{version}")).collect(),
        mods: Some(mods),
        embedded: Embedded::default(),
    }
}

/// Um pack com as versões dadas, da mais nova para a mais antiga.
fn history(candidates: Vec<Candidate>) -> History {
    History {
        current: candidates
            .first()
            .map(|candidate| candidate.release.clone()),
        candidates,
        ..History::default()
    }
}

fn files(names: &[&str]) -> ModList {
    let rows: Vec<String> = names
        .iter()
        .map(|name| format!("[main/INFO]: Found mod file {name} of type MOD with provider x\n"))
        .collect();
    extract(&rows.concat())
}

fn numbered(range: std::ops::Range<u32>) -> Vec<String> {
    range.map(|n| format!("mod{n}x-1.0.jar")).collect()
}

#[test]
fn packwiz_json_do_instalador() {
    let list = extract(include_str!("../../tests/corpus-player/packwiz.json"));
    assert_eq!(list.pack_sha256.as_deref(), Some("a".repeat(64).as_str()));
    assert_eq!(list.origin, ListOrigin::Installer);
    let names: Vec<_> = list.mods.iter().map(ListedMod::label).collect();
    // Só o que foi instalado neste lado: sem o opcional desligado, o do servidor e a config.
    assert_eq!(names, ["create-1.20.1-6.0.8.jar"]);
    // Um JSON qualquer não é um packwiz.json.
    assert_eq!(extract("{\"a\": 1}"), ModList::default());
}

#[test]
fn formatos_antigos_montados() {
    // Forge 1.14.
    let list = extract(
        "\tMinecraft Version: 1.14.4\n\tMod List: \n\
         \t\tclient-extra.jar Minecraft {minecraft@1.14.4 DONE}\n\
         \t\tjei-1.14.4-6.0.0.jar Just Enough Items {jei@6.0.0 DONE}\n\
         \t\tforge-1.14.4-28.2.0-universal.jar Forge {forge@28.2.0 DONE}\n\tFML: 28.2\n\tForge: net.minecraftforge:28.2.0\n",
    );
    assert_eq!(list.mods.len(), 1);
    assert_eq!(list.mods[0].id.as_deref(), Some("jei"));
    assert_eq!(list.mods[0].version.as_deref(), Some("6.0.0"));
    assert_eq!(list.mods[0].name.as_deref(), Some("Just Enough Items"));

    // Fabric Loader 0.11: tudo numa linha.
    let list = extract(
        "[10:00:00] [main/INFO]: [FabricLoader] Loading 4 mods: minecraft@1.16.5, java@8, fabricloader@0.11.1, lithium@0.6.0\n",
    );
    assert_eq!(list.loader, Some(LogLoader::Fabric));
    assert_eq!(list.mods.len(), 1);
    assert!(!list.truncated);

    // `via`: o mod veio dentro de outro.
    let list = extract(
        "[main/INFO]: Loading 2 mods:\n\t- fabric 0.42.0+1.16\n\t- fabric-api-base 0.3.0 via fabric\n[main/INFO]: fim\n",
    );
    assert_eq!(
        list.mods.iter().map(|m| m.nested).collect::<Vec<_>>(),
        [false, true]
    );
}

#[test]
fn lista_cortada() {
    let whole = format!("{TABLE}{}{END}", row("a-1.jar", "a", "1"));
    assert!(!extract(&whole).truncated);
    let cut = format!("{TABLE}{}", row("a-1.jar", "a", "1"));
    assert!(extract(&cut).truncated);
    let legacy = "FML: MCP 9.42 Powered by Forge 14.23.5.2860 3 mods loaded, 3 mods active\n\
                  | LCHIJA | a | 1 | a-1.jar | None |\n";
    assert!(extract(legacy).truncated);
    assert!(extract("[main/INFO]: Loading 142 mods:\n\t- lithium 0.6.0\n").truncated);
    let versions = history(vec![candidate("1.0.0", vec![saved("a-1.jar", &[])])]);
    assert_eq!(compare(&extract(&cut), &versions), Verdict::Incomplete);
}

#[test]
fn juntar_arquivos_do_mesmo_travamento() {
    let manifest = extract(include_str!("../../tests/corpus-player/packwiz.json"));
    let ids = extract("[main/INFO]: Loading 2 mods:\n\t- lithium 0.6.0\n\t- optifabric 1.0\nx\n");
    let mut list = manifest.clone();
    list.merge(ids.clone());
    assert_eq!(list.pack_sha256, manifest.pack_sha256);
    assert_eq!(
        list.mods, ids.mods,
        "a lista do jogo vale antes da do instalador"
    );
    let mut other_order = ids;
    other_order.merge(manifest);
    assert_eq!(other_order.mods, list.mods);
    assert_eq!(other_order.pack_sha256, list.pack_sha256);
}

/// CA-T30-05: a máscara do mclo.gs e os pontos trocados do Crash Assistant não são diferença.
#[test]
fn ca_t30_05_versao_mascarada_conta_como_escondida() {
    let text = format!(
        "{TABLE}{}{}{}{}{END}",
        row("sodium-0.5.jar", "sodium", "0.5"),
        row("jei-1.20.1-**.**.**.**.jar", "jei", "**.**.**.**"),
        row("fnp-1∙20∙1.jar", "fnp", "1∙20∙1"),
        row("lithium-1.jar", "lithium", "1"),
    );
    let list = extract(&text);
    assert_eq!(list.mods.iter().filter(|listed| listed.hidden).count(), 2);
    let pack = |jei: &str, fnp: &str| {
        vec![
            saved("sodium-0.5.jar", &[]),
            saved(jei, &[]),
            saved(fnp, &[]),
            saved("lithium-1.jar", &[]),
        ]
    };
    let versions = history(vec![candidate(
        "1.0.0",
        pack("jei-1.20.1-15.20.0.106.jar", "fnp-1.20.1.jar"),
    )]);
    let Verdict::Identified { comparison } = compare(&list, &versions) else {
        panic!("{:?}", compare(&list, &versions));
    };
    assert_eq!(
        (comparison.matched, comparison.agreeing(), comparison.total),
        (2, 4, 4)
    );
    assert_eq!(comparison.hidden.len(), 2);

    // Só com o id: a versão também está escondida.
    let by_id = history(vec![candidate(
        "1.0.0",
        vec![
            saved("sodium-0.5.jar", &[]),
            saved("outro-nome.jar", &[("jei", "15.20.0.106")]),
            saved("mais-um.jar", &[("fnp", "1.20.1")]),
            saved("lithium-1.jar", &[]),
        ],
    )]);
    assert!(matches!(compare(&list, &by_id), Verdict::Identified { .. }));

    // Com quase tudo escondido, não dá para concluir nada.
    let hidden = extract(&format!(
        "{TABLE}{}{}{END}",
        row("jei-1.20.1-**.**.**.**.jar", "jei", "**.**.**.**"),
        row("fnp-1∙20∙1.jar", "fnp", "1∙20∙1"),
    ));
    let versions = history(vec![candidate(
        "1.0.0",
        vec![
            saved("jei-1.20.1-15.20.0.106.jar", &[]),
            saved("fnp-1.20.1.jar", &[]),
        ],
    )]);
    assert_eq!(compare(&hidden, &versions), Verdict::Incomplete);
}

/// O crash report do Forge corta o arquivo em 50 letras, o id em 30 e a versão em 20.
#[test]
fn nomes_cortados_pela_coluna_do_forge() {
    let file = "adaptive_performance_tweaks_player_1.20.1-11.5.0-final.jar";
    let id = "adaptive_performance_tweaks_player";
    let version = "1.20.1-11.5.0-final-longa";
    let list = extract(&format!("{TABLE}{}{END}", row(file, id, version)));
    for pack in [saved(file, &[]), saved("renomeado.jar", &[(id, version)])] {
        let versions = history(vec![candidate("1.0.0", vec![pack])]);
        assert!(matches!(
            compare(&list, &versions),
            Verdict::Identified { .. }
        ));
    }
    // A máscara muda a largura do nome cortado.
    let masked =
        "\t\tatributos-forge-**.**.**.**+1.20.1.ja|Nome |atributos |**.**.**.**+1.20.1 |DONE |x\n";
    let list = extract(&format!("{TABLE}{masked}{END}"));
    let compared = compare(
        &list,
        &history(vec![candidate(
            "1.0.0",
            vec![
                saved("atributos-forge-1.4.0.4+1.20.1.jar", &[]),
                saved("outro.jar", &[]),
            ],
        )]),
    );
    // Achado, mas escondido: sozinho não basta para concluir.
    assert_eq!(compared, Verdict::Incomplete);
}

/// CA-T30-03: 12 de 128 não é deste pack, e nenhuma versão é escolhida.
#[test]
fn ca_t30_03_pack_desconhecido() {
    let pack = numbered(0..128);
    let mut player = numbered(0..12);
    player.extend(numbered(500..560));
    let list = files(&player.iter().map(String::as_str).collect::<Vec<_>>());
    let mods = |count: usize| pack[..count].iter().map(|name| saved(name, &[])).collect();
    let versions = history(vec![
        candidate("1.1.0", mods(128)),
        candidate("1.0.0", mods(100)),
    ]);
    let verdict = compare(&list, &versions);
    let Verdict::OtherPack { closest } = &verdict else {
        panic!("{verdict:?}");
    };
    assert_eq!((closest.agreeing(), closest.total), (12, 100));
    assert_eq!(verdict.release(), None);
}

#[test]
fn limiares() {
    let names = numbered(0..10);
    let versions = history(vec![candidate(
        "1.0.0",
        names.iter().map(|name| saved(name, &[])).collect(),
    )]);
    let player = |count: usize| {
        let names: Vec<&str> = names[..count].iter().map(String::as_str).collect();
        compare(&files(&names), &versions)
    };
    assert!(matches!(player(10), Verdict::Identified { .. }));
    assert!(matches!(player(9), Verdict::Near { .. }));
    assert!(matches!(player(8), Verdict::Unsure { .. }));
    assert_eq!(player(8).release(), None);
    assert!(matches!(player(5), Verdict::Unsure { .. }));
    assert!(matches!(player(4), Verdict::OtherPack { .. }));
}

/// CA-T30-03: outro Minecraft ou loader, log sem lista e pack sem versões.
#[test]
fn ca_t30_03_sem_comparacao_possivel() {
    let mut versions = history(vec![candidate("1.0.0", vec![saved("a-1.jar", &[])])]);
    assert_eq!(
        compare(&extract("Setting user: x\n"), &versions),
        Verdict::Incomplete
    );
    versions.candidates.clear();
    let other = extract("\tMinecraft Version: 1.21.1\n\tNeoForge: 21.1.1\n");
    assert_eq!(
        compare(&other, &versions),
        Verdict::OtherContext {
            minecraft: Some("1.21.1".to_owned()),
            loader: Some(LogLoader::NeoForge),
        }
    );
    // As versões do mesmo Minecraft e loader existem, mas estão ilegíveis.
    let same = extract("\tMinecraft Version: 1.20.1\n\tForge: 47.4.0\n");
    assert_eq!(compare(&same, &versions), Verdict::Incomplete);
    assert_eq!(compare(&other, &History::default()), Verdict::NoVersions);
}

#[test]
fn diferencas_opcionais_e_embutidos() {
    let mut optional = saved("minimapa-1.jar", &[]);
    optional.optional = true;
    let mut library = saved("biblioteca.jar", &[]);
    library.jar = JarMods::Unlisted;
    let mut version = candidate(
        "1.0.0",
        vec![
            saved("Create-1.20.1-6.0.8.jar", &[]),
            saved("sodium-0.5.jar", &[]),
            saved("lithium-1.jar", &[]),
            saved("ferritecore-1.jar", &[]),
            optional,
            library,
        ],
    );
    version
        .embedded
        .files
        .insert("mixinextras-0.4.jar".to_owned());
    let versions = history(vec![version]);
    // O opcional desligado e o embutido não são diferença.
    let list = files(&[
        "create-1.20.1-6.0.8.jar",
        "sodium-0.5.jar",
        "lithium-1.jar",
        "ferritecore-1.jar",
        "MixinExtras-0.4.jar",
    ]);
    let Verdict::Identified { comparison } = compare(&list, &versions) else {
        panic!("{:?}", compare(&list, &versions));
    };
    assert_eq!(comparison.optional_off, ["minimapa-1.jar"]);
    assert_eq!(comparison.total, 4);

    let list = files(&[
        "create-1.20.1-6.0.6.jar",
        "sodium-0.5.jar",
        "ferritecore-1.jar",
        "OptiFine_1.20.1_HD_U_I6.jar",
    ]);
    let Verdict::Unsure { comparison } = compare(&list, &versions) else {
        panic!("{:?}", compare(&list, &versions));
    };
    assert_eq!(comparison.changed.len(), 1);
    assert_eq!(comparison.changed[0].player, "create-1.20.1-6.0.6.jar");
    assert_eq!(comparison.changed[0].pack, "Create-1.20.1-6.0.8.jar");
    assert_eq!(comparison.missing, ["lithium-1.jar"]);
    assert_eq!(comparison.extra[0].label(), "OptiFine_1.20.1_HD_U_I6.jar");
}

/// Versões que o log não distingue: vale a publicada, e as outras são ditas.
#[test]
fn versoes_com_os_mesmos_mods() {
    let mods = || vec![saved("a-1.jar", &[])];
    let mut published = candidate("1.1.0", mods());
    published.release.published = Some("2026-12-01T10:00:00-03:00".to_owned());
    let versions = history(vec![
        candidate("1.2.0", mods()),
        published,
        candidate("1.0.0", mods()),
    ]);
    let Verdict::Identified { comparison } = compare(&files(&["a-1.jar"]), &versions) else {
        panic!("deveria identificar");
    };
    assert_eq!(comparison.release.version, "1.1.0");
    let tied: Vec<_> = comparison
        .tied
        .iter()
        .map(|other| other.version.as_str())
        .collect();
    assert_eq!(tied, ["1.2.0", "1.0.0"]);
}

/// O Fabric só diz ids: sem os jars, o mod não pode ser dado como faltando.
#[test]
fn fabric_sem_os_jars_no_cache() {
    let list = extract(
        "[main/INFO]: Loading 4 mods:\n\t- lithium 0.6.0\n\t- sodium 0.5\n\t   \\-- fabric-api-base 1.0\n\t- extra 1\n[main/INFO]: x\n",
    );
    let known = |id: &str, version: &str| saved(&format!("{id}.jar"), &[(id, version)]);
    let versions = history(vec![candidate(
        "1.0.0",
        vec![
            known("lithium", "0.6.0"),
            known("sodium", "0.5"),
            // Também solto na pasta: o Fabric carregou a cópia embutida no Sodium.
            known("fabric-api-base", "1.0"),
            saved("nao-lido.jar", &[]),
        ],
    )]);
    let Verdict::Near { comparison } = compare(&list, &versions) else {
        panic!("{:?}", compare(&list, &versions));
    };
    assert_eq!(comparison.unverified, ["nao-lido.jar"]);
    assert_eq!((comparison.matched, comparison.total), (3, 3));
    assert!(comparison.missing.is_empty());
    assert_eq!(comparison.extra.len(), 1);
}

#[test]
fn hash_do_packwiz_json_e_exato() {
    let versions = history(vec![
        candidate("1.1.0", vec![saved("a-1.jar", &[])]),
        candidate("1.0.0", vec![saved("a-1.jar", &[])]),
    ]);
    let mut list = files(&["a-1.jar", "optifine.jar"]);
    list.pack_sha256 = Some("hash-1.0.0".to_owned());
    let Verdict::Exact {
        release,
        comparison,
    } = compare(&list, &versions)
    else {
        panic!("deveria ser exata");
    };
    assert_eq!(release.version, "1.0.0");
    assert_eq!(comparison.map(|comparison| comparison.extra.len()), Some(1));
}

/// A lista como o Warden a lê de verdade: da cópia redigida.
fn from_player(text: &str) -> ModList {
    let redactor = redactor(&[text], RedactionProfile::new()).unwrap();
    extract(&redact(text, &redactor).unwrap())
}

fn fabric_log(mods: &[(&str, &str)]) -> String {
    let rows: Vec<String> = mods
        .iter()
        .map(|(id, version)| format!("\t- {id} {version}\n"))
        .collect();
    format!(
        "[10:00:00] [main/INFO]: Loading {} mods:\n{}[10:00:01] [main/INFO]: x\n",
        mods.len(),
        rows.concat()
    )
}

fn fabric_pack(mods: &[(&str, &str)]) -> History {
    let mods = mods
        .iter()
        .map(|(id, version)| saved(&format!("{id}-{version}.jar"), &[(id, version)]))
        .collect();
    let mut history = history(vec![candidate("1.0.0", mods)]);
    for release in history
        .current
        .iter_mut()
        .chain(history.candidates.iter_mut().map(|c| &mut c.release))
    {
        release.loader = Some(LogLoader::Fabric);
    }
    history
}

/// Revisão, achado 1: o `jei` do jogador tem outra versão, e isso é uma diferença.
#[test]
fn versao_de_quatro_numeros_diferente_e_diferenca() {
    let list = from_player(&fabric_log(&[
        ("jei", "15.2.0.20"),
        ("a", "1"),
        ("b", "1"),
        ("c", "1"),
    ]));
    let versions = fabric_pack(&[("jei", "15.2.0.27"), ("a", "1"), ("b", "1"), ("c", "1")]);
    let Verdict::Unsure { comparison } = compare(&list, &versions) else {
        panic!("{:?}", compare(&list, &versions));
    };
    assert_eq!(comparison.changed.len(), 1);
    assert_eq!(comparison.changed[0].player, "15.2.0.20");
    assert_eq!(comparison.changed[0].pack, "15.2.0.27");
}

/// Revisão, achado 2: o nome do jogador dentro do id de um mod.
#[test]
fn nome_do_jogador_dentro_do_id_de_um_mod() {
    let mods = [
        ("alexsmobs", "1.22.9"),
        ("alexscaves", "2.0.2"),
        ("stevescarts", "3.1"),
    ];
    for player in ["Alex", "Steve", "Inventada"] {
        let text = format!("Setting user: {player}\n{}", fabric_log(&mods));
        let list = from_player(&text);
        let verdict = compare(&list, &fabric_pack(&mods));
        let Verdict::Identified { comparison } = &verdict else {
            panic!("{player}: {verdict:?}");
        };
        assert_eq!((comparison.matched, comparison.total), (3, 3), "{player}");
        assert!(comparison.hidden.is_empty(), "a versão está à vista");

        // Outra versão do mesmo mod continua sendo diferença.
        let mut newer = mods;
        newer[0].1 = "1.23.0";
        newer[2].1 = "3.2";
        let verdict = compare(&list, &fabric_pack(&newer));
        let Verdict::OtherPack { closest } = &verdict else {
            panic!("{player}: {verdict:?}");
        };
        assert_eq!(closest.changed.len(), 2, "{player}: {closest:?}");
        assert!(closest.extra.is_empty() && closest.missing.is_empty());
    }
}

/// O mesmo no Forge, em que o nome do arquivo também perde um pedaço, com e sem o jar no cache.
#[test]
fn nome_do_jogador_dentro_do_arquivo_de_um_mod() {
    let text = format!(
        "Setting user: Steve\n{TABLE}{}{}{END}",
        row("stevescarts-1.20.1-3.1.jar", "stevescarts", "3.1"),
        row("a-1.jar", "a", "1"),
    );
    let list = from_player(&text);
    let modules: [&[(&str, &str)]; 2] = [&[], &[("stevescarts", "3.1")]];
    for modules in modules {
        let pack = |file: &str, modules: &[(&str, &str)]| {
            history(vec![candidate(
                "1.0.0",
                vec![saved(file, modules), saved("a-1.jar", &[])],
            )])
        };
        let versions = pack("stevescarts-1.20.1-3.1.jar", modules);
        let Verdict::Identified { comparison } = compare(&list, &versions) else {
            panic!("{:?}", compare(&list, &versions));
        };
        assert_eq!((comparison.matched, comparison.total), (2, 2));
    }
    let versions = history(vec![candidate(
        "1.0.0",
        vec![
            saved("StevesCarts-1.20.1-3.2.jar", &[]),
            saved("a-1.jar", &[]),
        ],
    )]);
    let Verdict::Unsure { comparison } = compare(&list, &versions) else {
        panic!("{:?}", compare(&list, &versions));
    };
    assert_eq!(comparison.changed.len(), 1);
    assert!(comparison.extra.is_empty() && comparison.missing.is_empty());
}

/// Revisão, achado 4: o jar solto do jogador é a mais, mesmo com o id embutido num mod do pack.
#[test]
fn jar_solto_com_id_embutido_e_a_mais() {
    let create = "create-1.20.1-6.0.8.jar";
    let inner = "flywheel-forge-1.20.1-com-um-nome-comprido-de-verdade-1.0.7.jar";
    let mut version = candidate("1.0.0", vec![saved(create, &[("create", "6.0.8")])]);
    version.embedded.files.insert(inner.to_owned());
    version.embedded.ids.insert("flywheel".to_owned());
    let versions = history(vec![version]);
    let with = |file: &str| {
        let list = extract(&format!(
            "{TABLE}{}{}{END}",
            row(create, "create", "6.0.8"),
            row(file, "flywheel", "0.6.11"),
        ));
        compare(&list, &versions)
    };
    // O embutido, com o nome que o Forge corta em 50 letras.
    assert!(matches!(with(inner), Verdict::Identified { .. }));
    let Verdict::Near { comparison } = with("flywheel-forge-0.6.11.jar") else {
        panic!("{:?}", with("flywheel-forge-0.6.11.jar"));
    };
    assert_eq!(comparison.extra.len(), 1);
    assert_eq!(comparison.extra[0].label(), "flywheel");
}

/// Revisão, achado 5: a linha do `OptiFine` tem arquivo, mas a lista do Fabric só tem ids.
#[test]
fn optifine_no_fabric_nao_faz_o_jar_nao_lido_faltar() {
    let text = "\tMinecraft Version: 1.20.1\n\tFabric Mods: \n\
                \t\ta: A 1\n\t\tb: B 1\n\t\toptifabric: OptiFabric 1.14\n\
                \tOptiFine Version: OptiFine_1.20.1_HD_U_I6\n";
    let list = extract(text);
    assert_eq!(list.mods.len(), 4);
    let mut versions = fabric_pack(&[("a", "1"), ("b", "1"), ("optifabric", "1.14")]);
    assert!(matches!(compare(&list, &versions), Verdict::Near { .. }));
    for saved in versions.candidates[0].mods.iter_mut().flatten() {
        saved.jar = JarMods::Unread;
    }
    assert_eq!(compare(&list, &versions), Verdict::Incomplete);
}

/// Revisão, achado 8: até o Fabric Loader 0.11 a lista é uma linha só, por maior que seja.
#[test]
fn lista_de_uma_linha_muito_comprida() {
    let mods: Vec<String> = (0..900)
        .map(|n| format!("um-mod-de-nome-comprido-{n}@1.{n}.0"))
        .collect();
    let list = extract(&format!(
        "[10:00:00] [main/INFO]: [FabricLoader] Loading 900 mods: {}\n",
        mods.join(", ")
    ));
    assert_eq!(list.mods.len(), 900);
    assert!(!list.truncated);
    // Outra linha comprida continua fora.
    let noise = format!("Mods:\n[x] {}\n", "a".repeat(20_000));
    assert!(extract(&noise).mods.is_empty());
}
