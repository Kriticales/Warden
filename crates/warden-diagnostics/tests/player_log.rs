//! T30 (W-06): com logs reais inteiros, a lista de mods sai como um script à parte a contou e a
//! versão certa de um pack com 5 versões salvas é identificada. O pack é um repositório de
//! verdade, com `.pw.toml`, tags e publicação; os índices dos jars vêm do cache da
//! `warden-jarmeta`. A origem dos logs está em `corpus-player/FIXTURES.md`.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr,
    clippy::unwrap_used
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use warden_diagnostics::modlist::{
    History, ListOrigin, ListedMod, ModList, Verdict, compare, extract, read_history,
};
use warden_diagnostics::player_redact::{MAX_INPUT, redact, redactor};
use warden_diagnostics::{AnalysisContext, LogLoader, RedactionProfile, analyze_text};
use warden_jarmeta::index::{
    INDEX_FORMAT, IndexedJar, IndexedMod, JarIndex, JarIndexCache, sha256_hex,
};
use warden_jarmeta::{DescriptorKind, Loader};
use warden_packwiz::{HashFormat, Metafile, ModrinthFile, PackManifest, Side};
use warden_versioning::publish::PublishRequest;
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion};

const FORGE_1_7: &str =
    "corpus-assinatura/forge-1.7.10-ticking-block-entity-thaumic/crash-reports/crash.txt";
const FORGE_1_12: &str =
    "corpus-assinatura/forge-1.12.2-jei-rendering-ingredient/crash-reports/crash.txt";
const FORGE_1_20: &str = "corpus-assinatura/forge-1.20.1-servidor-fastutil/crash-reports/crash.txt";
const NEOFORGE: &str = "corpus-assinatura/neoforge-1.21.1-zume-indice/crash-reports/crash.txt";
const FABRIC_LOG: &str = "corpus-assinatura/fabric-1.21.1-log-mixin-flywheel/latest.log";
const FABRIC_CRASH: &str =
    "corpus-assinatura/fabric-1.21.1-entrypoint-beachparty/crash-reports/crash.txt";
const PRISM: &str = "corpus/codex-fabric-26-2-client/latest.log";
const NEOFORGE_LOG: &str = "corpus/codex-neoforge-1-21-3-client/latest.log";

