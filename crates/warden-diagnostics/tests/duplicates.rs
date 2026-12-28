//! W-09: a análise dos itens repetidos com a leitura de jars reais (CA-T32-01 a 03).
//!
//! As leituras vêm do corpus da `warden-jarmeta` (`tests/corpus-materials/`, origem anotada em
//! `corpus.json` e `FIXTURES.md`): são o que o leitor tira de cada jar, conferido contra o jar
//! real pelo teste de rede de lá.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

use std::io::{Cursor, Write as _};
use std::path::{Path, PathBuf};

use warden_diagnostics::duplicates::{
    DuplicatesInput, DuplicatesReport, MaterialConfidence, MaterialEvidence, OreUnification,
    PackMod, RepeatedMaterial, UnifierSolution, analyze,
};
use warden_jarmeta::index::sha256_hex;
use warden_jarmeta::materials::{
    DeclaredMod, ItemName, ItemTag, JarMaterials, MATERIALS_FORMAT, MaterialKind, NameSource,
    OreFeature, OreSource, read_materials,
};
use warden_jarmeta::{Limits, Loader};

fn reading(name: &str) -> JarMaterials {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../warden-jarmeta/tests/corpus-materials/leituras")
        .join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Um jar do Forge montado aqui, com o mod `id` e estes arquivos.
fn jar_bytes(id: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let descriptor = format!(
        "modLoader=\"javafml\"\nloaderVersion=\"[1,)\"\nlicense=\"MIT\"\n[[mods]]\nmodId=\"{id}\"\nversion=\"1.0\"\n"
    );
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let descriptor = ("META-INF/mods.toml", descriptor.as_bytes());
    for (name, content) in std::iter::once(&descriptor).chain(files) {
        zip.start_file(*name, options).expect("entrada");
        zip.write_all(content).expect("entrada");
    }
    zip.finish().expect("zip").into_inner()
}

fn read_bytes(bytes: &[u8]) -> JarMaterials {
    read_materials(bytes, sha256_hex(bytes), &Limits::default()).expect("jar legível")
}

/// A leitura de um jar do Forge montado aqui, com o mod `id` e estes arquivos.
fn jar(id: &str, files: &[(&str, &str)]) -> JarMaterials {
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .collect();
    read_bytes(&jar_bytes(id, &files))
}

/// `(nome mostrado, leitura)` de cada mod.
type Mods = Vec<(&'static str, JarMaterials)>;

fn real(mods: &[(&'static str, &str)]) -> Mods {
    mods.iter()
        .map(|(name, file)| (*name, reading(file)))
        .collect()
}

fn run_with(minecraft: &str, loader: Loader, mods: &Mods, roots: &[PathBuf]) -> DuplicatesReport {
    let items: Vec<String> = mods
        .iter()
        .map(|(name, _)| format!("mods/{name}"))
        .collect();
    let mods: Vec<PackMod<'_>> = mods
        .iter()
        .zip(&items)
        .map(|((name, materials), item)| PackMod {
            item,
            name,
            project_id: None,
            materials: Some(materials),
        })
        .collect();
    analyze(&DuplicatesInput {
        minecraft,
        loader,
        mods: &mods,
        config_roots: roots,
    })
    .expect("dados válidos")
}

fn run(minecraft: &str, loader: Loader, mods: &Mods) -> DuplicatesReport {
    run_with(minecraft, loader, mods, &[])
}

fn material<'r>(report: &'r DuplicatesReport, id: &str) -> &'r RepeatedMaterial {
    let found = report.materials.iter().find(|m| m.id == id);
    found.unwrap_or_else(|| {
        let ids: Vec<&str> = report.materials.iter().map(|m| m.id.as_str()).collect();
        panic!("{id} não está em {ids:?}")
    })
}

/// `mod: id (minério)` de cada linha.
fn lines(material: &RepeatedMaterial) -> Vec<String> {
    material
        .mods
        .iter()
        .map(|m| {
            let ore = match m.ore {
                Some(MaterialConfidence::Certain) => "gera minério",
                Some(MaterialConfidence::Probable) => "provavelmente gera minério",
                None => "só item",
            };
            format!("{}: {} ({ore})", m.name, m.item_id)
        })
        .collect()
}

const MEKANISM_120: (&str, &str) = ("Mekanism", "forge-1.20.1-mekanism");
const THERMAL_120: (&str, &str) = ("Thermal Foundation", "forge-1.20.1-thermal-foundation");
const IE_120: (&str, &str) = (
    "Immersive Engineering",
    "forge-1.20.1-immersive-engineering",
);
const AU_120: (&str, &str) = ("AlmostUnified", "forge-1.20.1-almostunified");
const MEKANISM_121: (&str, &str) = ("Mekanism", "neoforge-1.21.1-mekanism");
const IE_121: (&str, &str) = (
    "Immersive Engineering",
    "neoforge-1.21.1-immersive-engineering",
);
const AU_121: (&str, &str) = ("AlmostUnified", "neoforge-1.21.1-almostunified");
const TECH_REBORN: (&str, &str) = ("Tech Reborn", "fabric-1.20.1-techreborn");
const MODERN: (&str, &str) = (
    "Modern Industrialization",
    "fabric-1.20.1-modern-industrialization",
);
const MEKANISM_112: (&str, &str) = ("Mekanism", "forge-1.12.2-mekanism");
const THERMAL_112: (&str, &str) = ("Thermal Foundation", "forge-1.12.2-thermal-foundation");

#[test]
fn ca_t32_01_estanho_repetido_no_forge_1_20_1() {
    let report = run(
        "1.20.1",
        Loader::Forge,
        &real(&[MEKANISM_120, THERMAL_120, IE_120]),
    );
    let tin = material(&report, "tin");
    assert_eq!(tin.name, "Estanho");
    assert_eq!(tin.kind, MaterialKind::Ingot);
    assert_eq!(
        lines(tin),
        [
            "Mekanism: mekanism:ingot_tin (gera minério)",
            "Thermal Foundation: thermal:tin_ingot (gera minério)",
        ]
    );
    assert_eq!((tin.item_mods, tin.ore_mods), (2, 2));
    assert_eq!(tin.confidence, MaterialConfidence::Certain);
    assert_eq!(
        tin.evidence,
        MaterialEvidence::Tag {
            tags: vec!["forge:ingots/tin".to_owned()],
            mods: 2
        }
    );
    assert_eq!(
        tin.ore_folder.as_deref(),
        Some("worldgen/configured_feature")
    );
    let ore_file = tin.mods[0].ore_file.as_deref();
    assert!(
        ore_file.is_some_and(|f| f.starts_with("data/mekanism/worldgen/configured_feature/")),
        "{ore_file:?}"
    );
    assert!(tin.ore_repeated && !tin.unified);
    assert!(!report.approximate);
    // O minério em dobro vem antes do que só repete o item.
    let first_item_only = report.materials.iter().position(|m| m.ore_mods < 2);
    let last_ore = report.materials.iter().rposition(|m| m.ore_mods >= 2);
    assert!(
        last_ore < first_item_only,
        "{last_ore:?} {first_item_only:?}"
    );
}

/// Chaves velhas no arquivo de idioma (`ingot_copper` e `nugget_iron` do Immersive Engineering,
/// `copper_ore` e `iron_nugget` do Tech Reborn) e um modelo sem nome (`copper_ingot` do Mythic
/// Metals) não são itens: um mod sozinho não repete os materiais do jogo com eles.
#[test]
fn ca_t32_01_sobras_de_idioma_e_de_modelo_nao_sao_itens() {
    for (minecraft, loader, jar, ghosts) in [
        (
            "1.20.1",
            Loader::Forge,
            IE_120,
            ["ingot_copper", "nugget_iron"],
        ),
        (
            "1.21.1",
            Loader::NeoForge,
            IE_121,
            ["ingot_copper", "nugget_iron"],
        ),
        (
            "1.20.1",
            Loader::Fabric,
            TECH_REBORN,
            ["copper_ore", "iron_nugget"],
        ),
        (
            "1.20.1",
            Loader::Fabric,
            ("Mythic Metals", "fabric-1.20.1-mythicmetals"),
            ["copper_ingot", "copper_block"],
        ),
    ] {
        let report = run(minecraft, loader, &real(&[jar]));
        let shown: Vec<&str> = report
            .materials
            .iter()
            .flat_map(|material| &material.mods)
            .filter_map(|m| m.item_id.split_once(':'))
            .filter(|(_, path)| ghosts.contains(path))
            .map(|(namespace, _)| namespace)
            .filter(|namespace| *namespace != "minecraft")
            .collect();
        assert_eq!(shown, Vec::<&str>::new(), "{jar:?}");
    }
    // Sozinhos, eles não repetem nada: do cobre e do ferro só têm pó e placa (e a pepita de cobre,
    // que o jogo só ganhou na 1.21.9), e o jogo não tem esses itens.
    for (minecraft, loader, jar) in [
        ("1.20.1", Loader::Forge, IE_120),
        ("1.21.1", Loader::NeoForge, IE_121),
        ("1.20.1", Loader::Fabric, TECH_REBORN),
    ] {
        assert_eq!(
            run(minecraft, loader, &real(&[jar])).materials,
            [],
            "{jar:?}"
        );
    }
}

/// O cartão fala de um tipo de item: a lista é de quem tem esse tipo ou gera o minério, e quem só
/// gera mostra o minério.
#[test]
fn ca_t32_01_a_lista_e_do_tipo_de_que_o_resumo_fala() {
    let report = run(
        "1.20.1",
        Loader::Forge,
        &real(&[MEKANISM_120, THERMAL_120, IE_120]),
    );
    assert_eq!(
        lines(material(&report, "copper")),
        [
            "Minecraft: minecraft:copper_ore (gera minério)",
            "Immersive Engineering: immersiveengineering:dust_copper (só item)",
            "Mekanism: mekanism:dust_copper (só item)",
            "Thermal Foundation: thermal:copper_dust (só item)",
        ]
    );
    assert_eq!(
        lines(material(&report, "iron")),
        [
            "Minecraft: minecraft:iron_ore (gera minério)",
            "Immersive Engineering: immersiveengineering:dust_iron (só item)",
            "Mekanism: mekanism:dust_iron (só item)",
            "Thermal Foundation: thermal:iron_dust (só item)",
        ]
    );
    for material in &report.materials {
        let ores = material.mods.iter().filter(|m| m.ore.is_some()).count();
        assert_eq!(ores, material.ore_mods as usize, "{}", material.id);
        let only_ore = material.mods.len() - material.item_mods as usize;
        assert!(only_ore <= ores, "{}: {:?}", material.id, lines(material));
    }
}

/// O cartão do lingote não traz quem só tem o pó, que também se repete.
#[test]
fn ca_t32_01_quem_so_tem_po_fica_fora_do_cartao_do_lingote() {
    let mods: Mods = vec![
        ("A", tagged("a", "forge:ingots/tin", "tin_ingot")),
        ("B", tagged("b", "forge:ingots/tin", "tin_ingot")),
        ("C", tagged("c", "forge:dusts/tin", "tin_dust")),
        ("D", tagged("d", "forge:dusts/tin", "tin_dust")),
    ];
    let report = run("1.20.1", Loader::Forge, &mods);
    let tin = material(&report, "tin");
    assert_eq!((tin.kind, tin.item_mods), (MaterialKind::Ingot, 2));
    assert_eq!(
        lines(tin),
        ["A: a:tin_ingot (só item)", "B: b:tin_ingot (só item)"]
    );
}

/// Um mod que traz tradução ou modelo de outro que não está no pack não vira dois.
#[test]
fn arquivos_de_um_mod_ausente_nao_contam() {
    let solo = jar(
        "solo",
        &[
            (
                "data/forge/tags/items/ingots/tin.json",
                r#"{"values": ["solo:tin_ingot"]}"#,
            ),
            ("assets/solo/models/item/tin_ingot.json", "{}"),
            (
                "assets/solo/lang/en_us.json",
                r#"{"item.solo.tin_ingot": "Tin Ingot"}"#,
            ),
            (
                "assets/thermal/lang/en_us.json",
                r#"{"item.thermal.tin_ingot": "Tin Ingot"}"#,
            ),
            ("assets/mekanism/models/item/ingot_tin.json", "{}"),
            // Tradução e modelo juntos também não fazem o mod existir.
            (
                "assets/create/lang/en_us.json",
                r#"{"item.create.tin_ingot": "Tin Ingot"}"#,
            ),
            ("assets/create/models/item/tin_ingot.json", "{}"),
        ],
    );
    let report = run("1.20.1", Loader::Forge, &vec![("Solo", solo)]);
    assert_eq!(report.materials, []);
}

/// O item é do mod que declara o espaço de nomes, mesmo que outro, antes dele na lista, traga
/// arquivos com o nome dele.
#[test]
fn o_dono_do_item_e_o_mod_que_declara_o_espaco_de_nomes() {
    let compat = jar(
        "compat",
        &[
            ("assets/mekanism/models/item/ingot_tin.json", "{}"),
            (
                "assets/mekanism/lang/en_us.json",
                r#"{"item.mekanism.ingot_tin": "x", "item.mekanism.ingot_zinc": "x"}"#,
            ),
            ("assets/mekanism/models/item/ingot_zinc.json", "{}"),
            // E uma tag que cita o item dele.
            (
                "data/forge/tags/items/ingots/tin.json",
                r#"{"values": ["mekanism:ingot_tin"]}"#,
            ),
        ],
    );
    let mut mods = vec![("Compatibilidade", compat)];
    mods.extend(real(&[MEKANISM_120, THERMAL_120]));
    mods.push(("Zinco", tagged("other", "forge:ingots/zinc", "zinc_ingot")));
    let report = run("1.20.1", Loader::Forge, &mods);
    assert_eq!(
        lines(material(&report, "tin")),
        [
            "Mekanism: mekanism:ingot_tin (gera minério)",
            "Thermal Foundation: thermal:tin_ingot (gera minério)",
        ]
    );
    // O Mekanism não tem zinco: o nome que só o outro mod traz não conta.
    assert!(report.materials.iter().all(|m| m.id != "zinc"));
}

/// Um mod com os itens num espaço de nomes que não é o ID dele, e com a pasta do ID também: os
/// itens que ele põe numa tag ou gera, com modelo e nome no jar, são dele.
#[test]
fn itens_num_espaco_de_nomes_que_nao_e_o_id_do_mod() {
    let names = r#"{"item.myns.tin_ingot": "Tin", "item.myns.refined_zinc": "Zinc",
        "block.myns.lead_ore": "Lead Ore"}"#;
    // O arquivo de idioma pode estar em qualquer uma das duas pastas.
    for lang in ["myns", "my_mod_id"] {
        let other = if lang == "myns" { "my_mod_id" } else { "myns" };
        let mine = jar(
            "my_mod_id",
            &[
                (&format!("assets/{lang}/lang/en_us.json"), names),
                (
                    &format!("assets/{other}/lang/en_us.json"),
                    r#"{"itemGroup.my_mod_id": "x"}"#,
                ),
                ("assets/myns/models/item/tin_ingot.json", "{}"),
                ("assets/myns/models/item/refined_zinc.json", "{}"),
                ("assets/myns/blockstates/lead_ore.json", "{}"),
                (
                    "data/forge/tags/items/ingots/tin.json",
                    r#"{"values": ["myns:tin_ingot"]}"#,
                ),
                // Este nome não diz o tipo; a tag diz.
                (
                    "data/forge/tags/items/ingots/zinc.json",
                    r#"{"values": ["myns:refined_zinc"]}"#,
                ),
                (
                    "data/myns/worldgen/configured_feature/lead.json",
                    r#"{"type": "minecraft:ore", "config": {"targets": [
                        {"target": {}, "state": {"Name": "myns:lead_ore"}}]}}"#,
                ),
            ],
        );
        let mods = vec![
            ("Meu mod", mine),
            ("Estanho", tagged("a", "forge:ingots/tin", "tin_ingot")),
            ("Zinco", tagged("b", "forge:ingots/zinc", "zinc_ingot")),
            ("Chumbo", tagged("c", "forge:ores/lead", "lead_ore")),
        ];
        let report = run("1.20.1", Loader::Forge, &mods);
        for (id, line) in [
            ("tin", "Meu mod: myns:tin_ingot (só item)"),
            ("zinc", "Meu mod: myns:refined_zinc (só item)"),
            (
                "lead",
                "Meu mod: myns:lead_ore (provavelmente gera minério)",
            ),
        ] {
            let lines = lines(material(&report, id));
            assert!(lines.iter().any(|l| l == line), "{lang}: {lines:?}");
        }
    }
}

