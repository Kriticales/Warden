//! Jars reais contra a lista: nenhum pode ter um sinal conhecido (falso positivo), e a primeira
//! leitura é medida.
//!
//! O corpus é o da P1-06 e da D-05, com o mesmo caminho: os jars de
//! `crates/warden-jarmeta/tests/` (URL e SHA-1 em `corpus/corpus.json` e `indice/extras.json`) e os
//! 100 mods mais baixados de cada loader no Modrinth. Nada é versionado: os jars ficam em
//! `target/tmp/security-corpus`, e os números, em `target/tmp/security-corpus.json`. Só se baixa:
//! nenhum arquivo nem hash sai daqui.
//!
//! Roda com `cargo xtask test-network` (sem chave: a API do Modrinth é aberta).

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use warden_core::CancellationToken;
use warden_jarmeta::index::{JarIndexCache, PackJar};
use warden_security::cache::SecurityCache;
use warden_security::pack::{Caches, PackOptions, scan_pack};
use warden_security::{Level, ScanLimits, SignatureList};

const PER_LOADER: usize = 100;
/// O critério da W-01.
const MIN_JARS: usize = 300;
/// Pedidos ao mesmo tempo.
const WORKERS: usize = 6;

#[derive(Debug, Clone)]
struct Remote {
    name: String,
    url: String,
    sha1: String,
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let mut response = ureq::get(url)
        .header("User-Agent", "modpack-tests/1.0")
        .call()
        .map_err(|e| e.to_string())?;
    response
        .body_mut()
        .with_config()
        .limit(512 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

/// GET com novas tentativas; no limite de requisições (429), espera mais.
fn fetch_retrying(url: &str) -> Vec<u8> {
    let mut last = String::new();
    for attempt in 1..=6u64 {
        match fetch(url) {
            Ok(bytes) => return bytes,
            Err(error) => {
                let wait = if error.contains("429") { 10 } else { 1 };
                std::thread::sleep(Duration::from_secs(wait * attempt));
                last = error;
            }
        }
    }
    panic!("{url}: {last}")
}

fn api(path: &str) -> Value {
    let bytes = fetch_retrying(&format!("https://api.modrinth.com/v2/{path}"));
    serde_json::from_slice(&bytes).expect("JSON do Modrinth")
}

fn encode(text: &str) -> String {
    text.bytes().fold(String::new(), |out, b| {
        if b.is_ascii_alphanumeric() {
            out + &char::from(b).to_string()
        } else {
            format!("{out}%{b:02X}")
        }
    })
}

fn top_projects(loader: &str) -> Vec<(String, String)> {
    let facets = encode(&format!(
        r#"[["project_type:mod"],["categories:{loader}"]]"#
    ));
    let query = format!("search?index=downloads&limit={PER_LOADER}&facets={facets}");
    let hits = api(&query)["hits"].take();
    let ids = hits.as_array().expect("hits").iter();
    ids.filter_map(|hit| Some((loader.to_owned(), hit["project_id"].as_str()?.to_owned())))
        .collect()
}

/// O jar principal da versão mais nova do projeto para o loader.
fn latest(loader: &str, project: &str) -> Option<Remote> {
    let loaders = encode(&format!(r#"["{loader}"]"#));
    let versions = api(&format!("project/{project}/version?loaders={loaders}"));
    let files = versions.as_array()?.first()?["files"].as_array()?;
    let primary = files.iter().find(|f| f["primary"].as_bool() == Some(true));
    let file = primary.or_else(|| files.first())?;
    let name = file["filename"].as_str()?.to_owned();
    let is_jar = Path::new(&name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("jar"));
    is_jar.then_some(())?;
    Some(Remote {
        name,
        url: file["url"].as_str()?.to_owned(),
        sha1: file["hashes"]["sha1"].as_str()?.to_owned(),
    })
}

/// Os jars fixos da P1-06 e da D-05.
fn fixed_corpus() -> Vec<Remote> {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../warden-jarmeta/tests");
    let mut out = Vec::new();
    for file in ["corpus/corpus.json", "indice/extras.json"] {
        let bytes = std::fs::read(tests.join(file)).expect("lista do corpus");
        let entries: Vec<Value> = serde_json::from_slice(&bytes).expect("JSON");
        out.extend(entries.iter().map(|entry| {
            let field = |name: &str| entry[name].as_str().expect("campo").to_owned();
            Remote {
                name: field("arquivo"),
                url: field("url"),
                sha1: field("sha1"),
            }
        }));
    }
    out
}

/// Faz `work` com cada item, `WORKERS` de cada vez.
fn parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let out = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = work(item);
                    out.lock().expect("trava").push(result);
                }
            });
        }
    });
    out.into_inner().expect("trava")
}

