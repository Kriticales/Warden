//! Minério gerado no mundo: `worldgen/configured_feature` com a ligação ao bioma, e o JSON de
//! geração da `CoFH`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

use serde_json::Value;

use super::read::{JarFiles, resource_id, tag_values};
use super::{OreFeature, OreSource};

/// As gerações de minério de um jar.
pub(super) fn read<R: Read + Seek>(jar: &mut JarFiles<'_, R>, prefix: &str) -> Vec<OreFeature> {
    let mut out = configured(jar, prefix);
    out.extend(cofh(jar, prefix));
    out
}

/// `configured_feature` que troca blocos por outros (`config.targets[].state`, a forma do
/// `minecraft:ore` e das variantes dos mods), com os `biome_modifier` que a ligam a biomas.
fn configured<R: Read + Seek>(jar: &mut JarFiles<'_, R>, prefix: &str) -> Vec<OreFeature> {
    let mut features: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for (id, file) in jar.data("worldgen/configured_feature") {
        let blocks = jar.json(&file).map(|json| jar.keep(target_blocks(&json)));
        if let Some(blocks) = blocks.filter(|blocks| !blocks.is_empty())
            && jar.take(prefix.len() + file.len())
        {
            features.insert(id, (file, blocks));
        }
    }
    // Um `placed_feature` pode trazer a geração dentro dele; ela vale como uma com o ID dele.
    let mut placed: BTreeMap<String, String> = BTreeMap::new();
    for (id, file) in jar.data("worldgen/placed_feature") {
        let Some(json) = jar.json(&file) else {
            continue;
        };
        match json.get("feature") {
            Some(Value::String(feature)) => {
                if let Some(feature) = resource_id(feature).filter(|f| features.contains_key(f)) {
                    placed.insert(id, feature);
                }
            }
            Some(inline @ Value::Object(_)) => {
                let blocks = jar.keep(target_blocks(inline));
                if !blocks.is_empty() && jar.take(prefix.len() + file.len()) {
                    features.entry(id.clone()).or_insert((file, blocks));
                    placed.insert(id.clone(), id);
                }
            }
            _ => {}
        }
    }
    let mut linked: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    if !placed.is_empty() {
        let placed_tags: BTreeMap<String, String> = jar
            .data("tags/worldgen/placed_feature")
            .into_iter()
            .collect();
        for folder in ["forge/biome_modifier", "neoforge/biome_modifier"] {
            for (_, file) in jar.data(folder) {
                let Some(json) = jar.json(&file).filter(adds_features) else {
                    continue;
                };
                let ids = placed_ids(jar, json.get("features"), &placed_tags);
                for id in jar.keep(ids) {
                    if let Some(feature) = placed.get(&id) {
                        linked
                            .entry(feature.clone())
                            .or_default()
                            .insert(format!("{prefix}{file}"));
                    }
                }
            }
        }
    }
    features
        .into_iter()
        .map(|(id, (file, blocks))| OreFeature {
            namespace: namespace_of(&id),
            source: OreSource::ConfiguredFeature,
            file: format!("{prefix}{file}"),
            blocks,
            biome_modifiers: linked
                .remove(&id)
                .map(|files| files.into_iter().collect())
                .unwrap_or_default(),
            id,
        })
        .collect()
}

fn namespace_of(id: &str) -> String {
    id.split_once(':').map_or(id, |(ns, _)| ns).to_owned()
}

/// Um modificador que acrescenta gerações. `forge:remove_features` tem o mesmo campo.
fn adds_features(json: &Value) -> bool {
    json.get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| !kind.contains("remove"))
}

/// Os `placed_feature` citados: um ID, uma lista ou uma tag do próprio jar.
fn placed_ids<R: Read + Seek>(
    jar: &mut JarFiles<'_, R>,
    value: Option<&Value>,
    tags: &BTreeMap<String, String>,
) -> Vec<String> {
    let texts: Vec<&str> = match value {
        Some(Value::String(text)) => vec![text],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for text in texts {
        match text.strip_prefix('#') {
            Some(tag) => {
                if let Some(file) = resource_id(tag).and_then(|id| tags.get(&id)) {
                    out.extend(tag_values(jar, file));
                }
            }
            None => out.extend(resource_id(text)),
        }
    }
    out
}

/// Os blocos de `config.targets[].state.Name`, sem repetição.
fn target_blocks(json: &Value) -> Vec<String> {
    let blocks: BTreeSet<String> = json
        .get("config")
        .and_then(|config| config.get("targets"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|target| resource_id(target.get("state")?.get("Name")?.as_str()?))
        .collect();
    blocks.into_iter().collect()
}

/// `assets/<mod>/world/*.json` da `CoFH`: uma entrada por geração, em `populate` (1.12.2) ou no
/// topo do arquivo (1.7.10). As desligadas por padrão (`"enabled": "false"`) não contam.
fn cofh<R: Read + Seek>(jar: &mut JarFiles<'_, R>, prefix: &str) -> Vec<OreFeature> {
    let files: Vec<(String, String)> = jar
        .names
        .iter()
        .filter_map(|name| {
            let (namespace, rest) = name.strip_prefix("assets/")?.split_once('/')?;
            let file = rest.strip_prefix("world/")?;
            let plain = !file.strip_suffix(".json")?.contains('/');
            plain.then(|| (namespace.to_ascii_lowercase(), name.clone()))
        })
        .collect();
    let mut out = Vec::new();
    for (namespace, file) in files {
        let Some(json) = jar.json(&file) else {
            continue;
        };
        let entries = json.get("populate").unwrap_or(&json);
        for (name, entry) in entries.as_object().into_iter().flatten() {
            let off = match entry.get("enabled") {
                Some(Value::Bool(on)) => !on,
                Some(Value::String(on)) => on.eq_ignore_ascii_case("false"),
                _ => false,
            };
            let generator = entry.get("generator").unwrap_or(entry);
            let blocks = jar.keep(cofh_blocks(generator.get("block")));
            if off || blocks.is_empty() || resource_id(name).is_none() {
                continue;
            }
            if !jar.take(prefix.len() + file.len()) {
                break;
            }
            out.push(OreFeature {
                id: name.to_ascii_lowercase(),
                namespace: namespace.clone(),
                source: OreSource::Cofh,
                file: format!("{prefix}{file}"),
                blocks,
                biome_modifiers: Vec::new(),
            });
        }
    }
    out
}

/// O bloco (ou a lista com pesos): o nome e, quando há, o tipo dele depois de uma barra.
fn cofh_blocks(value: Option<&Value>) -> Vec<String> {
    let list = match value {
        Some(Value::Array(list)) => list.iter().collect(),
        Some(one) => vec![one],
        None => Vec::new(),
    };
    let blocks: BTreeSet<String> = list
        .into_iter()
        .filter_map(|block| {
            let name = block.as_str().or_else(|| block.get("name")?.as_str())?;
            let kind = block
                .get("properties")
                .and_then(|properties| properties.get("type")?.as_str());
            resource_id(&match kind {
                Some(kind) => format!("{name}/{kind}"),
                None => name.to_owned(),
            })
        })
        .collect();
    blocks.into_iter().collect()
}
