//! Leitura dos jars (camadas A e B), embutidos, Sinytra Connector, jars ruins, cache e o
//! relatório de um mod, com jars sintéticos e configs reais do corpus do S-R5-1.

mod common;

use std::path::PathBuf;

use common::{
    Ann, JarBuilder, Method, MixinClass, Part, Place, SPONGE, at, corpus, fabric_mod_json,
    injector, mixin_config, strs,
};
use warden_jarmeta::{Limits, Loader};
use warden_mixin::cache::XrayCache;
use warden_mixin::model::{ChangeKind, IssueKind};
use warden_mixin::overlap::{CrossContext, Risk};
use warden_mixin::pack::{CacheSlot, PackJar, PackScan, PackXray, ScanStats, scan_pack};
use warden_mixin::scan::{scan_jar_bytes, scan_jar_file};

const TARGET: &str = "net/minecraft/world/level/Level";

fn class(name: &str) -> MixinClass {
    MixinClass::new(name, TARGET).method("i", "()V", injector("Inject", "tick", at("HEAD", "")))
}

fn scan(jar: &[u8], loader: Loader) -> warden_mixin::model::JarScan {
    scan_jar_bytes(jar, "x.jar", loader, &Limits::default())
}

/// Um jar com descritores dos três loaders e uma config para cada.
fn multi_loader_jar() -> Vec<u8> {
    let mods_toml = "modLoader=\"javafml\"\nloaderVersion=\"[47,)\"\nlicense=\"MIT\"\n[[mods]]\nmodId=\"multi\"\nversion=\"2.0\"\n";
    let neo_toml = format!("{mods_toml}[[mixins]]\nconfig=\"neo.mixins.json\"\n");
    JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json("multi", "2.0", &["fabric.mixins.json"], &[], &[]),
        )
        .file("META-INF/mods.toml", mods_toml)
        .file("META-INF/neoforge.mods.toml", neo_toml)
        .file(
            "META-INF/MANIFEST.MF",
            "Manifest-Version: 1.0\r\nMixinConfigs: forge.mixins.json\r\n\r\n",
        )
        .file("fabric.mixins.json", mixin_config("x.f", &["F"], None))
        .file("forge.mixins.json", mixin_config("x.g", &["G"], None))
        .file("neo.mixins.json", mixin_config("x.n", &["N"], None))
        .class(&class("x/f/F"))
        .class(&class("x/g/G"))
        .class(&class("x/n/N"))
        .build()
}

#[test]
fn so_as_configs_do_loader_do_pack() {
    let jar = multi_loader_jar();
    let fabric = scan(&jar, Loader::Fabric);
    assert_eq!(fabric.mods[0].configs, vec!["fabric.mixins.json"]);
    assert!(!fabric.mods[0].connector);
    let forge = scan(&jar, Loader::Forge);
    assert_eq!(
        forge.mods[0].configs,
        vec!["forge.mixins.json"],
        "Forge: só o MixinConfigs do manifesto"
    );
    assert_eq!(forge.mods[0].mod_id, "multi");
    assert!(!forge.mods[0].connector);
    let neo = scan(&jar, Loader::NeoForge);
    assert_eq!(
        neo.mods[0].configs,
        vec!["neo.mixins.json", "forge.mixins.json"]
    );
    assert_eq!(neo.mods[0].classes.len(), 2);
}

#[test]
fn mod_fabric_em_pack_forge_e_do_connector() {
    let jar = JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json("fab", "1.0", &["fab.mixins.json"], &[], &[]),
        )
        .file("fab.mixins.json", mixin_config("x.f", &["F"], None))
        .class(&class("x/f/F"))
        .build();
    for loader in [Loader::Forge, Loader::NeoForge] {
        let scanned = scan(&jar, loader);
        assert!(scanned.mods[0].connector, "{loader:?}");
        assert_eq!(scanned.mods[0].classes.len(), 1);
    }
    assert!(!scan(&jar, Loader::Fabric).mods[0].connector);
}

#[test]
fn config_de_servidor_fica_de_fora_e_config_ausente_nao_e_erro() {
    let descriptor = r#"{"schemaVersion":1,"id":"a","version":"1","mixins":["a.mixins.json",{"config":"a.server.mixins.json","environment":"server"},"outro.mixins.json"]}"#;
    let jar = JarBuilder::new()
        .file("fabric.mod.json", descriptor)
        .file("a.mixins.json", mixin_config("x.a", &["A"], None))
        .file("a.server.mixins.json", mixin_config("x.s", &["S"], None))
        .class(&class("x/a/A"))
        .class(&class("x/s/S"))
        .build();
    let scanned = scan(&jar, Loader::Fabric);
    let module = &scanned.mods[0];
    assert_eq!(module.configs, vec!["a.mixins.json"]);
    assert_eq!(module.classes.len(), 1);
    assert_eq!(module.issues.len(), 1);
    assert_eq!(module.issues[0].kind, IssueKind::MissingConfig);
}

#[test]
fn jar_e_classes_ruins_nao_derrubam_a_analise() {
    // Zip quebrado.
    let broken = scan(b"isto nao e um zip", Loader::Fabric);
    assert_eq!(broken.mods[0].issues[0].kind, IssueKind::UnreadableJar);
    assert!(broken.mods[0].mod_id.starts_with('?'));

    // Config com JSON inválido, classe que falta, classe corrompida, classe sem @Mixin e uma
    // classe ofuscada (nomes curtos sem sentido) que é mixin de verdade.
    let jar = JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json("a", "1", &["bad.mixins.json", "a.mixins.json"], &[], &[]),
        )
        .file("bad.mixins.json", "{ não é json")
        .file(
            "a.mixins.json",
            mixin_config("a", &["Falta", "Ruim", "Comum", "a"], None),
        )
        .file(
            "a/Ruim.class",
            [0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 61, 0xFF, 0xFF, 1, 2, 3],
        )
        .class(&MixinClass::plain("a/Comum"))
        .class(&class("a/a"))
        .build();
    let scanned = scan(&jar, Loader::Fabric);
    let module = &scanned.mods[0];
    let kinds: Vec<IssueKind> = module.issues.iter().map(|i| i.kind).collect();
    assert!(kinds.contains(&IssueKind::InvalidConfig));
    assert!(kinds.contains(&IssueKind::MissingClass));
    assert!(kinds.contains(&IssueKind::UnreadableClass));
    assert!(kinds.contains(&IssueKind::NotAMixin));
    assert_eq!(module.classes.len(), 1, "a classe boa continua lida");
    assert_eq!(module.classes[0].name, "a/a");

    // O pack com o jar quebrado no meio continua.
    let dir = tempfile::tempdir().expect("temp");
    let good = dir.path().join("good.jar");
    let bad = dir.path().join("bad.jar");
    std::fs::write(&good, &jar).expect("jar");
    std::fs::write(&bad, b"PK\x03\x04 quebrado").expect("jar");
    let jars = vec![
        PackJar::new("mods/bad.pw.toml", bad),
        PackJar::new("mods/good.pw.toml", good),
        PackJar::new("mods/sumiu.pw.toml", dir.path().join("sumiu.jar")),
    ];
    let pack = scan_pack(&jars, Loader::Fabric, None, &Limits::default());
    assert_eq!(pack.items.len(), 3);
    assert_eq!(pack.items[1].1.mods[0].classes.len(), 1);
}