/// Um mod de compatibilidade, só com a tradução de um mod ausente e uma tag que cita o item dele,
/// não tem esse item.
#[test]
fn traducao_e_tag_de_um_mod_ausente_nao_contam() {
    let tag = r#"{"values": [{"id": "mekanism:ingot_tin", "required": false}]}"#;
    for (file, text) in [
        (
            "assets/mekanism/lang/pt_br.json",
            r#"{"item.mekanism.ingot_tin": "Lingote de estanho"}"#,
        ),
        (
            "assets/mekanism/lang/en_us.json",
            r#"{"item.mekanism.ingot_tin": "Tin Ingot"}"#,
        ),
        ("assets/mekanism/models/item/ingot_tin.json", "{}"),
    ] {
        let compat = jar(
            "compat",
            &[(file, text), ("data/forge/tags/items/ingots/tin.json", tag)],
        );
        let other = tagged("other", "forge:ingots/tin", "tin_ingot");
        let mods = vec![("Compatibilidade", compat), ("Outro", other)];
        let report = run("1.20.1", Loader::Forge, &mods);
        assert_eq!(report.materials, [], "{file}");
    }
}

/// Um mod que embute outro não fica com os itens dele quando ele também está no pack.
#[test]
fn quem_declara_por_fora_ganha_de_quem_embute() {
    let files = [(
        "data/forge/tags/items/ingots/tin.json",
        &br#"{"values": ["bmod:ingot_tin"]}"#[..],
    )];
    let bmod = jar_bytes("bmod", &files);
    let metadata = br#"{"jars": [{"identifier": {"group": "b", "artifact": "bmod"},
        "version": {"range": "[1,)", "artifactVersion": "1.0"},
        "path": "META-INF/jarjar/bmod.jar"}]}"#;
    let addon = read_bytes(&jar_bytes(
        "addon",
        &[
            ("META-INF/jarjar/metadata.json", &metadata[..]),
            ("META-INF/jarjar/bmod.jar", &bmod),
        ],
    ));
    assert!(addon.declares("bmod"), "{:?}", addon.mods);
    let other = tagged("other", "forge:ingots/tin", "tin_ingot");
    let both = vec![
        ("Addon", addon.clone()),
        ("Outro", other.clone()),
        ("B", read_bytes(&bmod)),
    ];
    let report = run("1.20.1", Loader::Forge, &both);
    let tin = material(&report, "tin");
    assert_eq!(
        lines(tin),
        [
            "B: bmod:ingot_tin (só item)",
            "Outro: other:tin_ingot (só item)",
        ]
    );
    assert_eq!(
        tin.mods[0].file.as_deref(),
        Some("data/forge/tags/items/ingots/tin.json")
    );
    // Sem ele por fora, quem o embute responde por ele.
    let alone = vec![("Addon", addon), ("Outro", other)];
    let report = run("1.20.1", Loader::Forge, &alone);
    assert_eq!(
        lines(material(&report, "tin")),
        [
            "Addon: bmod:ingot_tin (só item)",
            "Outro: other:tin_ingot (só item)",
        ]
    );
}

