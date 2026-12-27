//! A configuração do unificador que está no pack: o que ele junta e se mexe no minério.
//!
//! O `AlmostUnified` (<https://github.com/AlmostReliable/almostunified>) tem dois formatos:
//!
//! - até a 1.20.1, `unify.json`: `tags` (`forge:ingots/{material}`), `materials`, `ignoredTags`;
//! - na 1.21.1, `placeholders.json` (`{"material": [...]}`), `unification/*.json` (`tags`,
//!   `ignored_tags`) e `startup.json` (`world_gen_unification`, só no NeoForge).
//!
//! O próprio mod recria um arquivo inválido com os valores de fábrica, então um arquivo ausente
//! ou ilegível conta como o de fábrica: junta tudo e não mexe no minério.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Maior arquivo de configuração lido. Os de fábrica têm menos de 10 KB.
const MAX_BYTES: u64 = 1024 * 1024;
/// Arquivos lidos da pasta `unification`.
const MAX_FILES: usize = 64;

/// O que a configuração do unificador diz.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct UnifierConfig {
    /// O arquivo principal, relativo à raiz lida, com barras normais.
    pub file: Option<String>,
    /// `world_gen_unification` ligado.
    pub ores: bool,
    rules: Vec<Rules>,
}

/// As tags de um arquivo de unificação.
#[derive(Debug, Default, PartialEq, Eq)]
struct Rules {
    tags: Vec<String>,
    ignored: HashSet<String>,
    values: HashMap<String, Vec<String>>,
}

impl UnifierConfig {
    /// Lê a configuração do `AlmostUnified` da primeira das `roots` que a tiver (`dir` é a pasta
    /// dela, relativa a cada raiz).
    #[must_use]
    pub fn read(roots: &[PathBuf], dir: &str) -> Self {
        roots
            .iter()
            .map(|root| read_dir(&root.join(dir), dir))
            .find(|config| config.file.is_some())
            .unwrap_or_default()
    }

    /// A tag está entre as que o unificador junta?
    #[must_use]
    pub fn covers(&self, tag: &str) -> bool {
        self.rules.is_empty() || self.rules.iter().any(|rules| rules.covers(tag))
    }
}

impl Rules {
    fn covers(&self, tag: &str) -> bool {
        !self.ignored.contains(tag) && self.tags.iter().any(|p| matches(p, tag, &self.values))
    }
}

/// `forge:ingots/{material}` contra uma tag, com os valores de cada marcador.
fn matches(pattern: &str, tag: &str, values: &HashMap<String, Vec<String>>) -> bool {
    let Some((before, rest)) = pattern.split_once('{') else {
        return pattern == tag;
    };
    let Some((name, after)) = rest.split_once('}') else {
        return false;
    };
    let Some(tag) = tag.strip_prefix(before) else {
        return false;
    };
    values
        .get(name)
        .into_iter()
        .flatten()
        .filter_map(|value| tag.strip_prefix(value.as_str()))
        .any(|tag| matches(after, tag, values))
}

fn read_dir(dir: &Path, relative: &str) -> UnifierConfig {
    let mut config = UnifierConfig::default();
    let mut found = |name: &str| {
        if config.file.is_none() {
            config.file = Some(format!("{relative}/{name}"));
        }
    };
    // A 1.21.1 primeiro: uma pasta com os dois formatos veio de um pack atualizado.
    let placeholders = json(&dir.join("placeholders.json"));
    let values = placeholders.as_ref().map(lists).unwrap_or_default();
    let mut rules = Vec::new();
    for name in json_files(&dir.join("unification")) {
        let path = format!("unification/{name}");
        found(&path);
        if let Some(value) = json(&dir.join(&path)) {
            rules.push(Rules {
                tags: list(&value, "tags"),
                ignored: list(&value, "ignored_tags").into_iter().collect(),
                values: values.clone(),
            });
        }
    }
    if rules.is_empty() && dir.join("unify.json").is_file() {
        found("unify.json");
        if let Some(value) = json(&dir.join("unify.json")) {
            rules.push(Rules {
                tags: list(&value, "tags"),
                ignored: list(&value, "ignoredTags").into_iter().collect(),
                values: HashMap::from([("material".to_owned(), list(&value, "materials"))]),
            });
        }
    }
    if dir.join("startup.json").is_file() {
        found("startup.json");
    }
    // Um arquivo sem nenhuma tag não diz o que o mod junta: vale o de fábrica.
    rules.retain(|rules| !rules.tags.is_empty());
    config.rules = rules;
    config.ores = json(&dir.join("startup.json"))
        .and_then(|value| value.get("world_gen_unification")?.as_bool())
        .unwrap_or(false);
    config
}