#[test]
fn embutidos_repetidos_ficam_com_a_maior_versao_e_no_empate_com_o_agregador() {
    let module = |version: &str| {
        JarBuilder::new()
            .file(
                "fabric.mod.json",
                fabric_mod_json("lib", version, &["lib.mixins.json"], &[], &[]),
            )
            .file("lib.mixins.json", mixin_config("x.lib", &["L"], None))
            .class(&class("x/lib/L"))
            .build()
    };
    let holder = |id: &str, nested: &[(&str, Vec<u8>)]| {
        let names: Vec<String> = nested
            .iter()
            .map(|(n, _)| format!("META-INF/jars/{n}"))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut jar = JarBuilder::new().file(
            "fabric.mod.json",
            fabric_mod_json(id, "1", &[], &[], &names),
        );
        for (n, bytes) in nested {
            jar = jar.stored(&format!("META-INF/jars/{n}"), bytes);
        }
        scan(&jar.build(), Loader::Fabric)
    };
    let small = holder("coroutil", &[("lib.jar", module("1.0"))]);
    let big = holder(
        "fabric-api",
        &[("lib.jar", module("1.0")), ("other.jar", module("0.1"))],
    );
    let newer = holder("newer", &[("lib.jar", module("1.1"))]);
    assert_eq!(small.mods.len(), 2);
    assert_eq!(small.mods[1].path, "META-INF/jars/lib.jar");

    let overlap_owner = |items: Vec<(String, warden_mixin::model::JarScan)>| {
        // Um terceiro mod altera o mesmo ponto: o dono da cópia escolhida aparece na sobreposição.
        let third = JarBuilder::new()
            .file(
                "fabric.mod.json",
                fabric_mod_json("z", "1", &["z.mixins.json"], &[], &[]),
            )
            .file("z.mixins.json", mixin_config("x.z", &["Z"], None))
            .class(&class("x/z/Z"))
            .build();
        let mut items = items;
        items.push(("mods/z.pw.toml".into(), scan(&third, Loader::Fabric)));
        let x = PackXray::build(
            PackScan {
                items,
                stats: ScanStats::default(),
            },
            &CrossContext::default(),
        );
        let owners: Vec<String> = x.overlaps[0].items.clone();
        owners
    };
    let owners = overlap_owner(vec![
        ("mods/coroutil.pw.toml".into(), small.clone()),
        ("mods/fabric-api.pw.toml".into(), big),
    ]);
    assert_eq!(
        owners,
        vec!["mods/fabric-api.pw.toml", "mods/z.pw.toml"],
        "empate: o agregador"
    );
    let owners = overlap_owner(vec![
        ("mods/coroutil.pw.toml".into(), small),
        ("mods/newer.pw.toml".into(), newer),
    ]);
    assert_eq!(
        owners,
        vec!["mods/newer.pw.toml", "mods/z.pw.toml"],
        "versão maior"
    );
}

#[test]
fn configs_reais_do_corpus_sao_lidas() {
    // A config real do sodium-extra (S-R5-1) num jar com as classes que ela lista.
    let config = std::fs::read_to_string(corpus(
        "fabric-1.20.1/sodium-extra-0.5.9+mc1.20.1/sodium-extra.mixins.json",
    ))
    .expect("corpus");
    let json: serde_json::Value = serde_json::from_str(&config).expect("json");
    let package = json["package"].as_str().expect("package").replace('.', "/");
    let mut listed: Vec<String> = Vec::new();
    for key in ["mixins", "client"] {
        if let Some(list) = json[key].as_array() {
            listed.extend(list.iter().filter_map(|v| v.as_str()).map(str::to_owned));
        }
    }
    assert!(listed.len() > 10);
    let mut jar = JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json(
                "sodium-extra",
                "0.5.9",
                &["sodium-extra.mixins.json"],
                &[],
                &[],
            ),
        )
        .file("sodium-extra.mixins.json", &config);
    for name in &listed {
        jar = jar.class(&class(&format!("{package}/{}", name.replace('.', "/"))));
    }
    let scanned = scan(&jar.build(), Loader::Fabric);
    assert_eq!(scanned.mods[0].classes.len(), listed.len());
    assert!(
        scanned.mods[0].issues.is_empty(),
        "{:?}",
        scanned.mods[0].issues
    );
    assert!(
        scanned.mods[0].classes.iter().all(|c| c.plugin),
        "a config real tem plugin"
    );
}

#[test]
fn cache_por_hash_reaproveita_e_percebe_mudancas() {
    let dir = tempfile::tempdir().expect("temp");
    let path = dir.path().join("a.jar");
    let jar = |n: &str| {
        JarBuilder::new()
            .file(
                "fabric.mod.json",
                fabric_mod_json("a", "1", &["a.mixins.json"], &[], &[]),
            )
            .file("a.mixins.json", mixin_config("x.a", &[n], None))
            .class(&class(&format!("x/a/{n}")))
            .build()
    };
    std::fs::write(&path, jar("A")).expect("jar");
    let cache = XrayCache::in_cache_dir(&dir.path().join("cache"));
    let slot = Some(CacheSlot {
        cache: &cache,
        key: "pack",
    });
    let jars = vec![PackJar::new("mods/a.pw.toml", path.clone())];
    let limits = Limits::default();

    let first = scan_pack(&jars, Loader::Fabric, slot, &limits);
    assert_eq!((first.stats.scanned, first.stats.hashed), (1, 1));
    assert!(
        dir.path().join("cache/xray/pack.bin").is_file(),
        "um arquivo binário só"
    );
    let second = scan_pack(&jars, Loader::Fabric, slot, &limits);
    assert_eq!(
        (second.stats.scanned, second.stats.hashed),
        (0, 0),
        "nada relido"
    );
    assert_eq!(first.items, second.items);

    // Mesmo conteúdo com data nova: refaz o hash, não relê.
    let bytes = std::fs::read(&path).expect("jar");
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&path, &bytes).expect("jar");
    let touched = scan_pack(&jars, Loader::Fabric, slot, &limits);
    assert_eq!((touched.stats.scanned, touched.stats.hashed), (0, 1));

    // Conteúdo novo: relê.
    std::fs::write(&path, jar("B")).expect("jar");
    let changed = scan_pack(&jars, Loader::Fabric, slot, &limits);
    assert_eq!(changed.stats.scanned, 1);
    assert_eq!(changed.items[0].1.mods[0].classes[0].name, "x/a/B");

    // Outro loader não usa o cache do Fabric.
    let forge = scan_pack(&jars, Loader::Forge, slot, &limits);
    assert_eq!(forge.stats.scanned, 1);

    // Cache corrompido: relê tudo sem erro.
    std::fs::write(dir.path().join("cache/xray/pack.bin"), b"lixo").expect("cache");
    assert_eq!(
        scan_pack(&jars, Loader::Fabric, slot, &limits)
            .stats
            .scanned,
        1
    );
}

