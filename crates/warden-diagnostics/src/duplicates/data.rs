//! Os dados versionados dos itens repetidos: `materials.toml` e `unifiers.toml`.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde::Deserialize;
use warden_jarmeta::materials::MaterialKind;

use crate::pretest::release_cmp;
use crate::{DiagnosticsError, Result};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Material {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Itens do Minecraft: o ID e, se não é desde sempre, a primeira versão.
    #[serde(default)]
    pub vanilla: HashMap<MaterialKind, Vec<String>>,
}

impl Material {
    /// O item do próprio Minecraft deste tipo, se já existe na versão.
    pub(super) fn vanilla_item(&self, kind: MaterialKind, minecraft: &str) -> Option<&str> {
        let entry = self.vanilla.get(&kind)?;
        let exists = entry.get(1).is_none_or(|since| {
            release_cmp(minecraft, since).is_some_and(std::cmp::Ordering::is_ge)
        });
        entry.first().filter(|_| exists).map(String::as_str)
    }
}

/// O que um unificador faz com a geração de minério numa versão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum OreSupport {
    Never,
    Config,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Build {
    pub loader: String,
    pub minecraft: Vec<String>,
    pub ore: OreSupport,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Unifier {
    pub id: String,
    pub name: String,
    pub mod_ids: Vec<String>,
    pub modrinth: String,
    pub curseforge: u32,
    pub config_dir: String,
    pub outdated_since: Option<u16>,
    pub build: Vec<Build>,
}

impl Unifier {
    /// O que este mod faz com o minério nesta versão; `None` se não tem arquivo para ela.
    pub(super) fn ore_support(&self, loader: &str, minecraft: &str) -> Option<OreSupport> {
        self.build
            .iter()
            .find(|build| build.loader == loader && build.minecraft.iter().any(|v| v == minecraft))
            .map(|build| build.ore)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Generator {
    pub name: String,
    pub mod_ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Materials {
    material: Vec<Material>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unifiers {
    unifier: Vec<Unifier>,
    generator: Vec<Generator>,
}

pub(super) struct Data {
    pub materials: Vec<Material>,
    /// De cada nome ou sinônimo para a posição em `materials`.
    names: HashMap<String, usize>,
    pub unifiers: Vec<Unifier>,
    pub generators: Vec<Generator>,
}

impl Data {
    /// A posição do material com este nome ou sinônimo.
    pub(super) fn find(&self, name: &str) -> Option<usize> {
        self.names.get(name).copied()
    }
}

static DATA: OnceLock<std::result::Result<Data, String>> = OnceLock::new();

pub(super) fn get() -> Result<&'static Data> {
    DATA.get_or_init(|| {
        load(
            include_str!("../../data/materials.toml"),
            include_str!("../../data/unifiers.toml"),
        )
    })
    .as_ref()
    .map_err(|error| DiagnosticsError::Internal(error.clone()))
}

fn load(materials: &str, unifiers: &str) -> std::result::Result<Data, String> {
    let Materials {
        material: materials,
    } = toml::from_str(materials).map_err(|e| format!("materials.toml: {e}"))?;
    let Unifiers {
        unifier: unifiers,
        generator: generators,
    } = toml::from_str(unifiers).map_err(|e| format!("unifiers.toml: {e}"))?;

    let release = |version: &str| release_cmp(version, "1.7.10").is_some();
    let mut names = HashMap::new();
    for (position, material) in materials.iter().enumerate() {
        let bad = |what: &str| Err(format!("materials.toml: {}: {what}", material.id));
        if material.name.trim().is_empty() {
            return bad("sem nome");
        }
        for name in std::iter::once(&material.id).chain(&material.aliases) {
            let plain = name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
            if name.is_empty() || !plain {
                return bad("nome de tag inválido");
            }
            if names.insert(name.clone(), position).is_some() {
                return bad("nome repetido");
            }
        }
        for entry in material.vanilla.values() {
            let (id, since) = match entry.as_slice() {
                [id] => (id, None),
                [id, since] => (id, Some(since)),
                _ => return bad("item do Minecraft fora do formato"),
            };
            if !id.starts_with("minecraft:") || since.is_some_and(|since| !release(since)) {
                return bad("item do Minecraft inválido");
            }
        }
    }
    let mut ids = HashSet::new();
    for unifier in &unifiers {
        let bad = |what: &str| Err(format!("unifiers.toml: {}: {what}", unifier.id));
        if !ids.insert(&unifier.id) {
            return bad("repetido");
        }
        if unifier.mod_ids.is_empty() || unifier.build.is_empty() || unifier.modrinth.is_empty() {
            return bad("sem ID do mod, do projeto ou versões");
        }
        for build in &unifier.build {
            let known = matches!(build.loader.as_str(), "forge" | "neoforge" | "fabric");
            if !known || build.minecraft.is_empty() || !build.minecraft.iter().all(|v| release(v)) {
                return bad("versão ou loader inválido");
            }
        }
    }
    if generators.iter().any(|g| g.mod_ids.is_empty()) {
        return Err("unifiers.toml: gerador sem ID do mod".to_owned());
    }
    Ok(Data {
        materials,
        names,
        unifiers,
        generators,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_dados_embutidos_sao_validos() {
        let data = get().expect("dados válidos");
        assert_eq!(data.find("aluminium"), data.find("aluminum"));
        assert!(data.find("redstone").is_none());
        let copper = &data.materials[data.find("copper").expect("cobre")];
        assert_eq!(copper.name, "Cobre");
        for (minecraft, expected) in [
            ("1.16.5", None),
            ("1.17", Some("minecraft:copper_ingot")),
            ("26.3", Some("minecraft:copper_ingot")),
        ] {
            let item = copper.vanilla_item(MaterialKind::Ingot, minecraft);
            assert_eq!(item, expected, "{minecraft}");
        }
    }

    #[test]
    fn dados_errados_sao_recusados() {
        let unifiers = "unifier = []\ngenerator = []";
        for (materials, expected) in [
            ("[[material]]\nid = \"tin\"\nname = \" \"", "sem nome"),
            (
                "[[material]]\nid = \"Tin\"\nname = \"a\"",
                "nome de tag inválido",
            ),
            (
                "[[material]]\nid = \"tin\"\nname = \"a\"\naliases = [\"tin\"]",
                "nome repetido",
            ),
            (
                "[[material]]\nid = \"tin\"\nname = \"a\"\nvanilla = { ore = [\"a:b\"] }",
                "item do Minecraft inválido",
            ),
            (
                "[[material]]\nid = \"tin\"\nname = \"a\"\ncor = 1",
                "unknown field",
            ),
        ] {
            let error = load(materials, unifiers).err().expect("recusado");
            assert!(error.contains(expected), "{error}");
        }
    }
}