/// Sem o ID do mod como espaço de nomes, vale a única pasta de `assets/` do jar; e, na 1.12.2, a
/// tradução de um mod ausente também não conta.
#[test]
fn espaco_de_nomes_diferente_do_id_e_traducao_antiga() {
    let tinkers = jar(
        "tconstruct",
        &[(
            "assets/tinker/lang/en_us.lang",
            "item.tinker.ingotTin.name=x\n",
        )],
    );
    let translated = jar(
        "translated",
        &[
            (
                "assets/translated/lang/en_us.lang",
                "item.translated.ingotTin.name=x\n",
            ),
            (
                "assets/thermalfoundation/lang/en_us.lang",
                "item.thermalfoundation.ingotTin.name=x\n",
            ),
        ],
    );
    let mods = vec![("Tinkers", tinkers), ("Traduzido", translated)];
    let report = run("1.12.2", Loader::Forge, &mods);
    assert_eq!(
        lines(material(&report, "tin")),
        [
            "Tinkers: item.tinker.ingotTin (só item)",
            "Traduzido: item.translated.ingotTin (só item)",
        ]
    );
}

/// O Thermal em dois jars: o núcleo declara `thermal` e traz os nomes; o outro, os modelos.
#[test]
fn nome_e_modelo_em_jars_diferentes_do_mesmo_mod() {
    let core = jar(
        "thermal",
        &[(
            "assets/thermal/lang/en_us.json",
            r#"{"item.thermal.tin_ingot": "Tin Ingot"}"#,
        )],
    );
    let foundation = jar(
        "thermal_foundation",
        &[("assets/thermal/models/item/tin_ingot.json", "{}")],
    );
    let other = tagged("other", "forge:ingots/tin", "tin_ingot");
    let mods = vec![
        ("Thermal Foundation", foundation),
        ("Thermal Core", core),
        ("Outro", other),
    ];
    let report = run("1.18.2", Loader::Forge, &mods);
    assert_eq!(
        lines(material(&report, "tin")),
        [
            "Outro: other:tin_ingot (só item)",
            "Thermal Core: thermal:tin_ingot (só item)",
        ]
    );
}

