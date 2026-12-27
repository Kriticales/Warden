//! As convenções de nome dos materiais: de uma tag ou de um nome de item, o tipo e o material.
//!
//! O material sai como está escrito (`tin`, `aluminium`); sinônimos e o nome em português são de
//! quem usa. Um nome que cabe na forma mas não é de um material (`copper_wire_block`) também
//! sai: quem usa confere na lista dele.

use serde::{Deserialize, Serialize};

/// Tipo de item de um material, do mais ao menos lembrado por quem joga: é a ordem em que o
/// Warden escolhe o que dizer ("3 mods têm o próprio lingote").
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub enum MaterialKind {
    /// Lingote.
    Ingot,
    /// Minério (o bloco).
    Ore,
    /// Minério bruto.
    Raw,
    /// Pó.
    Dust,
    /// Placa.
    Plate,
    /// Pepita.
    Nugget,
    /// Bloco do material.
    Block,
}

impl MaterialKind {
    /// Todos, na ordem de prioridade.
    pub const ALL: [Self; 7] = [
        Self::Ingot,
        Self::Ore,
        Self::Raw,
        Self::Dust,
        Self::Plate,
        Self::Nugget,
        Self::Block,
    ];

    /// A pasta da tag (`forge:<pasta>/<material>`).
    #[must_use]
    pub fn tag_folder(self) -> &'static str {
        match self {
            Self::Ingot => "ingots",
            Self::Ore => "ores",
            Self::Raw => "raw_materials",
            Self::Dust => "dusts",
            Self::Plate => "plates",
            Self::Nugget => "nuggets",
            Self::Block => "storage_blocks",
        }
    }
}

/// Um tipo e o material como está escrito.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Named {
    /// O tipo.
    pub kind: MaterialKind,
    /// O material (`tin`), em minúsculas.
    pub material: String,
}

fn named(kind: MaterialKind, material: &str) -> Option<Named> {
    (!material.is_empty() && !material.contains('/')).then(|| Named {
        kind,
        material: material.to_owned(),
    })
}

/// O tipo e o material de uma tag nas três convenções: `forge:ingots/tin`, `c:ingots/tin` e
/// `c:tin_ingots`. `None` para o resto, inclusive o bloco de minério bruto
/// (`c:storage_blocks/raw_tin`, `c:raw_tin_blocks`), que não é um dos tipos.
#[must_use]
pub fn of_tag(id: &str) -> Option<Named> {
    let (namespace, path) = id.split_once(':')?;
    if !matches!(namespace, "forge" | "c") {
        return None;
    }
    if let Some((folder, material)) = path.split_once('/') {
        let kind = MaterialKind::ALL
            .into_iter()
            .find(|kind| kind.tag_folder() == folder)?;
        if kind == MaterialKind::Block && material.starts_with("raw_") {
            return None;
        }
        return named(kind, material);
    }
    if namespace != "c" {
        return None;
    }
    let raw = path.strip_prefix("raw_");
    if let Some(material) = raw.and_then(|rest| rest.strip_suffix("_ores")) {
        return named(MaterialKind::Raw, material);
    }
    let flat = [
        ("_raw_materials", MaterialKind::Raw),
        ("_storage_blocks", MaterialKind::Block),
        ("_ingots", MaterialKind::Ingot),
        ("_ores", MaterialKind::Ore),
        ("_dusts", MaterialKind::Dust),
        ("_plates", MaterialKind::Plate),
        ("_nuggets", MaterialKind::Nugget),
        ("_blocks", MaterialKind::Block),
    ];
    let (kind, material) = flat
        .into_iter()
        .find_map(|(suffix, kind)| Some((kind, path.strip_suffix(suffix)?)))?;
    if raw.is_some() && kind == MaterialKind::Block {
        return None;
    }
    named(kind, material)
}

/// Pedras em que um mesmo minério aparece (`deepslate_tin_ore`, `deepslate_ore_nickel`).
const STONES: [&str; 5] = ["deepslate_", "nether_", "end_", "stone_", "netherrack_"];

