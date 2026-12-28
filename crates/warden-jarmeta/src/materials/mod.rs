//! O que um jar declara sobre materiais: tags, minérios gerados e nomes de itens (SPEC T32;
//! ADR-0046; ARCHITECTURE §21.5).
//!
//! Serve à página "Itens repetidos entre mods". Aqui só se guarda o que está escrito no jar;
//! quem decide o que é repetido é `warden-diagnostics::duplicates`, com a lista de materiais
//! dele. Por isso o resultado depende só dos bytes do arquivo e fica no cache por hash, junto do
//! índice da D-05 ([`MaterialsCache`]).
//!
//! - **Tags de material** ([`ItemTag`]) nas três convenções: `data/forge/tags/items/ingots/tin.json`
//!   (Forge 1.13 a 1.20.x), `data/c/tags/items/tin_ingots.json` (Fabric antigo) e
//!   `data/c/tags/item/ingots/tin.json` (Fabric 1.20.5+ e `NeoForge` 1.21);
//! - **minério gerado** ([`OreFeature`]): `worldgen/configured_feature` com blocos no lugar de
//!   outros, ligado ao bioma por `worldgen/placed_feature` e `forge/biome_modifier` ou
//!   `neoforge/biome_modifier`; no 1.7.10 e no 1.12.2, o JSON de geração da `CoFH`
//!   (`assets/<mod>/world/*.json`);
//! - **nomes** ([`ItemName`]): modelos de item, estados de bloco e chaves do arquivo de idioma em
//!   inglês (`item.mekanism.ingot_tin`; no 1.12.2,
//!   `item.thermalfoundation.material.ingotTin.name`). Um deles sozinho pode ser sobra de um item
//!   que o mod tirou;
//! - **quem é quem**: os mods declarados ([`DeclaredMod`]) e a pasta de `assets/`, quando é uma
//!   só: ela pode ser de outro mod.
//!
//! [`naming`] entende as convenções: de `forge:ingots/tin`, `c:tin_ingots`, `ingot_tin` ou
//! `ingotTin` tira o tipo (lingote) e o material (`tin`).
//!
//! Entrada não confiável: além dos [`crate::Limits`], há um teto para cada arquivo, para a soma do
//! que é descompactado e para o total de textos guardados de um jar com os embutidos, e textos que
//! não são um ID válido são ignorados.

mod cache;
pub mod naming;
mod ores;
mod pack;
mod read;

use serde::{Deserialize, Serialize};

pub use cache::{MATERIALS_DIR_NAME, MaterialsCache};
pub use naming::MaterialKind;
pub use pack::{MaterialsStats, PackMaterials, read_pack_materials};
pub use read::read_materials;

/// Versão do formato serializado de [`JarMaterials`]. Um cache de outra versão é refeito.
pub const MATERIALS_FORMAT: u32 = 4;

/// O que um jar (com os embutidos) declara sobre materiais. Só depende dos bytes do arquivo.
///
/// Os caminhos de arquivo são os de dentro do jar; os de um embutido começam pelo caminho dele
/// (`META-INF/jars/a.jar!/data/…`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JarMaterials {
    /// [`MATERIALS_FORMAT`] de quando foi lido.
    pub format: u32,
    /// SHA-256 do arquivo do jar, em hexadecimal minúsculo.
    pub sha256: String,
    /// Há mais no jar do que está aqui: um dos tetos da leitura cortou, ou um embutido não foi lido
    /// (grande demais, fundo demais ou corrompido). Nenhum mod conhecido chega perto dos tetos.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
    /// Mods declarados pelo jar e pelos embutidos, por ID.
    pub mods: Vec<DeclaredMod>,
    /// A pasta de `assets/` com modelos de item, estados de bloco ou idioma, em minúsculas, quando
    /// o jar e os embutidos só têm uma. Com mais de uma não se sabe quais são de mods do jar: há
    /// traduções e modelos para outros mods.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_assets: Option<String>,
    /// Tags de material.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<ItemTag>,
    /// Itens cujo nome pode ser o de um material ou que estão nas tags e gerações do jar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<ItemName>,
    /// Minério gerado no mundo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ores: Vec<OreFeature>,
}

impl JarMaterials {
    /// O jar, ou um embutido, declara este mod? O ID é em minúsculas.
    #[must_use]
    pub fn declares(&self, id: &str) -> bool {
        self.mods.iter().any(|module| module.id == id)
    }
}

/// Um mod que o jar declara.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeclaredMod {
    /// O ID, em minúsculas.
    pub id: String,
    /// A versão escrita no descritor; `None` se falta ou ficou com um marcador (`${version}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Só um jar embutido o declara, não o de fora.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub embedded: bool,
}

/// Uma tag de material e os itens que o jar põe nela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemTag {
    /// ID da tag (`forge:ingots/tin`).
    pub id: String,
    /// O arquivo.
    pub file: String,
    /// IDs dos itens (`mekanism:ingot_tin`), com as tags do próprio jar já abertas. Referências a
    /// tags que o jar não traz ficam de fora.
    pub items: Vec<String>,
}

/// De onde veio o nome de um item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NameSource {
    /// `assets/<ns>/models/item/<nome>.json`, `blockstates/<nome>.json` ou `items/<nome>.json`
    /// (1.21.4 em diante): o texto é o ID do item.
    Model,
    /// Chave `item.<ns>.<nome>` ou `block.<ns>.<nome>` do idioma: o texto é o ID do item.
    Lang,
    /// Chave de um `.lang` (1.12.2 e anteriores): o texto é a chave, sem o `.name`. O ID do item
    /// não está escrito no jar nessas versões.
    LegacyLang,
}

/// O nome de um item. O mesmo item aparece uma vez para cada [`NameSource`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemName {
    /// Espaço de nomes do item, em minúsculas.
    pub namespace: String,
    /// O ID do item ou a chave do idioma (veja [`NameSource`]).
    pub text: String,
    /// De onde veio.
    pub source: NameSource,
    /// O arquivo.
    pub file: String,
}

/// Como o minério é declarado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OreSource {
    /// `worldgen/configured_feature` (Minecraft 1.16 em diante).
    ConfiguredFeature,
    /// JSON de geração da `CoFH` (1.7.10 e 1.12.2).
    Cofh,
}

/// Uma geração de minério declarada no jar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OreFeature {
    /// ID da geração (`mekanism:ore_tin_small`) ou, na `CoFH`, o nome dela (`tin`).
    pub id: String,
    /// Espaço de nomes de quem gera, em minúsculas.
    pub namespace: String,
    /// Como foi declarada.
    pub source: OreSource,
    /// O arquivo.
    pub file: String,
    /// Os blocos que ela põe no mundo (`mekanism:tin_ore`; na `CoFH`, também o tipo:
    /// `thermalfoundation:ore/tin`).
    pub blocks: Vec<String>,
    /// Os `biome_modifier` que ligam a geração a biomas. Vazio: a ligação, se existe, é feita em
    /// código (sempre assim no Fabric).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub biome_modifiers: Vec<String>,
}