/// O Minecraft conta como um mod: o cobre do jogo mais o de um mod já é repetição.
#[test]
fn ca_t32_01_o_minecraft_conta_como_um_mod() {
    let mods: Mods = vec![(
        "Cobre a mais",
        tagged("extra", "forge:ingots/copper", "copper_ingot"),
    )];
    let report = run("1.20.1", Loader::Forge, &mods);
    let copper = material(&report, "copper");
    assert_eq!(
        lines(copper),
        [
            "Minecraft: minecraft:copper_ingot (gera minério)",
            "Cobre a mais: extra:copper_ingot (só item)",
        ]
    );
    assert_eq!(copper.mods[0].item, None);
    // Antes da 1.17 o jogo não tinha cobre.
    assert_eq!(run("1.16.5", Loader::Forge, &mods).materials, []);
}

#[test]
fn ca_t32_01_estanho_no_neoforge_1_21_1() {
    let alone = run("1.21.1", Loader::NeoForge, &real(&[MEKANISM_121]));
    assert!(alone.materials.iter().all(|m| m.id != "tin"));

    // O Immersive Engineering não tem estanho; o chumbo é dos dois.
    let mut mods = real(&[MEKANISM_121, IE_121]);
    mods.push(("Outro mod", tagged("other", "c:ingots/tin", "tin_ingot")));
    let report = run("1.21.1", Loader::NeoForge, &mods);
    assert_eq!(
        lines(material(&report, "tin")),
        [
            "Mekanism: mekanism:ingot_tin (gera minério)",
            "Outro mod: other:tin_ingot (só item)",
        ]
    );
    let lead = material(&report, "lead");
    assert_eq!(
        lines(lead),
        [
            "Immersive Engineering: immersiveengineering:ingot_lead (gera minério)",
            "Mekanism: mekanism:ingot_lead (gera minério)",
        ]
    );
    assert_eq!(
        lead.evidence,
        MaterialEvidence::Tag {
            tags: vec!["c:ingots/lead".to_owned()],
            mods: 2
        }
    );
}

