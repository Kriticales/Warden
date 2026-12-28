//! W-09: o leitor de materiais em jars montados na memória: formatos, arquivos estragados,
//! embutidos e cache.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::{JarBuilder, fabric_mod_json};
use warden_jarmeta::index::{JarIndexCache, PackJar, sha256_hex};
use warden_jarmeta::materials::{
    JarMaterials, MaterialsCache, NameSource, OreSource, read_materials, read_pack_materials,
};
use warden_jarmeta::{Error, Limits};

fn read(jar: JarBuilder) -> JarMaterials {
    let bytes = jar.build();
    read_materials(&bytes, sha256_hex(&bytes), &Limits::default()).expect("jar legível")
}

fn tag(items: &str) -> String {
    format!(r#"{{"values": [{items}]}}"#)
}

/// `configured_feature` de minério com um bloco.
fn ore(block: &str) -> String {
    format!(
        r#"{{"type": "minecraft:ore", "config": {{"size": 9, "targets": [
            {{"target": {{}}, "state": {{"Name": "{block}"}}}}]}}}}"#
    )
}

fn placed(feature: &str) -> String {
    format!(r#"{{"feature": "{feature}", "placement": []}}"#)
}

fn modifier(kind: &str, features: &str) -> String {
    format!(
        r##"{{"type": "{kind}", "biomes": "#minecraft:is_overworld", "features": {features}}}"##
    )
}

/// `(tag, itens)` de cada tag lida.
fn tags(found: &JarMaterials) -> Vec<(&str, String)> {
    found
        .tags
        .iter()
        .map(|tag| (tag.id.as_str(), tag.items.join(" ")))
        .collect()
}

#[test]
fn as_tres_convencoes_e_as_duas_pastas_de_tag() {
    let found = read(
        JarBuilder::new()
            .file(
                "data/forge/tags/items/ingots/tin.json",
                tag(r#""a:ingot_tin""#),
            )
            .file("data/c/tags/items/tin_ingots.json", tag(r#""a:tin_ingot""#))
            .file("data/c/tags/item/ingots/tin.json", tag(r#""a:ingot/tin""#))
            // De outro mod, de bloco e fora da convenção: ficam de fora.
            .file("data/a/tags/items/ingots/tin.json", tag(r#""a:x""#))
            .file("data/forge/tags/blocks/ores/tin.json", tag(r#""a:x""#))
            .file("data/c/tags/items/tools.json", tag(r#""a:x""#)),
    );
    assert_eq!(
        tags(&found),
        [
            ("c:ingots/tin", "a:ingot/tin".to_owned()),
            ("c:tin_ingots", "a:tin_ingot".to_owned()),
            ("forge:ingots/tin", "a:ingot_tin".to_owned()),
        ]
    );
}

#[test]
fn tags_que_citam_tags_do_jar_e_entradas_opcionais() {
    let found = read(
        JarBuilder::new()
            .file(
                "data/c/tags/items/tin_ores.json",
                tag(r##""#a:tin_ores", {"id": "a:other_ore", "required": false}, "#b:ausente""##),
            )
            // Citam uma à outra: não pode entrar em laço.
            .file(
                "data/a/tags/items/tin_ores.json",
                tag(r##""a:tin_ore", "#a:deep""##),
            )
            .file(
                "data/a/tags/items/deep.json",
                tag(r##""a:deep_tin_ore", "#a:tin_ores""##),
            ),
    );
    assert_eq!(
        tags(&found),
        [(
            "c:tin_ores",
            "a:deep_tin_ore a:other_ore a:tin_ore".to_owned()
        )]
    );
}

#[test]
fn arquivos_estragados_ficam_de_fora_sem_derrubar_a_leitura() {
    let huge = tag(&format!(r#""a:{}""#, "x".repeat(700 * 1024)));
    let found = read(
        JarBuilder::new()
            .file("data/c/tags/items/tin_ingots.json", "{ isto não é json")
            .file("data/c/tags/items/lead_ingots.json", r#"{"values": "a:b"}"#)
            .file("data/c/tags/items/zinc_ingots.json", [0xFF, 0x00, 0xC3])
            .file("data/c/tags/items/iron_ingots.json", huge)
            .file(
                "data/c/tags/items/gold_ingots.json",
                tag(r##""../../etc", "a:b c", 7, null, "", "a:gold", {"id": 3}, "#""##),
            )
            .file("data/a/worldgen/configured_feature/x.json", "[]")
            .file("data/a/worldgen/placed_feature/x.json", "7")
            .file("data/a/forge/biome_modifier/x.json", "null")
            .file("assets/a/lang/en_us.json", "[1, 2]")
            .file("assets/a/world/ores.json", r#"{"populate": [1]}"#),
    );
    assert_eq!(tags(&found), [("c:gold_ingots", "a:gold".to_owned())]);
    // A tag do ferro passa do teto de um arquivo.
    assert!(found.partial);
    assert_eq!(found.names, []);
    assert_eq!(found.ores, []);
}

#[test]
fn um_arquivo_que_nao_e_jar_e_um_erro() {
    let error = read_materials(b"nada", String::new(), &Limits::default()).expect_err("não é zip");
    assert!(matches!(error, Error::InvalidArchive { .. }), "{error:?}");
}

#[test]
fn minerio_e_a_ligacao_com_o_bioma() {
    let feature = |name: &str| format!("data/a/worldgen/configured_feature/{name}.json");
    let place = |name: &str| format!("data/a/worldgen/placed_feature/{name}.json");
    let found = read(
        JarBuilder::new()
            .file(&feature("tin"), ore("a:tin_ore"))
            .file(&feature("lead"), ore("a:lead_ore"))
            .file(&feature("zinc"), ore("a:zinc_ore"))
            .file(&feature("nickel"), ore("a:nickel_ore"))
            .file(
                &feature("tree"),
                r#"{"type": "minecraft:tree", "config": {}}"#,
            )
            .file(&place("tin_up"), placed("a:tin"))
            .file(&place("lead_up"), placed("a:lead"))
            .file(&place("zinc_up"), placed("a:zinc"))
            .file(&place("nickel_up"), placed("a:nickel"))
            // A geração dentro do próprio `placed_feature`.
            .file(
                &place("silver"),
                format!(r#"{{"feature": {}, "placement": []}}"#, ore("a:silver_ore")),
            )
            .file(
                "data/a/tags/worldgen/placed_feature/ores.json",
                tag(r#""a:zinc_up""#),
            )
            .file(
                "data/a/forge/biome_modifier/tin.json",
                modifier("forge:add_features", r#""a:tin_up""#),
            )
            .file(
                "data/a/neoforge/biome_modifier/tin.json",
                modifier("neoforge:add_features", r#"["a:tin_up", "a:silver"]"#),
            )
            .file(
                "data/a/forge/biome_modifier/zinc.json",
                modifier("forge:add_features", r##""#a:ores""##),
            )
            // Tirar uma geração não é gerar.
            .file(
                "data/a/forge/biome_modifier/sem_niquel.json",
                modifier("forge:remove_features", r#""a:nickel_up""#),
            ),
    );
    let ores: Vec<(&str, String, Vec<&str>)> = found
        .ores
        .iter()
        .map(|ore| {
            let files = ore.biome_modifiers.iter();
            (
                ore.id.as_str(),
                ore.blocks.join(" "),
                files.map(|f| f.trim_start_matches("data/a/")).collect(),
            )
        })
        .collect();
    assert_eq!(
        ores,
        [
            ("a:lead", "a:lead_ore".to_owned(), vec![]),
            ("a:nickel", "a:nickel_ore".to_owned(), vec![]),
            (
                "a:silver",
                "a:silver_ore".to_owned(),
                vec!["neoforge/biome_modifier/tin.json"]
            ),
            (
                "a:tin",
                "a:tin_ore".to_owned(),
                vec![
                    "forge/biome_modifier/tin.json",
                    "neoforge/biome_modifier/tin.json"
                ]
            ),
            (
                "a:zinc",
                "a:zinc_ore".to_owned(),
                vec!["forge/biome_modifier/zinc.json"]
            ),
        ]
    );
}

#[test]
fn geracao_da_cofh_nos_dois_formatos() {
    let found = read(
        JarBuilder::new()
            .file(
                "assets/ThermalFoundation/world/01_ores.json",
                r#"{"populate": {
                    "tin": {"enabled": "true", "generator": {"block": {"name": "thermalfoundation:ore", "properties": {"type": "tin"}}}},
                    "lead": {"generator": {"block": [{"name": "thermalfoundation:ore", "properties": {"type": "lead"}, "weight": 9}, "minecraft:stone"]}},
                    "platinum": {"enabled": "false", "generator": {"block": "thermalfoundation:ore"}},
                    "zinc": {"enabled": false, "generator": {"block": "thermalfoundation:ore"}}
                }}"#,
            )
            .file(
                "assets/old/world/Ores.json",
                r#"{"copper": {"template": "uniform", "block": {"name": "Old:Ore", "metadata": 0}}}"#,
            ),
    );
    let ores: Vec<_> = found
        .ores
        .iter()
        .map(|ore| {
            (
                ore.namespace.as_str(),
                ore.id.as_str(),
                ore.blocks.join(" "),
            )
        })
        .collect();
    assert_eq!(
        ores,
        [
            (
                "thermalfoundation",
                "lead",
                "minecraft:stone thermalfoundation:ore/lead".to_owned()
            ),
            (
                "thermalfoundation",
                "tin",
                "thermalfoundation:ore/tin".to_owned()
            ),
            ("old", "copper", "old:ore".to_owned()),
        ]
    );
    assert!(found.ores.iter().all(|ore| ore.source == OreSource::Cofh));
}

#[test]
fn nomes_de_modelos_e_de_idioma() {
    let found = read(
        JarBuilder::new()
            .file("assets/a/models/item/tin_ingot.json", "{}")
            .file("assets/a/models/item/wrench.json", "{}")
            // Bloco sem modelo de item, item da 1.21.4 e item numa subpasta.
            .file("assets/a/blockstates/tin_ore.json", "{}")
            .file("assets/a/items/tin_dust.json", "{}")
            .file("assets/a/models/item/parts/tin_plate.json", "{}")
            .file("assets/minecraft/models/item/iron_ingot.json", "{}")
            .file(
                "assets/a/lang/en_us.json",
                r#"{"item.a.tin_ingot": "x", "item.a.tin_ingot.desc": "x", "block.a.tin_ore": "x",
                    "item.a.parts.tin_plate": "x",
                    "item.b.lead_ingot": "x", "gui.a.tin_ingot": "x"}"#,
            )
            .file("assets/a/lang/pt_br.json", r#"{"item.a.zinc_ingot": "x"}"#)
            .file(
                "assets/Old/lang/en_US.lang",
                "# comentário\nitem.old.ingotTin.name=x\nitem.old.ingotTin.desc=x\n\
                 tile.OreBlock.LeadOre.name=x\nitem.old.wrench.name=x\nsem sinal de igual\n",
            ),
    );
    let names: Vec<_> = found
        .names
        .iter()
        .map(|name| (name.namespace.as_str(), name.text.as_str(), name.source))
        .collect();
    assert_eq!(
        names,
        [
            ("a", "a:parts/tin_plate", NameSource::Model),
            ("a", "a:parts/tin_plate", NameSource::Lang),
            ("a", "a:tin_dust", NameSource::Model),
            ("a", "a:tin_ingot", NameSource::Model),
            ("a", "a:tin_ingot", NameSource::Lang),
            ("a", "a:tin_ore", NameSource::Model),
            ("a", "a:tin_ore", NameSource::Lang),
            ("old", "item.old.ingotTin", NameSource::LegacyLang),
            ("old", "tile.OreBlock.LeadOre", NameSource::LegacyLang),
        ]
    );
    // Com duas pastas não há "a pasta" do jar.
    assert_eq!(found.only_assets, None);
    let one = read(JarBuilder::new().file("assets/Old/lang/en_US.lang", ""));
    assert_eq!(one.only_assets.as_deref(), Some("old"));
}

/// O Thermal Foundation traz os nomes dos itens `thermal:…` na pasta dele. Vale a chave de um item
/// que o jar também tem como modelo.
#[test]
fn nome_na_pasta_de_idioma_de_outro_espaco_de_nomes() {
    let found = read(
        JarBuilder::new()
            .file("assets/thermal/models/item/ruby_plate.json", "{}")
            .file(
                "assets/thermal_foundation/lang/en_us.json",
                r#"{"item.thermal.ruby_plate": "x", "item.thermal.tin_plate": "x"}"#,
            ),
    );
    let names: Vec<_> = found
        .names
        .iter()
        .map(|name| (name.text.as_str(), name.source))
        .collect();
    assert_eq!(
        names,
        [
            ("thermal:ruby_plate", NameSource::Model),
            ("thermal:ruby_plate", NameSource::Lang),
        ]
    );
}

#[test]
fn os_jars_embutidos_entram_com_o_caminho_deles() {
    let inner = JarBuilder::new()
        .file("fabric.mod.json", fabric_mod_json("inner", "1", &[]))
        .file(
            "data/c/tags/items/tin_ingots.json",
            tag(r#""inner:tin_ingot""#),
        );
    let found = read(
        JarBuilder::new()
            .file(
                "fabric.mod.json",
                fabric_mod_json("outer", "1", &["META-INF/jars/inner.jar"]),
            )
            .stored("META-INF/jars/inner.jar", inner.build()),
    );
    let mods: Vec<_> = found
        .mods
        .iter()
        .map(|module| (module.id.as_str(), module.version.as_deref()))
        .collect();
    assert_eq!(mods, [("inner", Some("1")), ("outer", Some("1"))]);
    let files: Vec<&str> = found.tags.iter().map(|tag| tag.file.as_str()).collect();
    assert_eq!(
        files,
        ["META-INF/jars/inner.jar!/data/c/tags/items/tin_ingots.json"]
    );
}

#[test]
fn a_segunda_leitura_do_pack_vem_do_cache() {
    let dir = tempfile::tempdir().expect("pasta");
    let mut jars = Vec::new();
    for name in ["a", "b"] {
        let path = dir.path().join(format!("{name}.jar"));
        let jar = JarBuilder::new().file(
            "data/c/tags/items/tin_ingots.json",
            tag(&format!(r#""{name}:tin_ingot""#)),
        );
        std::fs::write(&path, jar.build()).expect("grava");
        jars.push(PackJar::new(format!("mods/{name}"), path));
    }
    jars.push(PackJar::new("mods/sumiu", dir.path().join("sumiu.jar")));
    let cache = MaterialsCache::new(JarIndexCache::new(dir.path().join("cache")));
    let calls = AtomicUsize::new(0);
    let count = |_: usize| {
        calls.fetch_add(1, Ordering::Relaxed);
    };

    let first = read_pack_materials(&jars, Some(&cache), &Limits::default(), &count);
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    assert_eq!((first.stats.cache_hits, first.stats.jars_read), (0, 2));
    let items: Vec<&str> = first.jars.iter().map(|(item, _)| item.as_str()).collect();
    assert_eq!(items, ["mods/a", "mods/b"]);
    let failed: Vec<&str> = first.failures.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(failed, ["mods/sumiu"]);

    let second = read_pack_materials(&jars, Some(&cache), &Limits::default(), &|_| {});
    assert_eq!((second.stats.cache_hits, second.stats.jars_read), (2, 0));
    assert_eq!(second.jars, first.jars);

    // Um arquivo do cache pela metade é refeito.
    let sha = &first.jars[0].1.sha256;
    std::fs::write(cache.path_for(sha).expect("caminho"), "{").expect("estraga");
    let third = read_pack_materials(&jars, Some(&cache), &Limits::default(), &|_| {});
    assert_eq!((third.stats.cache_hits, third.stats.jars_read), (1, 1));
    assert_eq!(third.jars, first.jars);
    assert!(third.jars.iter().all(|(_, found)| !found.partial));
    assert_eq!(cache.path_for("../fora"), None);
}

/// A leitura que um teto cortou sai marcada, também quando vem do cache.
#[test]
fn leitura_cortada_sai_marcada_e_o_cache_guarda_a_marca() {
    let ids: Vec<String> = (0..20_000).map(|n| format!(r#""a:i{n}""#)).collect();
    let mut jar = JarBuilder::new().file("data/a/tags/items/all.json", tag(&ids.join(",")));
    for n in 0..6 {
        let name = format!("data/c/tags/items/m{n}_ingots.json");
        jar = jar.file(&name, tag(r##""#a:all""##));
    }
    let dir = tempfile::tempdir().expect("pasta");
    let path = dir.path().join("a.jar");
    std::fs::write(&path, jar.build()).expect("grava");
    let jars = [PackJar::new("mods/a", path)];
    let cache = MaterialsCache::new(JarIndexCache::new(dir.path().join("cache")));
    for hits in [0, 1] {
        let read = read_pack_materials(&jars, Some(&cache), &Limits::default(), &|_| {});
        assert_eq!(read.stats.cache_hits, hits);
        assert!(read.jars[0].1.partial, "{hits}");
    }
}

/// Muitas tags minúsculas que citam uma grande, e muitos `biome_modifier` que citam uma tag com
/// todas as gerações: o zip é pequeno, mas cada citação repetiria a lista inteira.
#[test]
fn um_jar_pequeno_nao_vira_milhoes_de_itens() {
    let list = |count: usize, prefix: &str| {
        let ids: Vec<String> = (0..count).map(|n| format!(r#""a:{prefix}{n}""#)).collect();
        tag(&ids.join(","))
    };
    let mut tags = JarBuilder::new().file("data/a/tags/items/all.json", list(20_000, "i"));
    for n in 0..200 {
        let name = format!("data/c/tags/items/m{n}_ingots.json");
        tags = tags.file(&name, tag(r##""#a:all""##));
    }
    let bytes = tags.build();
    assert!(bytes.len() < 200 * 1024, "{} bytes", bytes.len());
    let found = read_materials(&bytes, sha256_hex(&bytes), &Limits::default()).expect("jar");
    let items: usize = found.tags.iter().map(|tag| tag.items.len()).sum();
    assert!((1..=100_000).contains(&items), "{items} itens guardados");
    assert!(found.partial);

    let mut ores = JarBuilder::new().file(
        "data/a/tags/worldgen/placed_feature/all.json",
        list(600, "p"),
    );
    for n in 0..600 {
        ores = ores
            .file(
                &format!("data/a/worldgen/configured_feature/f{n}.json"),
                ore("a:tin_ore"),
            )
            .file(
                &format!("data/a/worldgen/placed_feature/p{n}.json"),
                placed(&format!("a:f{n}")),
            )
            .file(
                &format!("data/a/forge/biome_modifier/b{n}.json"),
                modifier("forge:add_features", r##""#a:all""##),
            );
    }
    let found = read(ores);
    let links: usize = found.ores.iter().map(|ore| ore.biome_modifiers.len()).sum();
    assert!((1..=100_000).contains(&links), "{links} ligações guardadas");
}

/// Das pastas de `assets/` só interessa se há uma só: a leitura, que vai ao cache, não guarda a
/// lista.
#[test]
fn pastas_demais_nao_enchem_o_cache() {
    let name = "n".repeat(400);
    let jar = (0..500).fold(JarBuilder::new(), |jar, n| {
        jar.file(&format!("assets/{n}{name}/lang/x"), "")
    });
    let json = serde_json::to_vec(&read(jar)).expect("json");
    assert!(json.len() < 1024, "{} bytes", json.len());
}

/// Um embutido que os limites deixam de fora também é um corte.
#[test]
fn embutido_pulado_pelos_limites_marca_a_leitura() {
    let inner = JarBuilder::new()
        .file("fabric.mod.json", fabric_mod_json("inner", "1", &[]))
        .file(
            "data/c/tags/items/tin_ingots.json",
            tag(r#""inner:tin_ingot""#),
        );
    let path = "META-INF/jars/inner.jar";
    let meta = fabric_mod_json("outer", "1", &[path, "META-INF/jars/ausente.jar"]);
    let bytes = JarBuilder::new()
        .file("fabric.mod.json", meta)
        .stored(path, inner.build())
        .build();
    let small = Limits {
        max_nested_jar_bytes: 100,
        ..Limits::default()
    };
    let shallow = Limits {
        max_depth: 0,
        ..Limits::default()
    };
    // O que falta no próprio jar não é um corte.
    for (limits, partial) in [(Limits::default(), false), (small, true), (shallow, true)] {
        let found = read_materials(&bytes, sha256_hex(&bytes), &limits).expect("jar");
        assert_eq!(found.tags.is_empty(), partial, "{limits:?}");
        assert_eq!(found.partial, partial, "{limits:?}");
    }
}

/// Roda de novo o teste `name`, sozinho e num processo com teto de memória; `true` quando já é
/// esse processo, que deve então fazer o trabalho. Sem o conserto, o processo aborta por falta de
/// memória em vez de gastar a da máquina.
#[cfg(target_os = "linux")]
fn with_little_memory(name: &str) -> bool {
    const CHILD: &str = "WARDEN_TESTE_POUCA_MEMORIA";
    if std::env::var_os(CHILD).is_some() {
        return true;
    }
    let test = std::env::current_exe().expect("executável do teste");
    let output = std::process::Command::new("sh")
        .args(["-c", "ulimit -v 409600 && exec \"$0\" --exact \"$1\""])
        .arg(test)
        .arg(name)
        .env(CHILD, "1")
        .output()
        .expect("sh");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

/// Arquivos de idioma cheios de nomes, numa pasta de nome comprido, que é guardada com cada um.
#[cfg(target_os = "linux")]
#[test]
fn nomes_antigos_demais_nao_esgotam_a_memoria() {
    use std::fmt::Write as _;
    if !with_little_memory("nomes_antigos_demais_nao_esgotam_a_memoria") {
        return;
    }
    let mut legacy = String::new();
    for n in 0..150_000 {
        writeln!(legacy, "item.x{n}Ingot.name=").expect("texto");
    }
    let mut jar = JarBuilder::new();
    for n in 0..5 {
        let folder = "n".repeat(400);
        jar = jar.file(&format!("assets/{n}{folder}/lang/en_us.lang"), &legacy);
    }
    drop(legacy);
    let bytes = jar.build();
    let found = read_materials(&bytes, sha256_hex(&bytes), &Limits::default()).expect("jar");
    assert!((1..=100_000).contains(&found.names.len()));
}

/// O mesmo com o arquivo de idioma da 1.13 em diante, num embutido de caminho comprido.
#[cfg(target_os = "linux")]
#[test]
fn nomes_demais_nao_esgotam_a_memoria() {
    use std::fmt::Write as _;
    if !with_little_memory("nomes_demais_nao_esgotam_a_memoria") {
        return;
    }
    let mut inner = JarBuilder::new().file("fabric.mod.json", fabric_mod_json("inner", "1", &[]));
    for folder in 0..5 {
        let mut keys = String::from("{");
        for n in 0..150_000 {
            write!(keys, r#""item.{folder}.x{n}_ingot":"","#).expect("texto");
        }
        keys.push_str(r#""x":""}"#);
        inner = inner.file(&format!("assets/{folder}/lang/en_us.json"), keys);
    }
    let path = format!("META-INF/jars/{}.jar", "n".repeat(450));
    let bytes = JarBuilder::new()
        .file("fabric.mod.json", fabric_mod_json("outer", "1", &[&path]))
        .stored(&path, inner.build())
        .build();
    let found = read_materials(&bytes, sha256_hex(&bytes), &Limits::default()).expect("jar");
    assert!((1..=100_000).contains(&found.names.len()));
}

/// Um `biome_modifier` que repete a mesma tag, e outros que a citam de novo.
#[cfg(target_os = "linux")]
#[test]
fn tag_repetida_num_biome_modifier_nao_esgota_a_memoria() {
    if !with_little_memory("tag_repetida_num_biome_modifier_nao_esgota_a_memoria") {
        return;
    }
    let ids: Vec<String> = (0..30_000).map(|n| format!(r#""a:p{n}""#)).collect();
    let repeated = vec![r##""#a:all""##; 30_000].join(",");
    let mut jar = JarBuilder::new()
        .file(
            "data/a/worldgen/configured_feature/f.json",
            ore("a:tin_ore"),
        )
        .file("data/a/worldgen/placed_feature/p0.json", placed("a:f"))
        .file(
            "data/a/tags/worldgen/placed_feature/all.json",
            tag(&ids.join(",")),
        );
    for n in 0..3 {
        jar = jar.file(
            &format!("data/a/forge/biome_modifier/m{n}.json"),
            modifier("forge:add_features", &format!("[{repeated}]")),
        );
    }
    let found = read(jar);
    let linked = |ores: &[warden_jarmeta::materials::OreFeature]| ores[0].biome_modifiers.len();
    assert_eq!((found.ores.len(), linked(&found.ores)), (1, 3));
}

/// Muitos arquivos da mesma tag, que só diferem nas maiúsculas do nome.
#[cfg(target_os = "linux")]
#[test]
fn a_mesma_tag_em_muitos_arquivos_nao_esgota_a_memoria() {
    use std::fmt::Write as _;
    if !with_little_memory("a_mesma_tag_em_muitos_arquivos_nao_esgota_a_memoria") {
        return;
    }
    let mut jar = JarBuilder::new();
    for file in 0..130_usize {
        let name: String = "aluminium"
            .chars()
            .enumerate()
            .map(|(at, c)| match file >> at & 1 {
                0 => c,
                _ => c.to_ascii_uppercase(),
            })
            .collect();
        let mut ids = String::with_capacity(512 * 1024);
        for n in 0..45_000 {
            write!(ids, r#""a:{:x}","#, file * 45_000 + n).expect("texto");
        }
        ids.pop();
        // Sem compressão, que só deixaria o teste lento.
        let path = format!("data/forge/tags/items/ingots/{name}.json");
        jar = jar.stored(&path, tag(&ids));
    }
    let bytes = jar.build();
    let found = read_materials(&bytes, sha256_hex(&bytes), &Limits::default()).expect("jar");
    assert!(found.partial);
}