/// O tipo e o material do nome de um item ou bloco: `ingot_tin`, `tin_ingot`, `raw_tin`,
/// `deepslate_tin_ore`, `block_tin`. Aceita também a escrita do dicionário de minérios
/// (`ingotTin`) e a invertida (`tinIngot`).
#[must_use]
pub fn of_item(name: &str) -> Option<Named> {
    let name = snake_case(name.rsplit('/').next().unwrap_or(name));
    let words = [
        ("storage_block", MaterialKind::Block),
        ("ingot", MaterialKind::Ingot),
        ("ore", MaterialKind::Ore),
        ("dust", MaterialKind::Dust),
        ("plate", MaterialKind::Plate),
        ("nugget", MaterialKind::Nugget),
        ("block", MaterialKind::Block),
    ];
    let plain = STONES
        .iter()
        .find_map(|stone| name.strip_prefix(stone))
        .filter(|rest| rest.starts_with("ore_") || rest.ends_with("_ore"))
        .unwrap_or(&name);
    for (word, kind) in words {
        let material = plain
            .strip_prefix(word)
            .and_then(|rest| rest.strip_prefix('_'))
            .or_else(|| {
                plain
                    .strip_suffix(word)
                    .and_then(|rest| rest.strip_suffix('_'))
            });
        if let Some(material) = material {
            return named(kind, material);
        }
    }
    named(MaterialKind::Raw, name.strip_prefix("raw_")?)
}

/// O tipo e o material de uma chave de um `.lang` antigo: o primeiro trecho entre pontos que tem
/// a forma de um nome de material (`item.thermalfoundation.material.ingotTin`).
#[must_use]
pub fn of_legacy_key(key: &str) -> Option<(&str, Named)> {
    key.split('.')
        .skip(1)
        .find_map(|part| Some((part, of_item(part)?)))
}

/// `ingotTin` → `ingot_tin`; nomes já em minúsculas ficam como estão.
fn snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            if previous_lower {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
        previous_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(found: Option<Named>) -> Option<String> {
        found.map(|n| format!("{:?} {}", n.kind, n.material))
    }

    #[test]
    fn ca_t32_02_as_tres_convencoes_dao_o_mesmo_material() {
        for tag in ["forge:ingots/tin", "c:tin_ingots", "c:ingots/tin"] {
            assert_eq!(text(of_tag(tag)).as_deref(), Some("Ingot tin"), "{tag}");
        }
    }

    #[test]
    fn tags_de_cada_tipo() {
        let cases = [
            ("forge:raw_materials/tin", Some("Raw tin")),
            ("c:raw_tin_ores", Some("Raw tin")),
            ("c:tin_raw_materials", Some("Raw tin")),
            ("c:tin_ores", Some("Ore tin")),
            ("c:tin_blocks", Some("Block tin")),
            ("c:tin_storage_blocks", Some("Block tin")),
            ("forge:storage_blocks/tin", Some("Block tin")),
            ("forge:storage_blocks/raw_tin", None),
            ("c:raw_tin_blocks", None),
            ("c:raw_tin_storage_blocks", None),
            // Vira o material "tin_small", que nenhuma lista tem.
            ("c:tin_small_dusts", Some("Dust tin_small")),
            ("forge:ingots", None),
            ("forge:tin_ingots", None),
            ("forge:ores/tin/deep", None),
            ("mekanism:ingots/tin", None),
            ("c:_ingots", None),
            ("ingots/tin", None),
        ];
        for (tag, expected) in cases {
            assert_eq!(text(of_tag(tag)).as_deref(), expected, "{tag}");
        }
    }

    #[test]
    fn nomes_de_itens() {
        let cases = [
            ("ingot_copper", Some("Ingot copper")),
            ("copper_ingot", Some("Ingot copper")),
            ("ingotCopper", Some("Ingot copper")),
            ("copperIngot", Some("Ingot copper")),
            ("TinOre", Some("Ore tin")),
            ("raw_tin", Some("Raw tin")),
            ("deepslate_tin_ore", Some("Ore tin")),
            ("deepslate_ore_nickel", Some("Ore nickel")),
            ("block_tin", Some("Block tin")),
            ("tin_storage_block", Some("Block tin")),
            ("materials/tin_dust", Some("Dust tin")),
            ("dirtyTinDust", Some("Dust dirty_tin")),
            ("deepslate", None),
            ("ingot", None),
            ("tin", None),
            ("", None),
            ("raw_", None),
        ];
        for (name, expected) in cases {
            assert_eq!(text(of_item(name)).as_deref(), expected, "{name}");
        }
    }

    #[test]
    fn chave_do_dicionario_de_minerios() {
        let (part, found) =
            of_legacy_key("item.thermalfoundation.material.ingotTin").expect("ingotTin");
        assert_eq!(part, "ingotTin");
        assert_eq!(found.material, "tin");
        assert_eq!(of_legacy_key("item.thermalfoundation.tool.wrench"), None);
    }
}