#[test]
fn ca_t32_01_no_fabric_o_minerio_e_provavel() {
    let report = run("1.20.1", Loader::Fabric, &real(&[TECH_REBORN, MODERN]));
    let tin = material(&report, "tin");
    assert_eq!(
        lines(tin),
        [
            "Modern Industrialization: modern_industrialization:tin_ingot (provavelmente gera minério)",
            "Tech Reborn: techreborn:tin_ingot (provavelmente gera minério)",
        ]
    );
    assert_eq!(tin.confidence, MaterialConfidence::Certain);
}

#[test]
fn ca_t32_01_na_1_12_2_tudo_e_provavel() {
    let report = run("1.12.2", Loader::Forge, &real(&[MEKANISM_112, THERMAL_112]));
    assert!(report.approximate);
    let tin = material(&report, "tin");
    assert_eq!(
        lines(tin),
        [
            "Thermal Foundation: item.thermalfoundation.material.ingotTin (provavelmente gera minério)",
            "Mekanism: item.tinIngot (só item)",
        ]
    );
    assert_eq!(tin.confidence, MaterialConfidence::Probable);
    assert!(
        matches!(&tin.evidence, MaterialEvidence::Name { mods: 2, .. }),
        "{:?}",
        tin.evidence
    );
    assert_eq!(tin.ore_folder.as_deref(), Some("world"));
}