#[test]
fn relatorio_do_mod() {
    let call = "Lnet/minecraft/class_2;method_3()V";
    let a = JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json("a", "1", &["a.mixins.json"], &[], &[]),
        )
        .file("a.mixins.json", mixin_config("x.a", &["A", "B"], None))
        .class(
            &MixinClass::new("x/a/A", TARGET)
                .method("r", "()V", injector("Redirect", "tick", at("INVOKE", call)))
                .method("h", "()V", injector("Inject", "save", at("HEAD", ""))),
        )
        .class(
            &MixinClass::new("x/a/B", "net/minecraft/Other")
                .overwrite("run")
                .priority(900),
        )
        .build();
    let b = JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json("b", "1", &["b.mixins.json"], &[], &[]),
        )
        .file("b.mixins.json", mixin_config("x.b", &["A"], None))
        .class(&MixinClass::new("x/b/A", TARGET).method(
            "r",
            "()V",
            injector("Redirect", "tick", at("INVOKE", call)),
        ))
        .build();
    let pack = PackScan {
        items: vec![
            ("mods/a.pw.toml".into(), scan(&a, Loader::Fabric)),
            ("mods/b.pw.toml".into(), scan(&b, Loader::Fabric)),
        ],
        stats: ScanStats::default(),
    };
    let x = PackXray::build(pack, &CrossContext::default());
    let report = x.mod_report("mods/a.pw.toml").expect("relatório");
    assert_eq!(report.configs, vec!["a.mixins.json"]);
    assert_eq!(report.class_count, 2);
    assert_eq!(report.change_count, 3);
    assert_eq!(report.point_count, 3);
    assert_eq!(report.shared_point_count, 1);
    assert_eq!(report.priorities, vec![900, 1000]);
    assert_eq!(report.overlaps.len(), 1);
    assert_eq!(report.overlaps[0].risk, Risk::High);
    assert_eq!(
        report.points[0].others,
        vec!["mods/b.pw.toml"],
        "o ponto disputado vem primeiro"
    );
    assert_eq!(report.points[0].risk, Some(Risk::High));
    assert!(
        report
            .counts
            .iter()
            .any(|c| c.kind == ChangeKind::Overwrite && c.count == 1)
    );
    assert!(x.mod_report("mods/nao-existe.pw.toml").is_none());

    // Um mod sem mixins.
    let plain = JarBuilder::new()
        .file("fabric.mod.json", fabric_mod_json("p", "1", &[], &[], &[]))
        .build();
    let x = PackXray::build(
        PackScan {
            items: vec![("mods/p.pw.toml".into(), scan(&plain, Loader::Fabric))],
            stats: ScanStats::default(),
        },
        &CrossContext::default(),
    );
    let report = x.mod_report("mods/p.pw.toml").expect("relatório");
    assert_eq!((report.change_count, report.class_count), (0, 0));
}

#[test]
fn le_do_disco_igual_a_memoria() {
    let dir = tempfile::tempdir().expect("temp");
    let path: PathBuf = dir.path().join("m.jar");
    let jar = multi_loader_jar();
    std::fs::write(&path, &jar).expect("jar");
    let from_file = scan_jar_file(&path, Loader::NeoForge, &Limits::default());
    let from_bytes = scan_jar_bytes(&jar, "m.jar", Loader::NeoForge, &Limits::default());
    assert_eq!(from_file, from_bytes);
    assert_eq!(
        scan_jar_file(
            &dir.path().join("x.jar"),
            Loader::Fabric,
            &Limits::default()
        )
        .mods[0]
            .issues[0]
            .kind,
        IssueKind::UnreadableJar
    );
}

/// Um mod Fabric com a config dada (texto cru) e as classes.
fn jar_with_config(config: impl AsRef<[u8]>, classes: &[MixinClass]) -> Vec<u8> {
    let mut jar = JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json("a", "1", &["a.mixins.json"], &[], &[]),
        )
        .file("a.mixins.json", config);
    for class in classes {
        jar = jar.class(class);
    }
    jar.build()
}

#[test]
fn config_que_o_gson_aceita_e_lida() {
    // O Mixin lê a config com o `Gson`, que aceita comentários e vírgula sobrando em lista. O caso
    // real é o Carry On (NeoForge 1.21.1), com a linha do refmap comentada.
    let config = r#"{
  "required": true,
  "package": "x.a", // pacote
  //"refmap": "a.refmap.json",
  /* as classes */
  "mixins": ["A",],
  "client": []
}"#;
    let with_bom = [b"\xEF\xBB\xBF".as_slice(), config.as_bytes()].concat();
    for text in [config.as_bytes(), &with_bom] {
        let scanned = scan(&jar_with_config(text, &[class("x/a/A")]), Loader::Fabric);
        let module = &scanned.mods[0];
        assert!(module.issues.is_empty(), "{:?}", module.issues);
        assert_eq!(module.configs, vec!["a.mixins.json"]);
        assert_eq!(module.classes.len(), 1);
    }
}

#[test]
fn classes_do_descritor_com_l_maiusculo_no_nome() {
    let mixin = MixinClass::new("x/a/A", TARGET).method(
        "h",
        "(I[[Lcom/outro/LevelLight;JLcom/outro/api/Local;)[Lcom/outro/LootList;",
        injector("Inject", "tick", at("HEAD", "")),
    );
    let jar = jar_with_config(mixin_config("x.a", &["A"], None), &[mixin]);
    let scanned = scan(&jar, Loader::Fabric);
    let refs = &scanned.mods[0].classes[0].refs;
    for expected in [
        "com/outro/LevelLight",
        "com/outro/api/Local",
        "com/outro/LootList",
    ] {
        assert!(refs.iter().any(|r| r == expected), "{expected}: {refs:?}");
    }
    assert!(refs.iter().all(|r| r.contains('/')), "{refs:?}");
}