/// Os `.json` da pasta, em ordem.
fn json_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            let extension = Path::new(name).extension();
            extension.is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
        })
        .collect();
    names.sort();
    names.truncate(MAX_FILES);
    names
}

fn json(path: &Path) -> Option<Value> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_BYTES {
        return None;
    }
    warden_jarmeta::parse_lenient_json(&bytes)
}

fn list(value: &Value, key: &str) -> Vec<String> {
    texts(value.get(key))
}

fn texts(value: Option<&Value>) -> Vec<String> {
    let values = value.and_then(Value::as_array).into_iter().flatten();
    values
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// `{"material": ["tin", ...], ...}`.
fn lists(value: &Value) -> HashMap<String, Vec<String>> {
    let entries = value.as_object().into_iter().flatten();
    entries
        .map(|(name, values)| (name.clone(), texts(Some(values))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = "config/almostunified";

    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("pasta");
        for (name, text) in files {
            let path = root.path().join(DIR).join(name);
            std::fs::create_dir_all(path.parent().expect("pai")).expect("pasta");
            std::fs::write(path, text).expect("arquivo");
        }
        root
    }

    fn read(root: &tempfile::TempDir) -> UnifierConfig {
        UnifierConfig::read(&[root.path().to_owned()], DIR)
    }

    #[test]
    fn formato_ate_a_1_20_1() {
        let root = folder(&[(
            "unify.json",
            r#"{"tags": ["forge:ingots/{material}", "forge:silicon"],
                "materials": ["tin", "lead"], "ignoredTags": ["forge:ingots/lead"]}"#,
        )]);
        let config = read(&root);
        assert_eq!(
            config.file.as_deref(),
            Some("config/almostunified/unify.json")
        );
        assert!(config.covers("forge:ingots/tin"));
        assert!(config.covers("forge:silicon"));
        assert!(!config.covers("forge:ingots/lead"));
        assert!(!config.covers("forge:ingots/zinc"));
        assert!(!config.covers("forge:dusts/tin"));
        assert!(!config.ores);
    }

    #[test]
    fn formato_da_1_21_1_com_a_unificacao_de_minerio() {
        let root = folder(&[
            (
                "startup.json",
                r#"{"server_only": false, "world_gen_unification": true}"#,
            ),
            (
                "placeholders.json",
                r#"{"material": ["tin"], "kind": ["ingots", "ores"]}"#,
            ),
            (
                "unification/materials.json",
                r#"{"tags": ["c:{kind}/{material}"]}"#,
            ),
            ("unification/zinc.json", r#"{"tags": ["c:ingots/zinc"]}"#),
        ]);
        let config = read(&root);
        assert!(config.ores);
        for tag in ["c:ingots/tin", "c:ores/tin", "c:ingots/zinc"] {
            assert!(config.covers(tag), "{tag}");
        }
        assert!(!config.covers("c:ores/zinc"));
    }

    #[test]
    fn arquivo_ausente_ou_ilegivel_vale_o_de_fabrica() {
        let empty = tempfile::tempdir().expect("pasta");
        let config = read(&empty);
        assert_eq!(config, UnifierConfig::default());
        assert!(config.covers("forge:ingots/tin"));

        let broken = folder(&[("unify.json", "{ nada"), ("startup.json", "[]")]);
        let config = read(&broken);
        assert!(config.covers("forge:ingots/tin"));
        assert!(!config.ores);
        assert!(config.file.is_some());
    }

    #[test]
    fn a_configuracao_do_pack_vem_antes_da_da_instancia() {
        let pack = folder(&[("startup.json", r#"{"world_gen_unification": true}"#)]);
        let instance = folder(&[("startup.json", r#"{"world_gen_unification": false}"#)]);
        let roots = [pack.path().to_owned(), instance.path().to_owned()];
        assert!(UnifierConfig::read(&roots, DIR).ores);
        let missing = [pack.path().join("nada"), instance.path().to_owned()];
        let config = UnifierConfig::read(&missing, DIR);
        assert!(!config.ores && config.file.is_some());
    }
}