fn empty(namespace: &str) -> JarMaterials {
    JarMaterials {
        format: MATERIALS_FORMAT,
        sha256: String::new(),
        partial: false,
        mods: vec![DeclaredMod {
            id: namespace.to_owned(),
            version: None,
            embedded: false,
        }],
        assets: Vec::new(),
        tags: Vec::new(),
        names: Vec::new(),
        ores: Vec::new(),
    }
}

fn tagged(namespace: &str, tag: &str, item: &str) -> JarMaterials {
    let mut jar = empty(namespace);
    jar.tags.push(ItemTag {
        id: tag.to_owned(),
        file: "tag.json".to_owned(),
        items: vec![format!("{namespace}:{item}")],
    });
    jar
}

#[test]
fn ca_t32_02_as_tres_convencoes_sao_o_mesmo_material() {
    let mods: Mods = vec![
        ("A", tagged("a", "forge:ingots/tin", "ingot_tin")),
        ("B", tagged("b", "c:tin_ingots", "tin_ingot")),
        ("C", tagged("c1", "c:ingots/tin", "tin")),
    ];
    let report = run("1.21.1", Loader::NeoForge, &mods);
    let tin = material(&report, "tin");
    assert_eq!(tin.item_mods, 3);
    assert_eq!(
        tin.evidence,
        MaterialEvidence::Tag {
            tags: vec![
                "c:ingots/tin".to_owned(),
                "c:tin_ingots".to_owned(),
                "forge:ingots/tin".to_owned()
            ],
            mods: 3
        }
    );
}

#[test]
fn sinonimos_e_itens_que_nao_sao_de_mais_ninguem() {
    let mut mods: Mods = vec![
        ("A", tagged("a", "c:ingots/aluminum", "aluminum_ingot")),
        ("B", tagged("b", "c:ingots/aluminium", "aluminium_ingot")),
    ];
    // Uma tag que cita o item de um mod que não está no pack não cria um mod.
    mods[0].1.tags.push(ItemTag {
        id: "c:ingots/zinc".to_owned(),
        file: "zinc.json".to_owned(),
        items: vec!["a:zinc_ingot".to_owned(), "ausente:zinc".to_owned()],
    });
    // Nem um segundo item do mesmo mod.
    mods[1].1.tags.push(ItemTag {
        id: "c:ingots/tin".to_owned(),
        file: "tin.json".to_owned(),
        items: vec!["b:tin".to_owned(), "b:tin_2".to_owned()],
    });
    let report = run("1.21.1", Loader::NeoForge, &mods);
    let ids: Vec<&str> = report.materials.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["aluminum"]);
}

#[test]
fn pelo_nome_do_item_e_provavel() {
    let mut named = empty("b");
    let name = |source, file: &str| ItemName {
        namespace: "b".to_owned(),
        text: "b:tin_ingot".to_owned(),
        source,
        file: format!("assets/b/{file}.json"),
    };
    let model = name(NameSource::Model, "models/item/tin_ingot");
    let lang = name(NameSource::Lang, "lang/en_us");
    named.names = vec![model.clone(), lang.clone()];
    let mods: Mods = vec![
        ("A", tagged("a", "c:ingots/tin", "tin_ingot")),
        ("B", named),
    ];
    let report = run("1.21.1", Loader::NeoForge, &mods);
    // Só o modelo ou só o nome não provam que o item existe.
    for alone in [model, lang] {
        let mut mods = mods.clone();
        mods[1].1.names = vec![alone];
        assert_eq!(run("1.21.1", Loader::NeoForge, &mods).materials, []);
    }
    let tin = material(&report, "tin");
    assert_eq!(tin.confidence, MaterialConfidence::Probable);
    assert_eq!(
        tin.evidence,
        MaterialEvidence::Name {
            name: "tin_ingot".to_owned(),
            mods: 2
        }
    );
}