fn tests_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn log(path: &str) -> String {
    let bytes = fs::read(tests_dir().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
    String::from_utf8_lossy(&bytes).into_owned()
}

#[derive(Deserialize)]
struct Expected {
    log: Vec<ExpectedLog>,
}

#[derive(Deserialize)]
struct ExpectedLog {
    arquivo: String,
    arquivos: usize,
    ids: usize,
    embutidos: usize,
    #[serde(default)]
    optifine: bool,
    #[serde(default)]
    cortado: bool,
}

#[test]
fn listas_reais_como_o_script_a_parte_contou() {
    let expected: Expected = toml::from_str(&log("corpus-player/esperado.toml")).unwrap();
    let mut wrong = Vec::new();
    for case in &expected.log {
        let list = extract(&log(&case.arquivo));
        let files = list.mods.iter().filter(|m| m.filename.is_some()).count();
        let ids = list
            .mods
            .iter()
            .filter(|m| m.filename.is_none() && !m.nested)
            .count();
        let nested = list.mods.iter().filter(|m| m.nested).count();
        let want = (
            case.arquivos + usize::from(case.optifine),
            case.ids,
            case.embutidos,
        );
        if (files, ids, nested) != want || list.truncated != case.cortado {
            wrong.push(format!(
                "{}: esperado {want:?}, lido {:?}, cortado {}",
                case.arquivo,
                (files, ids, nested),
                list.truncated
            ));
        }
        // O nome da pasta do corpus adversário diz o loader e o Minecraft.
        if let Some(name) = case.arquivo.strip_prefix("corpus-assinatura/") {
            let mut parts = name.split('-');
            let loader = match parts.next().unwrap() {
                "forge" => LogLoader::Forge,
                "neoforge" => LogLoader::NeoForge,
                _ => LogLoader::Fabric,
            };
            if list.loader != Some(loader) || list.minecraft.as_deref() != parts.next() {
                wrong.push(format!("{name}: {:?} {:?}", list.loader, list.minecraft));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn linhas_reais_de_cada_formato() {
    let has = |path: &str, file: Option<&str>, id: Option<&str>, version: Option<&str>| {
        let list = extract(&log(path));
        assert!(
            list.mods.iter().any(|m| m.filename.as_deref() == file
                && m.id.as_deref() == id
                && m.version.as_deref() == version),
            "{path}: {file:?} {id:?} {version:?}"
        );
    };
    has(
        FORGE_1_7,
        Some("NotEnoughItems-2.8.111-GTNH.jar"),
        Some("NotEnoughItems"),
        Some("2.8.111-GTNH"),
    );
    has(
        FORGE_1_12,
        Some("tweakersconstruct-1.12.2-1.6.1.jar"),
        Some("tweakersconstruct"),
        Some("1.12.2-1.6.1"),
    );
    has(
        FORGE_1_12,
        Some("OptiFine_1.12.2_HD_U_G5.jar"),
        Some("optifine"),
        Some("1.12.2_HD_U_G5"),
    );
    has(
        FORGE_1_20,
        Some("saturn-mc1.20.1-0.1.3.jar"),
        Some("saturn"),
        Some("0.1.3"),
    );
    has(
        NEOFORGE,
        Some("create-1.21.1-6.0.10.jar"),
        Some("create"),
        Some("6.0.10"),
    );
    has(
        FABRIC_LOG,
        None,
        Some("fabric-api"),
        Some("0.116.11+1.21.1"),
    );
    has(FABRIC_CRASH, None, Some("accelerateddecay"), Some("21.0.0"));
    has(
        PRISM,
        Some("caxton-fabric-26.2-1.1.0-alpha.2.jar"),
        None,
        None,
    );
    has(
        "corpus/spike-forge-mixin/output.log",
        Some("wardenfalhas-forge.jar"),
        None,
        None,
    );
    has(
        "corpus/spike-neo-mixin/output.log",
        Some("wardenfalhas-neoforge.jar"),
        None,
        None,
    );
}

// -------------------------------------------------------------------------------------------
// O pack de teste

/// Um jar de uma versão do pack: o que o `.pw.toml` diz e o que há dentro do jar.
#[derive(Debug, Clone, PartialEq)]
struct Jar {
    filename: String,
    id: String,
    version: String,
}

struct Pack {
    dir: tempfile::TempDir,
    repo: PackRepo,
    cache: JarIndexCache,
    minecraft: String,
    loader: LogLoader,
}

fn identity() -> Identity {
    Identity::for_pack("Autor de Teste", None)
}

fn at(minutes: i64) -> Moment {
    Moment::new(1_790_866_800 + minutes * 60, -180)
}

impl Pack {
    fn new(minecraft: &str, loader: LogLoader) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("pack");
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(root.join("LEIA.md"), "pack de teste\n").unwrap();
        let repo = PackRepo::init(&root, InitialPoint::Created, &identity(), at(0)).unwrap();
        Self {
            cache: JarIndexCache::new(dir.path().join("jarindex")),
            repo,
            dir,
            minecraft: minecraft.to_owned(),
            loader,
        }
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("pack")
    }

    /// Grava os `.pw.toml`, o `index.toml` e o `pack.toml`, guarda os índices dos jars no cache e
    /// salva a versão.
    fn save(&self, version: &str, minute: i64, jars: &[Jar]) {
        let root = self.root();
        fs::remove_dir_all(root.join("mods")).unwrap();
        fs::create_dir_all(root.join("mods")).unwrap();
        let loader = match self.loader {
            LogLoader::Forge => Loader::Forge,
            LogLoader::NeoForge => Loader::NeoForge,
            _ => Loader::Fabric,
        };
        let mut index = "hash-format = \"sha256\"\n".to_owned();
        for (number, jar) in jars.iter().enumerate() {
            let sha256 = sha256_hex(format!("{jar:?}").as_bytes());
            let metafile = Metafile::modrinth(
                &ModrinthFile {
                    title: jar.id.clone(),
                    project_id: "projeto".to_owned(),
                    version_id: "versao".to_owned(),
                    filename: jar.filename.clone(),
                    url: "https://cdn.modrinth.com/data/a/versions/b/c.jar".to_owned(),
                    hash_format: HashFormat::Sha256,
                    hash: sha256.clone(),
                },
                Side::Both,
            )
            .to_toml_string();
            let path = format!("mods/{number}.pw.toml");
            fs::write(root.join(&path), &metafile).unwrap();
            write!(
                index,
                "\n[[files]]\nfile = \"{path}\"\nhash = \"{}\"\nmetafile = true\n",
                sha256_hex(metafile.as_bytes())
            )
            .unwrap();
            let module = IndexedMod {
                id: jar.id.clone(),
                version: Some(jar.version.clone()),
                source: DescriptorKind::FabricModJson,
                loaders: vec![loader],
            };
            self.cache
                .store(&JarIndex {
                    format: INDEX_FORMAT,
                    sha256,
                    jars: vec![IndexedJar {
                        path: String::new(),
                        parent: None,
                        mods: vec![module],
                        artifact: None,
                        artifact_version: None,
                        packages: Vec::new(),
                    }],
                    mixin_configs: Vec::new(),
                })
                .unwrap();
        }
        fs::write(root.join("index.toml"), &index).unwrap();
        fs::write(root.join("pack.toml"), self.manifest(version, &index)).unwrap();
        self.repo
            .save_version(&SaveVersion {
                version,
                tag_message: "",
                identity: &identity(),
                when: at(minute),
                mark_final: true,
            })
            .unwrap();
    }

    fn manifest(&self, version: &str, index: &str) -> String {
        let mut manifest = PackManifest::new("Pack de Teste", &self.minecraft);
        version.clone_into(&mut manifest.version);
        manifest.index.hash = sha256_hex(index.as_bytes());
        let key = match self.loader {
            LogLoader::Forge => "forge",
            LogLoader::NeoForge => "neoforge",
            _ => "fabric",
        };
        manifest
            .versions
            .get_or_insert_with(BTreeMap::new)
            .insert(key.to_owned(), "1".to_owned());
        manifest.to_toml_string()
    }

    /// Publica a versão com um `index.toml` refeito, como a exportação faz. Devolve o SHA-256 do
    /// `pack.toml` que os jogadores recebem.
    fn publish(&self, version: &str, minute: i64) -> String {
        let index = format!("hash-format = \"sha256\"\n# publicado {version}\n");
        let manifest = self.manifest(version, &index);
        let hash = sha256_hex(manifest.as_bytes());
        let tree = BTreeMap::from([
            ("pack.toml".to_owned(), manifest.into_bytes()),
            ("index.toml".to_owned(), index.into_bytes()),
        ]);
        let prepared = self
            .repo
            .prepare_publication(&PublishRequest {
                version,
                tree: &tree,
                notes: "",
                pack_name: "Pack de Teste",
                identity: &identity(),
                when: at(minute),
            })
            .unwrap();
        self.repo.record_publication(&prepared).unwrap();
        hash
    }

    fn history(&self, list: &ModList) -> History {
        read_history(&self.repo, list, &self.cache, &mut |_, _| None).unwrap()
    }

    fn verdict(&self, list: &ModList) -> Verdict {
        compare(list, &self.history(list))
    }
}

/// O nome que o Forge cortou, com o fim de volta.
fn with_end(file: String) -> String {
    if Path::new(&file).extension().is_some_and(|end| end == "jar") {
        return file;
    }
    match [".ja", ".j", "."].iter().find(|cut| file.ends_with(*cut)) {
        Some(cut) => format!("{}.jar", file.trim_end_matches(cut)),
        None => format!("{file}-fim.jar"),
    }
}

/// Um log real e a lista de mods dele, lida por `corpus-player/gabarito.py`, que não usa o Warden.
struct Real {
    log: &'static str,
    gabarito: &'static str,
    minecraft: &'static str,
    loader: LogLoader,
}

const REAL: [Real; 7] = [
    real(FORGE_1_20, "forge-1.20.1", "1.20.1", LogLoader::Forge),
    real(FABRIC_LOG, "fabric-1.21.1-log", "1.21.1", LogLoader::Fabric),
    real(FORGE_1_12, "forge-1.12.2", "1.12.2", LogLoader::Forge),
    real(FORGE_1_7, "forge-1.7.10", "1.7.10", LogLoader::Forge),
    real(NEOFORGE, "neoforge-1.21.1", "1.21.1", LogLoader::NeoForge),
    real(
        FABRIC_CRASH,
        "fabric-1.21.1-crash",
        "1.21.1",
        LogLoader::Fabric,
    ),
    real(PRISM, "prism-26.2", "26.2", LogLoader::Fabric),
];

const fn real(
    log: &'static str,
    gabarito: &'static str,
    minecraft: &'static str,
    loader: LogLoader,
) -> Real {
    Real {
        log,
        gabarito,
        minecraft,
        loader,
    }
}

impl Real {
    /// Arquivo, id, versão e se veio dentro de outro jar.
    fn mods(&self) -> Vec<[String; 4]> {
        log(&format!("corpus-player/mods/{}.tsv", self.gabarito))
            .lines()
            .map(|line| {
                let cells: Vec<String> = line.split('\t').map(str::to_owned).collect();
                cells.try_into().unwrap()
            })
            .collect()
    }

    /// Os jars da pasta do jogador, com os nomes escondidos ou cortados completados.
    fn jars(&self) -> Vec<Jar> {
        let whole = |text: &str| text.replace("**.**.**.**", "15.20.0.106").replace('∙', ".");
        self.mods()
            .into_iter()
            .filter(|[.., nested]| nested.is_empty())
            .map(|[file, id, version, _]| {
                let id = if id.is_empty() { file.clone() } else { id };
                let file = if file.is_empty() {
                    format!("{id}.jar")
                } else {
                    file
                };
                Jar {
                    filename: with_end(whole(&file)),
                    version: whole(if version.is_empty() { "1.0" } else { &version }),
                    id,
                }
            })
            .collect()
    }
}

/// O que o Warden lê de cada log real é o que o script à parte leu, linha por linha.
#[test]
fn listas_reais_iguais_as_do_script_a_parte() {
    for real in &REAL {
        let read: Vec<[String; 4]> = extract(&log(real.log))
            .mods
            .into_iter()
            // A linha do OptiFine não é da lista do Forge.
            .filter(|listed| listed.id.as_deref() != Some("optifine"))
            .map(|listed| {
                assert_eq!(
                    listed.version.is_none(),
                    listed.hidden || listed.id.is_none()
                );
                [
                    listed.filename.unwrap_or_default(),
                    listed.id.unwrap_or_default(),
                    listed.version.unwrap_or_default(),
                    if listed.nested { "embutido" } else { "" }.to_owned(),
                ]
            })
            .collect();
        let expected: Vec<[String; 4]> = real
            .mods()
            .into_iter()
            .map(|[file, id, version, nested]| {
                let hidden = version.contains("**") || version.contains('∙');
                [
                    file,
                    id,
                    if hidden { String::new() } else { version },
                    nested,
                ]
            })
            .collect();
        assert_eq!(read, expected, "{}", real.gabarito);
    }
}

fn older(jar: &Jar) -> Jar {
    Jar {
        filename: format!("{}-0.0.1-antiga.jar", jar.id),
        version: "0.0.1-antiga".to_owned(),
        id: jar.id.clone(),
    }
}

/// 5 versões em que só a 1.2.0 é a do log: antes, faltam mods e há outras versões; depois, há
/// mods novos e outros que saíram.
fn pack_with_five_versions(real: &Real) -> Pack {
    let pack = Pack::new(real.minecraft, real.loader);
    let jars = real.jars();
    let end = jars.len() - 1;
    let extra = |name: &str| Jar {
        filename: format!("{name}-1.0.jar"),
        id: name.to_owned(),
        version: "1.0".to_owned(),
    };
    let mut second = jars.clone();
    second[end] = older(&jars[end]);
    let mut first = second.clone();
    first.remove(0);
    let mut fourth = jars.clone();
    fourth.push(extra("novidade"));
    let mut fifth = fourth.clone();
    fifth.remove(1);
    fifth.push(extra("outra-novidade"));
    for (number, jars) in [first, second, jars, fourth, fifth].iter().enumerate() {
        let minute = 10 * i64::try_from(number + 1).unwrap();
        pack.save(&format!("1.{number}.0"), minute, jars);
    }
    pack
}

/// CA-T30-02: com logs reais dos quatro formatos da SPEC (e mais três), a 1.2.0 é a escolhida
/// entre as 5 versões salvas. CA-T30-03: ela é antiga, porque a atual é a 1.4.0.
#[test]
fn ca_t30_02_log_real_identifica_a_versao_entre_cinco() {
    for real in &REAL {
        let path = real.gabarito;
        // Como no Warden: a lista sai da cópia redigida.
        let text = log(real.log);
        let redactor = redactor(&[&text], RedactionProfile::new()).unwrap();
        let mut list = extract(&redact(&text, &redactor).unwrap());
        list.mods
            .retain(|listed| listed.id.as_deref() != Some("optifine"));
        let pack = pack_with_five_versions(real);
        let history = pack.history(&list);
        assert_eq!(history.candidates.len(), 5, "{path}");
        assert_eq!(history.current.as_ref().unwrap().version, "1.4.0");
        assert!(history.unread.is_empty() && history.unreadable.is_empty());
        let verdict = compare(&list, &history);
        let Verdict::Identified { comparison } = &verdict else {
            panic!("{path}: {verdict:#?}");
        };
        assert_eq!(comparison.release.version, "1.2.0", "{path}");
        assert!(comparison.release.outdated, "{path}");
        assert!(comparison.tied.is_empty(), "{path}: {:?}", comparison.tied);
        let top = list.mods.iter().filter(|listed| !listed.nested).count();
        assert_eq!(
            usize::try_from(comparison.agreeing()).unwrap(),
            top,
            "{path}"
        );
        let hidden = list.mods.iter().filter(|m| m.hidden && !m.nested).count();
        assert!(comparison.hidden.len() <= hidden, "{path}");
    }
}

/// Um log real da 1.2.0 comparado só com a 1.4.0: as diferenças são as que existem.
#[test]
fn ca_t30_03_diferencas_com_um_log_real() {
    let mut list = extract(&log(FORGE_1_20));
    let pack = Pack::new("1.20.1", LogLoader::Forge);
    let mut newer = REAL[0].jars();
    newer[0] = Jar {
        filename: "saturn-mc1.20.1-0.2.0.jar".to_owned(),
        id: "saturn".to_owned(),
        version: "0.2.0".to_owned(),
    };
    newer.push(Jar {
        filename: "novidade-1.0.jar".to_owned(),
        id: "novidade".to_owned(),
        version: "1.0".to_owned(),
    });
    pack.save("1.5.0", 10, &newer);
    list.mods.push(ListedMod {
        filename: Some("OptiFine_1.20.1_HD_U_I6.jar".to_owned()),
        ..ListedMod::default()
    });
    let verdict = pack.verdict(&list);
    let Verdict::Near { comparison } = &verdict else {
        panic!("{verdict:#?}");
    };
    assert_eq!(comparison.missing, ["novidade"]);
    assert_eq!(comparison.changed.len(), 1);
    assert_eq!(comparison.changed[0].player, "0.1.3");
    assert_eq!(comparison.changed[0].pack, "0.2.0");
    assert_eq!(comparison.extra.len(), 1);
    assert_eq!(comparison.extra[0].label(), "OptiFine_1.20.1_HD_U_I6.jar");
}

/// CA-T30-02: o hash do `packwiz.json` é o do `pack.toml` **publicado**, que a exportação refaz,
/// e vale mesmo depois de outra publicação e fora das 20 mais novas.
#[test]
fn ca_t30_02_packwiz_json_e_exato() {
    let pack = Pack::new("1.20.1", LogLoader::Forge);
    let jar = |number: usize| Jar {
        filename: format!("mod{number}-1.0.jar"),
        id: format!("mod{number}"),
        version: "1.0".to_owned(),
    };
    let mut jars = Vec::new();
    let mut hashes = Vec::new();
    for number in 0..25 {
        jars.push(jar(number));
        let version = format!("1.{number}.0");
        let minute = i64::try_from(number).unwrap() * 10 + 10;
        pack.save(&version, minute, &jars);
        if number < 24 {
            hashes.push(pack.publish(&version, minute + 1));
        }
    }
    let manifest = log("corpus-player/packwiz.json").replace(&"A".repeat(64), &hashes[1]);
    let mut list = extract(&manifest);
    let verdict = pack.verdict(&list);
    let Verdict::Exact {
        release,
        comparison,
    } = &verdict
    else {
        panic!("{verdict:#?}");
    };
    assert_eq!(release.version, "1.1.0");
    assert!(release.published.is_some() && release.outdated);
    assert!(comparison.is_none(), "sem a lista do jogo, nada a comparar");

    // A atual é a publicada mais nova, não a salva mais nova.
    let history = pack.history(&ModList::default());
    assert_eq!(history.current.unwrap().version, "1.23.0");
    assert_eq!(history.candidates.len(), 20);
    assert_eq!(history.candidates[0].release.version, "1.24.0");

    // Com o log do jogo junto, as diferenças da pasta também saem.
    list.merge(extract(
        "[main/INFO]: Found mod file mod0-1.0.jar of type MOD with provider x\n\
         [main/INFO]: Found mod file mod1-1.0.jar of type MOD with provider x\n\
         [main/INFO]: Found mod file optifine.jar of type MOD with provider x\n",
    ));
    assert_eq!(list.origin, ListOrigin::Game);
    let Verdict::Exact {
        comparison: Some(comparison),
        ..
    } = pack.verdict(&list)
    else {
        panic!("deveria ser exata, com a comparação");
    };
    assert_eq!((comparison.matched, comparison.total), (2, 2));
    assert_eq!(comparison.extra.len(), 1);
}

/// CA-T30-03: outro Minecraft ou loader, e um log cortado antes da lista, com o diagnóstico
/// rodando do mesmo jeito.
#[test]
fn ca_t30_03_outro_contexto_e_log_cortado() {
    let text = log(FORGE_1_20);
    let pack = pack_with_five_versions(&REAL[0]);
    let verdict = pack.verdict(&extract(&log(NEOFORGE)));
    assert_eq!(
        verdict,
        Verdict::OtherContext {
            minecraft: Some("1.21.1".to_owned()),
            loader: Some(LogLoader::NeoForge),
        }
    );

    let cut = &text[..text.find("\tMod List:").unwrap()];
    let list = extract(cut);
    assert!(list.mods.is_empty());
    assert_eq!(pack.verdict(&list), Verdict::Incomplete);
    let context = AnalysisContext::default();
    let whole = analyze_text("crash.txt", &text, &context).unwrap();
    let analysis = analyze_text("crash.txt", cut, &context).unwrap();
    assert_eq!(analysis.findings.is_empty(), whole.findings.is_empty());
}

/// Uma versão com um arquivo quebrado fica de fora sem impedir as outras.
#[test]
fn versao_ilegivel_fica_de_fora() {
    let pack = Pack::new("1.20.1", LogLoader::Forge);
    let jar = Jar {
        filename: "a-1.0.jar".to_owned(),
        id: "a".to_owned(),
        version: "1.0".to_owned(),
    };
    pack.save("1.0.0", 10, std::slice::from_ref(&jar));
    fs::write(pack.root().join("mods/0.pw.toml"), "isto não é toml =").unwrap();
    pack.repo
        .save_version(&SaveVersion {
            version: "1.1.0",
            tag_message: "",
            identity: &identity(),
            when: at(20),
            mark_final: false,
        })
        .unwrap();
    let list = extract("[main/INFO]: Found mod file a-1.0.jar of type MOD with provider x\n");
    let history = pack.history(&list);
    assert_eq!(history.unreadable, ["1.1.0"]);
    let Verdict::Identified { comparison } = compare(&list, &history) else {
        panic!("deveria identificar a 1.0.0");
    };
    assert_eq!(comparison.release.version, "1.0.0");
}

/// Revisão, achado 7: o hash diz a versão, mas um arquivo dela está quebrado: não há com o que
/// comparar, e os mods do jogador não são "a mais".
#[test]
fn versao_exata_ilegivel_nao_tem_comparacao() {
    let pack = Pack::new("1.20.1", LogLoader::Forge);
    let jar = Jar {
        filename: "a-1.0.jar".to_owned(),
        id: "a".to_owned(),
        version: "1.0".to_owned(),
    };
    pack.save("1.0.0", 10, std::slice::from_ref(&jar));
    let hash = sha256_hex(&fs::read(pack.root().join("pack.toml")).unwrap());
    let mut list = extract("[main/INFO]: Found mod file a-1.0.jar of type MOD with provider x\n");
    list.pack_sha256 = Some(hash);
    let compared = |list: &ModList| match pack.verdict(list) {
        Verdict::Exact { comparison, .. } => comparison,
        other => panic!("{other:#?}"),
    };
    assert_eq!(compared(&list).unwrap().matched, 1);

    fs::write(pack.root().join("mods/0.pw.toml"), "isto não é toml =").unwrap();
    fs::write(
        pack.root().join("pack.toml"),
        fs::read_to_string(pack.root().join("pack.toml")).unwrap() + "\n# outra\n",
    )
    .unwrap();
    list.pack_sha256 = Some(sha256_hex(
        &fs::read(pack.root().join("pack.toml")).unwrap(),
    ));
    pack.repo
        .save_version(&SaveVersion {
            version: "1.1.0",
            tag_message: "",
            identity: &identity(),
            when: at(20),
            mark_final: false,
        })
        .unwrap();
    assert_eq!(compared(&list), None);
}

/// CA-T30-04: num log real, a redação do jogador não estraga a lista de mods, e o que ela
/// acrescenta à da D-02 são só os nomes.
#[test]
fn ca_t30_04_log_real_redigido_da_a_mesma_lista() {
    for path in [FORGE_1_7, NEOFORGE, PRISM, NEOFORGE_LOG] {
        let text = log(path);
        let redactor = redactor(&[&text], RedactionProfile::new()).unwrap();
        let safe = redact(&text, &redactor).unwrap();
        assert_eq!(extract(&safe).mods, extract(&text).mods, "{path}");
        assert_eq!(safe.lines().count(), text.lines().count(), "{path}");
        for name in ["JogadorX", "JogadorY", "Aternos"] {
            assert!(!safe.contains(name), "{path}: {name}");
        }
        let has_instance = path != FORGE_1_7 && text.to_lowercase().contains("instances");
        assert!(!has_instance || safe.contains("<instância>"), "{path}");
    }
}

/// O maior arquivo aceito, com poucos e com muitos jogadores.
/// `cargo test --release -p warden-diagnostics --test player_log -- --ignored --nocapture`
#[test]
#[ignore = "medição: rodar em release"]
fn tempo_do_maior_log() {
    for players in [1, 100, 500, 19_000] {
        let mut text = String::new();
        let mut number = 0;
        while text.len() < MAX_INPUT - 200 {
            let name = format!("Pessoa{:05}", number % players);
            writeln!(
                text,
                "[10:00:00] [Server thread/INFO]: {name} joined the game\n\
                 [10:00:01] [Render thread/WARN]: Missing sound for event: mod:entity.x.{number}"
            )
            .unwrap();
            number += 1;
        }
        let start = Instant::now();
        let redactor = redactor(&[&text], RedactionProfile::new()).unwrap();
        let learned = start.elapsed();
        let safe = redact(&text, &redactor).unwrap();
        let total = start.elapsed();
        eprintln!("{players} jogadores: {total:?}, {learned:?} para aprender os nomes");
        assert!(!safe.contains("Pessoa"));
        assert!(total < Duration::from_secs(120));
    }
}