fn sha1_hex(bytes: &[u8]) -> String {
    let digest = Sha1::digest(bytes);
    digest
        .iter()
        .fold(String::new(), |out, b| format!("{out}{b:02x}"))
}

/// Baixa para o cache, conferindo o SHA-1.
fn download(remote: &Remote, dir: &Path) -> PathBuf {
    let path = dir.join(format!("{}.jar", remote.sha1));
    if std::fs::read(&path).is_ok_and(|bytes| sha1_hex(&bytes) == remote.sha1) {
        return path;
    }
    let bytes = fetch_retrying(&remote.url);
    assert_eq!(sha1_hex(&bytes), remote.sha1, "{}", remote.url);
    std::fs::write(&path, bytes).expect("gravar o jar");
    path
}

#[test]
#[ignore = "rede"]
fn rede_corpus_sem_sinal_conhecido() {
    let projects: Vec<_> = ["fabric", "forge", "neoforge", "quilt"]
        .into_iter()
        .flat_map(top_projects)
        .collect();
    let mut remotes = fixed_corpus();
    let found = parallel(&projects, |(loader, project)| latest(loader, project));
    remotes.extend(found.into_iter().flatten());
    remotes.sort_by(|a, b| a.sha1.cmp(&b.sha1));
    remotes.dedup_by(|a, b| a.sha1 == b.sha1);

    let target = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let dir = target.join("security-corpus");
    std::fs::create_dir_all(&dir).expect("pasta");
    let jars = parallel(&remotes, |remote| {
        PackJar::new(remote.name.clone(), download(remote, &dir))
    });
    let bytes: u64 = jars
        .iter()
        .map(|jar| std::fs::metadata(&jar.path).expect("jar").len())
        .sum();

    let cache = tempfile::tempdir().expect("cache");
    let reports = SecurityCache::in_cache_dir(cache.path());
    let files = JarIndexCache::in_cache_dir(cache.path());
    let options = PackOptions {
        caches: Some(Caches {
            reports: &reports,
            files: &files,
        }),
        limits: ScanLimits::default(),
        cancel: &CancellationToken::new(),
        on_progress: &|_| {},
    };
    let list = SignatureList::builtin().expect("lista");
    let start = Instant::now();
    let first = scan_pack(&jars, list, &options);
    let first_time = start.elapsed();
    let start = Instant::now();
    let second = scan_pack(&jars, list, &options);
    let second_time = start.elapsed();

    let mut signals = Vec::new();
    let mut attention: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut issues = Vec::new();
    for jar in &first.jars {
        let report = match &jar.result {
            Ok(report) => report,
            Err(error) => {
                issues.push(format!("{}: {error}", jar.item));
                continue;
            }
        };
        for finding in report.all_findings() {
            let line = format!(
                "{}!/{} {}.{} [{}]: {}",
                jar.item,
                finding.nested_jar.as_deref().unwrap_or(""),
                finding.class.as_deref().unwrap_or(""),
                finding.method.as_deref().unwrap_or("?"),
                finding.rule,
                finding.excerpt
            );
            if finding.level == Level::KnownSignal {
                signals.push(line);
            } else {
                attention.entry(&finding.rule).or_default().push(line);
            }
        }
        let of_jar = report.reading.issues().iter();
        issues.extend(of_jar.map(|issue| format!("{}: {issue:?}", jar.item)));
    }
    let summary = json!({
        "perfil": if cfg!(debug_assertions) { "debug" } else { "release" },
        "jars": jars.len(),
        "megabytes": bytes / 1024 / 1024,
        "primeiraLeituraMs": first_time.as_millis(),
        "segundaLeituraMs": second_time.as_millis(),
        "sinais": signals,
        "atencaoPorRegra": attention.iter().map(|(rule, l)| (*rule, l.len())).collect::<BTreeMap<_, _>>(),
        "atencao": attention,
        "problemas": issues,
    });
    let path = target.join("security-corpus.json");
    let text = serde_json::to_vec_pretty(&summary).expect("JSON");
    std::fs::write(&path, text).expect("relatório");

    assert_eq!(signals, Vec::<String>::new(), "falso positivo de sinal");
    assert!(jars.len() >= MIN_JARS, "só {} jars", jars.len());
    assert!(
        second
            .jars
            .iter()
            .all(|jar| jar.from_cache || jar.result.is_err())
    );
}