/// Dois mods que só têm o minério em comum: o do outro loader não vale como certo.
#[test]
fn minerio_repetido_sem_item_repetido() {
    let ore = |namespace: &str, folder: &str| {
        let mut jar = empty(namespace);
        jar.ores.push(OreFeature {
            id: format!("{namespace}:ore_tin"),
            namespace: namespace.to_owned(),
            source: OreSource::ConfiguredFeature,
            file: format!("data/{namespace}/worldgen/configured_feature/ore_tin.json"),
            blocks: vec![format!("{namespace}:tin_ore")],
            biome_modifiers: vec![format!("data/{namespace}/{folder}/biome_modifier/tin.json")],
        });
        jar
    };
    let mods: Mods = vec![("A", ore("a", "neoforge")), ("B", ore("b", "forge"))];
    let report = run("1.21.1", Loader::NeoForge, &mods);
    let tin = material(&report, "tin");
    assert_eq!(tin.evidence, MaterialEvidence::Ore);
    assert_eq!(
        (tin.kind, tin.item_mods, tin.ore_mods),
        (MaterialKind::Ore, 0, 2)
    );
    assert_eq!(
        lines(tin),
        [
            "A: a:tin_ore (gera minério)",
            "B: b:tin_ore (provavelmente gera minério)",
        ]
    );
    // Na 1.20.1 o NeoForge ainda lê a pasta `forge`.
    let report = run("1.20.1", Loader::NeoForge, &mods);
    assert_eq!(
        material(&report, "tin").mods[1].ore,
        Some(MaterialConfidence::Certain)
    );
}

#[test]
fn ca_t32_03_a_solucao_de_cada_versao() {
    let suggested = |minecraft: &str, loader| match run(minecraft, loader, &Vec::new()).solution {
        UnifierSolution::Suggested { unifier, ore } => {
            Some((unifier.name, unifier.outdated_since, ore))
        }
        UnifierSolution::None => None,
        UnifierSolution::Installed { .. } => panic!("nada está no pack"),
    };
    let almost = |ore| Some(("AlmostUnified".to_owned(), None, ore));
    let unidict = Some((
        "UniDict".to_owned(),
        Some(2021),
        OreUnification::Unsupported,
    ));
    for (minecraft, loader, expected) in [
        ("1.20.1", Loader::Forge, almost(OreUnification::Unsupported)),
        (
            "1.20.1",
            Loader::NeoForge,
            almost(OreUnification::Unsupported),
        ),
        ("1.21.1", Loader::NeoForge, almost(OreUnification::Off)),
        (
            "1.20.1",
            Loader::Fabric,
            almost(OreUnification::Unsupported),
        ),
        (
            "1.21.1",
            Loader::Fabric,
            almost(OreUnification::Unsupported),
        ),
        ("1.12.2", Loader::Forge, unidict.clone()),
        ("1.7.10", Loader::Forge, unidict),
        ("1.16.5", Loader::Forge, None),
        ("1.21.1", Loader::Forge, None),
        ("26.3", Loader::NeoForge, None),
    ] {
        assert_eq!(
            suggested(minecraft, loader),
            expected,
            "{minecraft} {loader:?}"
        );
    }
}

#[test]
fn ca_t32_03_com_o_almostunified_no_pack() {
    let report = run(
        "1.20.1",
        Loader::Forge,
        &real(&[MEKANISM_120, THERMAL_120, AU_120]),
    );
    let UnifierSolution::Installed {
        unifier,
        item,
        version,
        ore,
        ..
    } = &report.solution
    else {
        panic!("{:?}", report.solution)
    };
    assert_eq!(
        (unifier.id.as_str(), item.as_str()),
        ("almostunified", "mods/AlmostUnified")
    );
    // A do `mods.toml`, e não a do nome do arquivo.
    assert_eq!(version.as_deref(), Some("1.20.1-0.11.0"));
    assert_eq!(*ore, OreUnification::Unsupported);
    let tin = material(&report, "tin");
    // As receitas usam um item só, mas os dois minérios continuam no mundo.
    assert!(tin.unified && tin.ore_repeated);
    assert!(report.repeated_ores() > 0);
}