/// Uma anotação cujo valor são `levels` listas, uma dentro da outra (3 bytes por nível).
fn nested_lists(levels: usize) -> Vec<Part> {
    vec![
        Part::Utf8("La/B;"),
        Part::Bytes(vec![0, 1]),
        Part::Utf8("value"),
        Part::Bytes([b'[', 0, 1].repeat(levels)),
        Part::Bytes(vec![b's']),
        Part::Utf8("fim"),
    ]
}

/// `levels` anotações, uma como valor da outra.
fn nested_annotations(levels: usize) -> Vec<Part> {
    let mut out = Vec::new();
    for _ in 0..levels {
        out.extend([
            Part::Utf8("La/B;"),
            Part::Bytes(vec![0, 1]),
            Part::Utf8("value"),
            Part::Bytes(vec![b'@']),
        ]);
    }
    out.extend([Part::Utf8("La/B;"), Part::Bytes(vec![0, 0])]);
    out
}

fn with_prefix(prefix: &[u8], annotation: Vec<Part>) -> Vec<Part> {
    let mut out = vec![Part::Bytes(prefix.to_vec())];
    out.extend(annotation);
    out
}

/// Cabeçalho do atributo de dentro: nome e tamanho do corpo.
fn inner_header(name: &'static str, length: usize) -> [Part; 2] {
    [Part::Utf8(name), Part::length(length)]
}

/// Corpo de um `Code` com `levels` atributos `Code`, um dentro do outro.
fn nested_code(levels: usize) -> Vec<Part> {
    // Pilha, variáveis, tamanho do código (1), o código, exceções e quantos atributos.
    let code = |attributes: u8| vec![0, 1, 0, 1, 0, 0, 0, 1, 0xB1, 0, 0, 0, attributes];
    let mut out = Vec::new();
    for level in (0..levels).rev() {
        out.push(Part::Bytes(code(1)));
        out.extend(inner_header("Code", 13 + level * 19));
    }
    out.push(Part::Bytes(code(0)));
    out
}

/// Corpo de um `Record` cujo componente tem outro `Record`, `levels` vezes.
fn nested_records(levels: usize) -> Vec<Part> {
    let mut out = Vec::new();
    for level in (0..levels).rev() {
        out.extend([
            Part::Bytes(vec![0, 1]),
            Part::Utf8("componente"),
            Part::Utf8("I"),
            Part::Bytes(vec![0, 1]),
        ]);
        out.extend(inner_header("Record", 2 + level * 14));
    }
    out.push(Part::Bytes(vec![0, 0]));
    out
}

/// Cada jeito de aninhar que o leitor de classes segue por recursão, com `levels` níveis.
fn nested_attributes(levels: usize) -> Vec<(&'static str, Vec<Part>)> {
    // Só o valor (sem tipo, número de elementos e nome), como no `AnnotationDefault`.
    let value_only = nested_lists(levels).split_off(3);
    // Alvo numa variável local (uma faixa) com um passo de caminho; depois, a anotação.
    let type_target = [0, 1, 0x40, 0, 1, 0, 0, 0, 1, 0, 2, 1, 0, 0];
    vec![
        (
            "RuntimeVisibleAnnotations",
            with_prefix(&[0, 1], nested_lists(levels)),
        ),
        (
            "RuntimeInvisibleAnnotations",
            with_prefix(&[0, 1], nested_annotations(levels)),
        ),
        (
            "RuntimeVisibleParameterAnnotations",
            with_prefix(&[2, 0, 0, 0, 1], nested_lists(levels)),
        ),
        (
            "RuntimeInvisibleParameterAnnotations",
            with_prefix(&[1, 0, 1], nested_annotations(levels)),
        ),
        (
            "RuntimeVisibleTypeAnnotations",
            with_prefix(&type_target, nested_lists(levels)),
        ),
        (
            "RuntimeInvisibleTypeAnnotations",
            with_prefix(&[0, 1, 0x13, 0], nested_annotations(levels)),
        ),
        ("AnnotationDefault", value_only),
        ("Code", nested_code(levels)),
        ("Record", nested_records(levels)),
    ]
}

/// Lê um jar com a classe boa `x/a/Boa` e a classe `x/a/Funda`, com o atributo dado; devolve se
/// a `Funda` foi lida.
fn reads_nested(place: Place, name: &str, body: Vec<Part>) -> bool {
    let deep = class("x/a/Funda").raw_attribute(place, name, body);
    let jar = jar_with_config(
        mixin_config("x.a", &["Funda", "Boa"], None),
        &[deep, class("x/a/Boa")],
    );
    let scanned = scan(&jar, Loader::Fabric);
    let module = &scanned.mods[0];
    let read = |name: &str| module.classes.iter().any(|c| c.name == name);
    assert!(read("x/a/Boa"), "a classe boa continua lida ({name})");
    if read("x/a/Funda") {
        assert!(module.issues.is_empty(), "{:?}", module.issues);
        return true;
    }
    assert_eq!(module.issues.len(), 1);
    assert_eq!(module.issues[0].kind, IssueKind::UnreadableClass);
    assert_eq!(module.issues[0].file, "x/a/Funda.class");
    false
}

#[test]
fn aninhamento_hostil_nao_estoura_a_pilha() {
    for (name, body) in nested_attributes(100_000) {
        for place in [Place::Class, Place::Field, Place::Method] {
            assert!(!reads_nested(place, name, body.clone()), "{name} {place:?}");
        }
    }
}

#[test]
fn aninhamento_normal_e_lido_e_o_limite_cabe_na_pilha() {
    // Cada teste roda numa thread de 2 MiB, a mesma pilha das threads do raio-x: a classe mais
    // funda que ainda passa pela conferência tem de caber nela.
    for place in [Place::Class, Place::Field, Place::Method] {
        let mut refused = std::collections::BTreeSet::new();
        for levels in 0..40 {
            for (name, body) in nested_attributes(levels) {
                let read = reads_nested(place, name, body);
                assert!(read || levels > 8, "{name} com {levels} níveis");
                assert!(!read || !refused.contains(name), "{name}: {levels} níveis");
                if !read {
                    refused.insert(name);
                }
            }
        }
        assert_eq!(refused.len(), 9, "todos têm limite: {refused:?}");
    }
}

/// Entrada do constant pool: o tipo, o que vem antes das referências e os índices apontados.
fn pool_entry(tag: u8, before: &[u8], targets: &[u16]) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend(before);
    out.extend(targets.iter().flat_map(|target| target.to_be_bytes()));
    out
}

/// 65 mil entradas do tipo dado, cada uma apontando para a anterior. Soltar a última solta todas,
/// uma dentro da outra.
fn pool_chain(tag: u8) -> Vec<Vec<u8>> {
    (0..65_000)
        .map(|previous| match tag {
            9..=12 => pool_entry(tag, &[], &[previous, previous]),
            15 => pool_entry(tag, &[1], &[previous]),
            17 | 18 => pool_entry(tag, &[0, 0], &[previous]),
            _ => pool_entry(tag, &[], &[previous]),
        })
        .collect()
}

