//! W-09: a leitura dos materiais de jars reais (CA-T32-01 e CA-T32-02).
//!
//! Os jars de terceiros não ficam no repositório. Em `tests/corpus-materials/` ficam:
//!
//! - `corpus.json`: cada jar com projeto, versão, URL, sha1, licença e página;
//! - `leituras/<nome>.json`: o que o leitor tira do jar real (IDs de itens e blocos e caminhos de
//!   arquivos). A `warden-diagnostics` usa estas leituras nos testes da análise;
//! - `jars/<nome>/`: os arquivos do estanho de cada mod de licença MIT, sem alteração.
//!
//! `corpus_do_estanho` remonta esses jars e confere a leitura. `rede_materiais_jars_reais` baixa
//! os jars (sha1 conferido) e confere tudo o que está versionado. Para refazer depois de mudar o
//! `corpus.json` ou o leitor: `WARDEN_JARMETA_ATUALIZAR_CORPUS=1` no teste de rede.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use common::JarBuilder;
use serde::Deserialize;
use warden_jarmeta::Limits;
use warden_jarmeta::index::sha256_hex;
use warden_jarmeta::materials::{JarMaterials, read_materials};

#[derive(Debug, Deserialize)]
struct Entry {
    nome: String,
    url: String,
    sha1: String,
    licenca: String,
}

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("corpus-materials")
}

fn corpus() -> Vec<Entry> {
    let text = fs::read_to_string(dir().join("corpus.json")).expect("corpus.json");
    serde_json::from_str(&text).expect("corpus.json válido")
}

fn reading_path(entry: &Entry) -> PathBuf {
    dir().join("leituras").join(format!("{}.json", entry.nome))
}

fn reading(entry: &Entry) -> JarMaterials {
    let text = fs::read_to_string(reading_path(entry))
        .unwrap_or_else(|e| panic!("{}: {e}; rode o teste de rede", entry.nome));
    serde_json::from_str(&text).expect("leitura válida")
}

fn read(bytes: &[u8]) -> JarMaterials {
    read_materials(bytes, sha256_hex(bytes), &Limits::default()).expect("jar legível")
}

fn tin(text: &str) -> bool {
    text.split(['/', '_', ':', '.']).any(|word| word == "tin")
}

/// Só o que fala de estanho.
fn tin_only(mut all: JarMaterials) -> JarMaterials {
    all.tags.retain(|tag| tin(&tag.id));
    all.names
        .retain(|name| tin(&name.text) && !name.file.contains("/lang/"));
    all.ores.retain(|ore| tin(&ore.id));
    all.mods.clear();
    all.only_assets = None;
    all.sha256.clear();
    all
}

/// Arquivos do jar de onde a leitura do estanho saiu, com os que ligam a geração ao bioma.
fn tin_files(all: &JarMaterials, zip_names: &BTreeSet<String>) -> BTreeSet<String> {
    let found = tin_only(all.clone());
    // Até a 1.12.2 não há tags: do jar, só a leitura fica versionada.
    if found.tags.is_empty() {
        return BTreeSet::new();
    }
    let mut files: BTreeSet<String> = found.tags.iter().map(|tag| tag.file.clone()).collect();
    files.extend(found.names.iter().map(|name| name.file.clone()));
    for ore in &found.ores {
        files.insert(ore.file.clone());
        files.extend(ore.biome_modifiers.iter().cloned());
        files.insert(ore.file.replace("/configured_feature/", "/placed_feature/"));
    }
    // As tags próprias do mod, que as de material citam (`#mythicmetals:tin_ingots`).
    let is_tag = |name: &str| name.contains("/tags/items/") || name.contains("/tags/item/");
    let own = zip_names.iter().filter(|name| is_tag(name) && tin(name));
    files.extend(own.cloned());
    files.retain(|file| zip_names.contains(file));
    files
}

fn tree(base: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut pending = vec![base.to_owned()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten() {
            let path = entry.expect("entrada").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(base).expect("prefixo");
                let name: Vec<&str> = relative.iter().filter_map(|part| part.to_str()).collect();
                out.push((name.join("/"), fs::read(&path).expect("arquivo")));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn ca_t32_01_corpus_do_estanho() {
    let mut seen = 0;
    for entry in corpus().iter().filter(|entry| entry.licenca == "MIT") {
        let files = tree(&dir().join("jars").join(&entry.nome));
        if files.is_empty() {
            continue;
        }
        seen += 1;
        let jar = files
            .into_iter()
            .fold(JarBuilder::new(), |jar, (name, content)| {
                jar.file(&name, content)
            });
        let found = tin_only(read(&jar.build()));
        assert!(!found.tags.is_empty(), "{}: sem tags", entry.nome);
        assert!(!found.ores.is_empty(), "{}: sem minério", entry.nome);
        assert_eq!(found, tin_only(reading(entry)), "{}", entry.nome);
    }
    assert!(seen >= 3, "poucos jars remontados: {seen}");
}

#[test]
#[ignore = "rede"]
fn rede_materiais_jars_reais() {
    let update = std::env::var("WARDEN_JARMETA_ATUALIZAR_CORPUS").is_ok_and(|v| v == "1");
    let cache = common::cache_dir("jarmeta-corpus");
    let mut problems = Vec::new();
    for entry in corpus() {
        let bytes = common::download_cached(&entry.url, &entry.sha1, &cache)
            .unwrap_or_else(|e| panic!("{}: {e}", entry.nome));
        let found = read(&bytes);
        let extracted = dir().join("jars").join(&entry.nome);
        let mut expected = Vec::new();
        if entry.licenca == "MIT" {
            let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).expect("zip");
            let names = zip
                .file_names()
                .flatten()
                .map(|name| name.to_string())
                .collect();
            for file in tin_files(&found, &names) {
                let mut content = Vec::new();
                zip.by_name(&file)
                    .expect("arquivo")
                    .read_to_end(&mut content)
                    .expect("arquivo");
                expected.push((file, content));
            }
        }
        if update {
            let mut json = serde_json::to_string_pretty(&found).expect("json");
            json.push('\n');
            fs::create_dir_all(dir().join("leituras")).expect("pasta");
            fs::write(reading_path(&entry), json).expect("grava");
            if extracted.exists() {
                fs::remove_dir_all(&extracted).expect("limpa");
            }
            for (file, content) in &expected {
                let target = extracted.join(file);
                fs::create_dir_all(target.parent().expect("pai")).expect("pasta");
                fs::write(target, content).expect("grava");
            }
        }
        if reading(&entry) != found {
            problems.push(format!("{}: a leitura versionada difere", entry.nome));
        }
        if tree(&extracted) != expected {
            problems.push(format!("{}: a extração versionada difere", entry.nome));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