#[test]
fn ca_t32_03_a_configuracao_do_almostunified_na_1_21_1() {
    let mods = real(&[MEKANISM_121, IE_121, AU_121]);
    let root = tempfile::tempdir().expect("pasta");
    let dir = root.path().join("config/almostunified");
    std::fs::create_dir_all(dir.join("unification")).expect("pasta");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).expect("grava");
    write("startup.json", r#"{"world_gen_unification": false}"#);
    write("placeholders.json", r#"{"material": ["lead", "uranium"]}"#);
    write(
        "unification/materials.json",
        r#"{"tags": ["c:ingots/{material}", "c:ores/{material}"], "ignored_tags": ["c:ingots/uranium"]}"#,
    );
    let roots = [root.path().to_owned()];

    let off = run_with("1.21.1", Loader::NeoForge, &mods, &roots);
    let UnifierSolution::Installed {
        ore, config_file, ..
    } = &off.solution
    else {
        panic!("{:?}", off.solution)
    };
    assert_eq!(*ore, OreUnification::Off);
    assert_eq!(
        config_file.as_deref(),
        Some("config/almostunified/unification/materials.json")
    );
    assert!(material(&off, "lead").unified && material(&off, "lead").ore_repeated);
    assert!(!material(&off, "uranium").unified);

    write("startup.json", r#"{"world_gen_unification": true}"#);
    let on = run_with("1.21.1", Loader::NeoForge, &mods, &roots);
    assert!(
        matches!(&on.solution, UnifierSolution::Installed { ore, .. } if *ore == OreUnification::On)
    );
    assert!(!material(&on, "lead").ore_repeated);
    assert_eq!(on.repeated_ores(), 0);
}

#[test]
fn ca_t32_03_com_o_unidict_na_1_12_2() {
    let report = run(
        "1.12.2",
        Loader::Forge,
        &real(&[
            MEKANISM_112,
            THERMAL_112,
            ("UniDict", "forge-1.12.2-unidict"),
        ]),
    );
    assert!(
        matches!(&report.solution, UnifierSolution::Installed { unifier, .. } if unifier.id == "unidict"),
        "{:?}",
        report.solution
    );
    assert!(material(&report, "tin").unified);
}

#[test]
fn geradores_de_material_sao_anotados() {
    let mods: Mods = vec![("JAOPCA", empty("jaopca"))];
    let report = run("1.20.1", Loader::Forge, &mods);
    let names: Vec<&str> = report.generators.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["JAOPCA"]);
    assert_eq!(report.materials, []);
}

/// Logo depois de adicionar, o jar ainda não está no computador: vale o projeto.
#[test]
fn ca_t32_03_unificador_recem_adicionado() {
    for project in ["sdaSaQEz", "633823"] {
        let mods = [PackMod {
            item: "mods/almostunified.pw.toml",
            name: "AlmostUnified",
            project_id: Some(project),
            materials: None,
        }];
        let report = analyze(&DuplicatesInput {
            minecraft: "1.20.1",
            loader: Loader::Forge,
            mods: &mods,
            config_roots: &[],
        })
        .expect("dados válidos");
        assert_eq!(report.mods, 0);
        assert!(
            matches!(
                report.solution,
                UnifierSolution::Installed { version: None, .. }
            ),
            "{project}: {:?}",
            report.solution
        );
    }
}

/// Um jar que declara dezenas de milhares de mods e põe dezenas de milhares de itens nas tags: a
/// procura do dono de cada item não pode percorrer a lista de mods. O teto é de tempo de
/// processador, que não depende da carga da máquina.
#[cfg(target_os = "linux")]
#[test]
fn muitos_mods_declarados_nao_travam_a_analise() {
    const CHILD: &str = "WARDEN_TESTE_POUCO_PROCESSADOR";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new("sh")
            .args(["-c", "ulimit -t 10 && exec \"$0\" --exact \"$1\""])
            .arg(std::env::current_exe().expect("executável do teste"))
            .arg("muitos_mods_declarados_nao_travam_a_analise")
            .env(CHILD, "1")
            .output()
            .expect("sh");
        assert!(output.status.success(), "{output:?}");
        return;
    }
    let mut jar = empty("m00000");
    jar.mods = (0..50_000)
        .map(|n| DeclaredMod {
            id: format!("m{n:05}"),
            version: None,
            embedded: false,
        })
        .collect();
    for material in ["tin", "lead", "silver"] {
        jar.tags.push(ItemTag {
            id: format!("forge:ingots/{material}"),
            file: "tag.json".to_owned(),
            items: (0..33_000).map(|n| format!("m49999:{n}")).collect(),
        });
    }
    let other = tagged("other", "forge:ingots/tin", "tin_ingot");
    let mods = vec![("Muitos", jar), ("Outro", other)];
    // Até a 1.12.2 a regra do dono é outra.
    for minecraft in ["1.20.1", "1.12.2"] {
        let report = run(minecraft, Loader::Forge, &mods);
        assert_eq!(material(&report, "tin").item_mods, 2, "{minecraft}");
    }
}