#[test]
fn constant_pool_encadeado_nao_estoura_a_pilha() {
    for tag in [7, 8, 9, 10, 11, 12, 15, 16, 17, 18, 19, 20] {
        let jar = jar_with_config(
            mixin_config("x.a", &["Funda", "Boa"], None),
            &[
                class("x/a/Funda").pool(pool_chain(tag)),
                class("x/a/Boa"),
                // O outro caminho de leitura: só os textos.
                MixinClass::plain("x/RuimConfig")
                    .string("texto ruim")
                    .pool(pool_chain(tag)),
            ],
        );
        let scanned = scan(&jar, Loader::Fabric);
        let module = &scanned.mods[0];
        assert_eq!(module.classes.len(), 1, "tipo {tag}");
        assert_eq!(module.classes[0].name, "x/a/Boa");
        assert_eq!(module.issues.len(), 1, "tipo {tag}");
        assert_eq!(module.issues[0].kind, IssueKind::UnreadableClass);
        assert_eq!(module.issues[0].file, "x/a/Funda.class");
        assert!(!module.plugin_strings.iter().any(|s| s == "texto ruim"));
    }
}

#[test]
fn constant_pool_com_todas_as_referencias_do_formato_e_lido() {
    let text = |text: &str| {
        let mut out = vec![1, 0, u8::try_from(text.len()).expect("texto curto")];
        out.extend(text.as_bytes());
        out
    };
    let entries = vec![
        text("com/outro/Citada"),          // 1
        text("nome"),                      // 2
        text("()V"),                       // 3
        text("I"),                         // 4
        pool_entry(7, &[], &[1]),          // 5: classe
        pool_entry(8, &[], &[2]),          // 6: texto
        pool_entry(12, &[], &[2, 3]),      // 7: nome e tipo de método
        pool_entry(12, &[], &[2, 4]),      // 8: nome e tipo de campo
        pool_entry(9, &[], &[5, 8]),       // 9: campo
        pool_entry(10, &[], &[5, 7]),      // 10: método
        pool_entry(11, &[], &[5, 7]),      // 11: método de interface
        vec![5, 0, 0, 0, 0, 0, 0, 0, 1],   // 12: `long`, que ocupa dois índices
        Vec::new(),                        // 13
        pool_entry(15, &[1], &[9]),        // 14: ponteiro de campo
        pool_entry(15, &[5], &[10]),       // 15: de método
        pool_entry(15, &[9], &[11]),       // 16: de método de interface
        pool_entry(16, &[], &[3]),         // 17: tipo de método
        pool_entry(17, &[0, 0], &[8]),     // 18: constante dinâmica
        pool_entry(18, &[0, 0], &[7]),     // 19: `invokedynamic`
        pool_entry(19, &[], &[2]),         // 20: módulo
        pool_entry(20, &[], &[1]),         // 21: pacote
        pool_entry(7, &[], &[23]),         // 22: aponta para a frente
        text("com/outro/DeclaradaDepois"), // 23
    ];
    // Um método de bootstrap (o ponteiro 15, sem argumentos), que as entradas 18 e 19 usam.
    let bootstrap = vec![Part::Bytes(vec![0, 1, 0, 15, 0, 0])];
    let mixin =
        class("x/a/A")
            .pool(entries)
            .raw_attribute(Place::Class, "BootstrapMethods", bootstrap);
    let jar = jar_with_config(mixin_config("x.a", &["A"], None), &[mixin]);
    let scanned = scan(&jar, Loader::Fabric);
    let module = &scanned.mods[0];
    assert!(module.issues.is_empty(), "{:?}", module.issues);
    let refs = &module.classes[0].refs;
    for expected in ["com/outro/Citada", "com/outro/DeclaradaDepois"] {
        assert!(refs.iter().any(|r| r == expected), "{expected}: {refs:?}");
    }
}

#[test]
fn textos_de_classe_aninhada_demais_ficam_de_fora() {
    // Os plugins e as classes `*Config*` passam pelo outro caminho de leitura (só os textos).
    let config = |name: &str, text: &str, levels: usize| {
        MixinClass::plain(name).string(text).raw_attribute(
            Place::Class,
            "RuntimeVisibleAnnotations",
            with_prefix(&[0, 1], nested_lists(levels)),
        )
    };
    let jar = jar_with_config(
        mixin_config("x.a", &["A"], None),
        &[
            class("x/a/A"),
            config("x/BoaConfig", "texto bom", 2),
            config("x/RuimConfig", "texto ruim", 100_000),
        ],
    );
    let scanned = scan(&jar, Loader::Fabric);
    let strings = &scanned.mods[0].plugin_strings;
    assert!(strings.iter().any(|s| s == "texto bom"), "{strings:?}");
    assert!(!strings.iter().any(|s| s == "texto ruim"), "{strings:?}");
}

#[test]
fn alteracoes_demais_numa_classe_viram_too_large() {
    // Cada injetor vale por alvos × métodos × `@At`: poucos KB de classe virariam gigabytes.
    let names = |prefix: &str, count: usize| -> Vec<String> {
        (0..count).map(|i| format!("{prefix}{i}")).collect()
    };
    let mixin = |targets: usize, methods: usize, injectors: usize| {
        let methods = names("m", methods);
        let methods: Vec<&str> = methods.iter().map(String::as_str).collect();
        let mut class = MixinClass::new("x/a/A", TARGET);
        class.targets = names("a/T", targets);
        for i in 0..injectors {
            let inject = Ann::new(&format!("{SPONGE}injection/Inject"))
                .with("method", strs(&methods))
                .with("at", at("HEAD", ""));
            class = class.method(&format!("h{i}"), "()V", inject);
        }
        let jar = jar_with_config(mixin_config("x.a", &["A"], None), &[class]);
        scan(&jar, Loader::Fabric).mods.remove(0)
    };
    // Exatamente no teto (50 mil).
    let full = mixin(100, 100, 5);
    assert!(full.issues.is_empty(), "{:?}", full.issues);
    assert_eq!(full.classes[0].changes.len(), 50_000);
    // Um injetor só, e vários que só juntos passam do teto.
    for (targets, methods, injectors) in [(1000, 1000, 1), (100, 100, 6)] {
        let over = mixin(targets, methods, injectors);
        assert!(over.classes.is_empty());
        assert_eq!(over.issues.len(), 1);
        assert_eq!(over.issues[0].kind, IssueKind::TooLarge);
        assert!(over.other_annotations.is_empty(), "nada pela metade");
    }
}

/// Um texto de 60 KB, quase o maior que um `.class` guarda.
fn long_text(prefix: &str) -> String {
    format!("{prefix}{}", "a".repeat(60_000))
}

/// Lê um jar com a classe `x/a/Boa` e a classe `x/a/Cheia` (e o refmap, se houver), e confere que
/// só a boa foi lida: a outra é grande demais.
fn assert_too_large(what: &str, class_under_test: &MixinClass, refmap: Option<&str>) {
    let mut config = mixin_config("x.a", &["Cheia", "Boa"], None);
    if refmap.is_some() {
        config = config.replace("\"required\": true", "\"refmap\": \"a.refmap.json\"");
    }
    let mut jar = JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json("a", "1", &["a.mixins.json"], &[], &[]),
        )
        .file("a.mixins.json", config)
        .class(class_under_test)
        .class(&class("x/a/Boa"));
    if let Some(refmap) = refmap {
        jar = jar.file("a.refmap.json", refmap);
    }
    let scanned = scan(&jar.build(), Loader::Fabric);
    let module = &scanned.mods[0];
    let names: Vec<&str> = module.classes.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["x/a/Boa"], "{what}");
    let issues: Vec<(IssueKind, &str)> = module
        .issues
        .iter()
        .map(|issue| (issue.kind, issue.file.as_str()))
        .collect();
    assert_eq!(issues, [(IssueKind::TooLarge, "x/a/Cheia.class")], "{what}");
}

fn inject(methods: &[&str]) -> Ann {
    Ann::new(&format!("{SPONGE}injection/Inject"))
        .with("method", strs(methods))
        .with("at", at("HEAD", ""))
}

/// pb-70: cada referência ao mesmo texto é uma cópia dele. Uma classe de poucos KB que aponta
/// milhares de vezes para um texto de 60 KB pediria gigabytes, e é recusada.
#[test]
fn textos_repetidos_demais_numa_classe_viram_too_large() {
    let text = long_text("m");
    let repeated: Vec<&str> = std::iter::repeat_n(text.as_str(), 2000).collect();

    let in_a_list = class("x/a/Cheia").method("h", "()V", inject(&repeated));
    assert_too_large("lista de uma anotação", &in_a_list, None);

    let mut as_targets = class("x/a/Cheia");
    as_targets.string_targets = vec![text.clone(); 2000];
    assert_too_large("alvos por texto", &as_targets, None);

    let descriptor = format!("(L{text};)V");
    let mut in_members = class("x/a/Cheia");
    for i in 0..2000 {
        in_members = in_members.method(&format!("h{i}"), &descriptor, inject(&["tick"]));
    }
    assert_too_large("descritor de muitos métodos", &in_members, None);

    // Um atributo que a conferência da pilha não percorre: a lista de exceções de um método.
    let mut name = vec![1];
    name.extend(u16::try_from(text.len()).unwrap().to_be_bytes());
    name.extend(text.as_bytes());
    let mut exceptions = 2000u16.to_be_bytes().to_vec();
    exceptions.extend(std::iter::repeat_n([0, 2], 2000).flatten());
    let in_an_attribute = class("x/a/Cheia")
        .pool(vec![name, pool_entry(7, &[], &[1])])
        .raw_attribute(Place::Method, "Exceptions", vec![Part::Bytes(exceptions)]);
    assert_too_large("lista de exceções", &in_an_attribute, None);
}

/// pb-70: o refmap troca um nome curto pelo que quiser, e os alvos, métodos e `@At` multiplicam.
#[test]
fn texto_que_so_cresce_depois_da_classe_tambem_tem_teto() {
    let grown = "g".repeat(1024 * 1024);
    let refmap = format!(r#"{{"mappings":{{"x/a/Cheia":{{"m":"{grown}"}}}}}}"#);
    let mut by_refmap = class("x/a/Cheia");
    for i in 0..200 {
        by_refmap = by_refmap.method(&format!("h{i}"), "()V", inject(&["m"]));
    }
    assert_too_large("nomes do refmap", &by_refmap, Some(&refmap));

    let names = |prefix: &str| -> Vec<String> {
        (0..100)
            .map(|i| format!("{prefix}{i}{}", "n".repeat(3000)))
            .collect()
    };
    let methods = names("m");
    let methods: Vec<&str> = methods.iter().map(String::as_str).collect();
    let mut product = class("x/a/Cheia").method("h", "()V", inject(&methods));
    product.targets = names("a/T");
    assert_too_large("alvos × métodos", &product, None);
}

/// Uma classe grande de verdade (um texto enorme usado uma vez, milhares de alterações com nomes
/// compridos) continua lida.
#[test]
fn classe_normal_grande_continua_lida() {
    let methods: Vec<String> = (0..200)
        .map(|i| format!("method_{i}(Lnet/minecraft/client/render/WorldRenderer;FJZ)V"))
        .collect();
    let methods: Vec<&str> = methods.iter().map(String::as_str).collect();
    let mut big = class("x/a/A")
        .string(&long_text("texto"))
        .method("h", "()V", inject(&methods));
    big.targets = (0..20)
        .map(|i| format!("net/minecraft/server/level/ServerLevel{i}"))
        .collect();
    let jar = jar_with_config(mixin_config("x.a", &["A"], None), &[big]);
    let scanned = scan(&jar, Loader::Fabric);
    let module = &scanned.mods[0];
    assert!(module.issues.is_empty(), "{:?}", module.issues);
    assert!(module.classes[0].changes.len() >= 4000);
}

/// pb-70: o teto também vale para a soma do jar, senão muitas classes no limite enchem a memória.
#[test]
fn muitas_classes_no_limite_de_um_jar_tem_teto() {
    let methods: Vec<String> = (0..100)
        .map(|i| format!("m{i}{}", "n".repeat(7000)))
        .collect();
    let methods: Vec<&str> = methods.iter().map(String::as_str).collect();
    let names: Vec<String> = (0..20).map(|i| format!("C{i:02}")).collect();
    let classes: Vec<MixinClass> = names
        .iter()
        .map(|name| {
            let mut class = MixinClass::new(&format!("x/a/{name}"), TARGET).method(
                "h",
                "()V",
                inject(&methods),
            );
            class.targets = (0..10).map(|i| format!("a/T{i}")).collect();
            class
        })
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let jar = jar_with_config(mixin_config("x.a", &names, None), &classes);
    let scanned = scan(&jar, Loader::Fabric);
    let module = &scanned.mods[0];
    // Cada classe guarda perto de 7 MB; 64 MB cabem em nove.
    assert_eq!(module.classes.len(), 9);
    assert_eq!(module.issues.len(), 11);
    assert!(module.issues.iter().all(|i| i.kind == IssueKind::TooLarge));
}

/// O teto do que o raio-x guarda de um jar (`MAX_JAR_TEXT`).
const JAR_LIMIT: usize = 64 * 1024 * 1024;

/// Uma classe sem alteração nenhuma, só com 60 classes citadas de 60 KB cada.
fn cites_a_lot(name: &str) -> MixinClass {
    (0..60).fold(MixinClass::new(name, TARGET), |class, i| {
        class.refs(&long_text(&format!("r{i:02}")))
    })
}

/// pb-70: os problemas também guardam texto. Um `package` enorme com classes que não existem
/// repete o pacote em cada uma, e a leitura para quando o teto do jar acaba.
#[test]
fn classes_que_faltam_num_pacote_enorme_param_no_teto_do_jar() {
    let package = "p".repeat(1024 * 1024);
    let names: Vec<String> = (0..200).map(|i| format!("C{i}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let jar = jar_with_config(mixin_config(&package, &names, None), &[]);
    let scanned = scan(&jar, Loader::Fabric);
    let issues = &scanned.mods[0].issues;
    let kept: usize = issues.iter().map(|issue| issue.file.len()).sum();
    assert!(
        kept <= JAR_LIMIT,
        "{kept} bytes em {} problemas",
        issues.len()
    );
    // Para ali, e diz isso uma vez, com o nome da config.
    let last = issues.last().expect("há problemas");
    assert_eq!(
        (last.kind, last.file.as_str()),
        (IssueKind::TooLarge, "a.mixins.json")
    );
    assert!(issues.len() < 100, "{}", issues.len());
}

/// pb-70: a mesma classe listada muitas vezes é lida uma vez só.
#[test]
fn classe_repetida_na_config_e_lida_uma_vez() {
    let names = ["A"; 40];
    let jar = jar_with_config(mixin_config("x.a", &names, None), &[cites_a_lot("x/a/A")]);
    let scanned = scan(&jar, Loader::Fabric);
    let module = &scanned.mods[0];
    assert!(module.issues.is_empty(), "{:?}", module.issues);
    assert_eq!(module.classes.len(), 1);
}

/// pb-70: as classes citadas contam no teto do jar, mesmo sem nenhuma alteração.
#[test]
fn classes_citadas_contam_no_teto_do_jar() {
    let names: Vec<String> = (0..30).map(|i| format!("C{i:02}")).collect();
    let classes: Vec<MixinClass> = names
        .iter()
        .map(|name| cites_a_lot(&format!("x/a/{name}")))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let jar = jar_with_config(mixin_config("x.a", &names, None), &classes);
    let scanned = scan(&jar, Loader::Fabric);
    let module = &scanned.mods[0];
    let kept: usize = module
        .classes
        .iter()
        .flat_map(|class| &class.refs)
        .map(String::len)
        .sum();
    assert!(kept <= JAR_LIMIT, "{kept} bytes citados");
    // Cada classe cita perto de 3,6 MB; 64 MiB cabem em dezoito.
    assert_eq!(module.classes.len(), 18);
    assert_eq!(module.issues.len(), 12);
    assert!(module.issues.iter().all(|i| i.kind == IssueKind::TooLarge));
}

/// pb-70: os nomes que os refmaps ensinam também contam: cada config pode trazer o seu.
#[test]
fn nomes_aprendidos_dos_refmaps_contam_no_teto_do_jar() {
    let configs: Vec<String> = (0..80).map(|i| format!("c{i}.mixins.json")).collect();
    let listed: Vec<&str> = configs.iter().map(String::as_str).collect();
    let mut jar = JarBuilder::new().file(
        "fabric.mod.json",
        fabric_mod_json("a", "1", &listed, &[], &[]),
    );
    for (i, config) in configs.iter().enumerate() {
        let entries: Vec<String> = (0..10)
            .map(|j| format!(r#""n{j}{}":"method_{}""#, "a".repeat(100_000), i * 10 + j))
            .collect();
        let refmap = format!(r#"{{"mappings":{{"x/a/A":{{{}}}}}}}"#, entries.join(","));
        jar = jar
            .file(
                config,
                format!(r#"{{"package":"x.a","refmap":"r{i}.json","mixins":[]}}"#),
            )
            .file(&format!("r{i}.json"), refmap);
    }
    let scanned = scan(&jar.build(), Loader::Fabric);
    let module = &scanned.mods[0];
    assert_eq!(module.configs.len(), 80);
    let kept: usize = module
        .names
        .iter()
        .map(|(runtime, named)| runtime.len() + named.len())
        .sum();
    assert!(kept > JAR_LIMIT / 2, "os primeiros são aprendidos: {kept}");
    assert!(kept <= JAR_LIMIT, "{kept} bytes de nomes");
}

/// pb-70: os textos das classes de plugin e de config também contam.
#[test]
fn textos_das_classes_de_config_contam_no_teto_do_jar() {
    let mut classes = vec![class("x/a/A")];
    for i in 0..30 {
        classes.push(
            (0..15_000).fold(MixinClass::plain(&format!("x/C{i}Config")), |class, j| {
                class.string(&format!("{i:02}-{j:05}-{}", "t".repeat(180)))
            }),
        );
    }
    let jar = jar_with_config(mixin_config("x.a", &["A"], None), &classes);
    let scanned = scan(&jar, Loader::Fabric);
    let strings = &scanned.mods[0].plugin_strings;
    let kept: usize = strings.iter().map(String::len).sum();
    assert!(kept > JAR_LIMIT / 2, "os primeiros são guardados: {kept}");
    assert!(kept <= JAR_LIMIT, "{kept} bytes de textos");
}

/// pb-70: o mesmo arquivo de config, escrito de dois jeitos no descritor, é lido uma vez.
#[test]
fn config_repetida_com_barra_na_frente_e_lida_uma_vez() {
    let jar = JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json("a", "1", &["a.mixins.json", "/a.mixins.json"], &[], &[]),
        )
        .file("a.mixins.json", mixin_config("x.a", &["A"], None))
        .class(&class("x/a/A"))
        .build();
    let scanned = scan(&jar, Loader::Fabric);
    assert_eq!(scanned.mods[0].classes.len(), 1);
}

/// pb-70: o `plugin` de cada config é guardado até o fim da leitura do jar, para os textos da
/// classe dele, e conta no teto.
#[test]
fn plugins_das_configs_contam_no_teto_do_jar() {
    let plugin = "p".repeat(2 * 1024 * 1024);
    let config = mixin_config("x.a", &[], Some(&plugin));
    let names: Vec<String> = (0..40).map(|i| format!("c{i:02}.mixins.json")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut jar = JarBuilder::new().file(
        "fabric.mod.json",
        fabric_mod_json("a", "1", &names, &[], &[]),
    );
    for name in &names {
        jar = jar.file(name, &config);
    }
    let scanned = scan(&jar.build(), Loader::Fabric);
    let module = &scanned.mods[0];
    // 2 MB cada: 64 MiB cabem em trinta e um, e a leitura para na config seguinte.
    assert_eq!(module.configs.len(), 32);
    let issues: Vec<_> = module
        .issues
        .iter()
        .map(|i| (i.kind, i.file.as_str()))
        .collect();
    assert_eq!(issues, [(IssueKind::TooLarge, "c31.mixins.json")]);
}

/// Um jar com `count` embutidos, cada um declarando a config `config` e trazendo `entries`.
fn with_nested_configs(count: usize, config: &str, entries: &[(&str, String)]) -> Vec<u8> {
    let names: Vec<String> = (0..count)
        .map(|i| format!("META-INF/jars/n{i:02}.jar"))
        .collect();
    let mut outer = JarBuilder::new();
    for (i, name) in names.iter().enumerate() {
        let id = format!("n{i:02}");
        let mut nested = JarBuilder::new().file(
            "fabric.mod.json",
            fabric_mod_json(&id, "1", &[config], &[], &[]),
        );
        for (entry, content) in entries {
            nested = nested.file(entry, content);
        }
        outer = outer.file(name, nested.build());
    }
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    outer
        .file(
            "fabric.mod.json",
            fabric_mod_json("a", "1", &[], &[], &names),
        )
        .build()
}

/// pb-70: o nome da config, como o descritor a escreve, fica guardado e conta no teto do jar.
#[test]
fn nomes_das_configs_contam_no_teto_do_jar() {
    let written = format!("{}c.json", "/".repeat(1024 * 1024));
    let jar = with_nested_configs(70, &written, &[("c.json", mixin_config("x", &[], None))]);
    let scanned = scan(&jar, Loader::Fabric);
    assert_eq!(scanned.mods.len(), 71);
    let kept: usize = scanned
        .mods
        .iter()
        .flat_map(|module| &module.configs)
        .map(String::len)
        .sum();
    assert!(kept > JAR_LIMIT / 2, "os primeiros são guardados: {kept}");
    assert!(kept <= JAR_LIMIT, "{kept} bytes de nomes de config");
}

/// pb-70: com o teto já gasto, o aviso de cada embutido não repete um nome enorme.
#[test]
fn aviso_depois_do_teto_nao_guarda_o_nome_inteiro() {
    let written = "c".repeat(1024 * 1024);
    let jar = with_nested_configs(70, &written, &[]);
    let scanned = scan(&jar, Loader::Fabric);
    assert_eq!(scanned.mods.len(), 71);
    let kept: usize = scanned
        .mods
        .iter()
        .flat_map(|module| &module.issues)
        .map(|issue| issue.file.len())
        .sum();
    assert!(kept > JAR_LIMIT / 2, "os primeiros são guardados: {kept}");
    assert!(kept <= JAR_LIMIT, "{kept} bytes de problemas");
}

/// pb-70: as opções desligadas no descritor de cada jar embutido também contam no teto.
#[test]
fn opcoes_desligadas_contam_no_teto_do_jar() {
    // Cada bloco vale para as três famílias: menos bytes para passar do teto.
    let tail = "o".repeat(1_800);
    let options = (0..600).fold(String::new(), |all, i| {
        all + &format!(
            "lithium:options canary:options radium:options {{mixin.{i:04}{tail}=false}} "
        )
    });
    let names: Vec<String> = (0..25)
        .map(|i| format!("META-INF/jars/n{i:02}.jar"))
        .collect();
    let mut outer = JarBuilder::new();
    for (i, name) in names.iter().enumerate() {
        let descriptor = format!(
            r#"{{"schemaVersion": 1, "id": "n{i:02}", "version": "1", "custom": {{"a": "{options}"}}}}"#
        );
        let nested = JarBuilder::new()
            .file("fabric.mod.json", descriptor)
            .build();
        outer = outer.file(name, nested);
    }
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let jar = outer
        .file(
            "fabric.mod.json",
            fabric_mod_json("a", "1", &[], &[], &names),
        )
        .build();
    let scanned = scan(&jar, Loader::Fabric);
    let kept: usize = scanned
        .mods
        .iter()
        .flat_map(|module| &module.disables)
        .map(String::len)
        .sum();
    assert!(kept > JAR_LIMIT / 2, "as primeiras são guardadas: {kept}");
    assert!(kept <= JAR_LIMIT, "{kept} bytes de opções");
}

// --- descritores de método ---

fn descriptor_with(parameters: usize) -> String {
    format!("({})V", "I".repeat(parameters))
}

/// Uma classe com `count` métodos sem anotação, todos com o mesmo descritor.
fn with_plain_methods(count: usize, parameters: usize) -> MixinClass {
    let mut class = MixinClass::new("x/a/Cheia", TARGET);
    for i in 0..count {
        class.methods.push(Method {
            name: format!("m{i}"),
            descriptor: descriptor_with(parameters),
            annotations: Vec::new(),
        });
    }
    class
}

/// A JVM aceita até 255 parâmetros. O `cafebabe` desmonta cada um numa estrutura, então um
/// descritor de 65 mil letras pediria centenas de MB.
#[test]
fn descritor_com_mais_de_255_parametros_e_recusado() {
    let read = |class: MixinClass| {
        let jar = jar_with_config(mixin_config("x.a", &["Cheia"], None), &[class]);
        let scanned = scan(&jar, Loader::Fabric);
        let module = &scanned.mods[0];
        (
            module.classes.len(),
            module.issues.iter().map(|i| i.kind).collect::<Vec<_>>(),
        )
    };
    assert_eq!(read(with_plain_methods(1, 255)), (1, vec![]));
    assert_eq!(
        read(with_plain_methods(1, 256)),
        (0, vec![IssueKind::UnreadableClass])
    );

    // O `cafebabe` também desmonta o descritor de um método citado (tipo 12) e o de um tipo de
    // método (tipo 16) no constant pool.
    let text = descriptor_with(256);
    let mut long = vec![1];
    long.extend(u16::try_from(text.len()).unwrap().to_be_bytes());
    long.extend(text.as_bytes());
    let name = vec![1, 0, 1, b'm'];
    let cited = [
        vec![long.clone(), name, pool_entry(12, &[], &[2, 1])],
        vec![long, pool_entry(16, &[], &[1])],
    ];
    for pool in cited {
        let class = MixinClass::new("x/a/Cheia", TARGET).pool(pool);
        assert_eq!(read(class), (0, vec![IssueKind::UnreadableClass]));
    }
}

/// Dentro dos 255, muitos métodos ainda somam: cada parâmetro conta no teto da classe.
#[test]
fn muitos_metodos_com_descritor_comprido_viram_too_large() {
    assert_too_large(
        "descritores compridos",
        &with_plain_methods(2000, 255),
        None,
    );
}
