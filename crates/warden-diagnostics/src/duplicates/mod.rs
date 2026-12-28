//! Itens repetidos entre mods (SPEC T32, ADR-0046; W-09).
//!
//! A partir do que os jars declaram ([`warden_jarmeta::materials`]), [`analyze`] diz quais
//! materiais mais de um mod adiciona, quem gera o minério, com que certeza se sabe disso e qual
//! mod junta os repetidos nesta versão do jogo. É sempre um conselho: nada aqui é um
//! [`crate::Finding`], então não entra entre erros e avisos nem barra teste ou publicação.
//!
//! Regras:
//!
//! - **Repetido** é o material com o mesmo tipo de item (lingote, minério, minério bruto, pó,
//!   placa, pepita ou bloco) em dois ou mais mods, ou com minério gerado por dois ou mais. O mod
//!   é o espaço de nomes do ID, e o Minecraft conta como um. O espaço de nomes é do jar que
//!   declara o mod: arquivos para um mod que não está no pack não o criam.
//! - **Certo ou provável**: uma tag é certa; o nome de um item é provável, e só conta se o item tem
//!   nome no idioma e modelo. Até a 1.12.2 tudo é provável, porque os mods registram os materiais
//!   em código. O minério é certo quando um
//!   `biome_modifier` do loader do pack o liga a um bioma.
//! - A lista de materiais e a de unificadores são dados: `data/materials.toml` e
//!   `data/unifiers.toml`.

mod config;
mod data;

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use warden_jarmeta::Loader;
use warden_jarmeta::materials::{
    ItemName, JarMaterials, MaterialKind, NameSource, OreFeature, OreSource, naming,
};

pub use config::UnifierConfig;

use crate::Result;
use crate::pretest::release_cmp;
use data::{Data, OreSupport, Unifier};

/// O espaço de nomes do próprio jogo.
const MINECRAFT: &str = "minecraft";

/// Um mod do pack, com o que o jar dele declara.
#[derive(Debug, Clone, Copy)]
pub struct PackMod<'a> {
    /// Chave do item no pack.
    pub item: &'a str,
    /// Nome mostrado.
    pub name: &'a str,
    /// ID do projeto na fonte: reconhece um unificador recém-adicionado, ainda sem o jar no
    /// computador.
    pub project_id: Option<&'a str>,
    /// O que o jar declara; `None` se ele não está no computador ou não pôde ser lido.
    pub materials: Option<&'a JarMaterials>,
}

/// O pack a analisar.
#[derive(Debug, Clone, Copy)]
pub struct DuplicatesInput<'a> {
    /// Versão do Minecraft.
    pub minecraft: &'a str,
    /// Loader do pack.
    pub loader: Loader,
    /// Os mods ligados, na ordem do pack.
    pub mods: &'a [PackMod<'a>],
    /// Pastas em que a configuração do unificador pode estar, da preferida para a outra: a do
    /// pack e a da instância.
    pub config_roots: &'a [PathBuf],
}

/// Com que certeza se sabe de algo.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub enum MaterialConfidence {
    /// Pelo nome, ou sem a ligação com o bioma.
    Probable,
    /// Declarado pelo mod.
    Certain,
}

/// Um mod que participa de um material repetido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct MaterialMod {
    /// Espaço de nomes (`mekanism`; o jogo é `minecraft`).
    pub namespace: String,
    /// Nome mostrado.
    pub name: String,
    /// Chave do item no pack; `None` para o próprio Minecraft.
    pub item: Option<String>,
    /// O ID do item (`mekanism:ingot_tin`) ou, de quem só gera o minério, o do bloco dele. Até a
    /// 1.12.2, a chave do item no arquivo de idioma, que é o que o jar traz.
    pub item_id: String,
    /// O arquivo do jar de onde o ID saiu; `None` para o próprio Minecraft.
    pub file: Option<String>,
    /// Gera o minério deste material no mundo, e com que certeza; `None` se não gera.
    pub ore: Option<MaterialConfidence>,
    /// O arquivo que declara a geração.
    pub ore_file: Option<String>,
}

/// Como se sabe que o material se repete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MaterialEvidence {
    /// Os mods põem o item deles na mesma tag.
    Tag {
        /// As tags (`forge:ingots/tin`), em ordem.
        tags: Vec<String>,
        /// Em quantos jars.
        mods: u32,
    },
    /// Pelo nome do item, nos modelos e nos arquivos de idioma.
    Name {
        /// Um dos nomes (`ingotTin`).
        name: String,
        /// Em quantos jars.
        mods: u32,
    },
    /// Só pela geração de minério.
    Ore,
}

/// Um material que mais de um mod adiciona.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RepeatedMaterial {
    /// ID do material (`tin`).
    pub id: String,
    /// Nome em português (`Estanho`).
    pub name: String,
    /// O tipo de item de que a página fala: o primeiro repetido, na ordem de [`MaterialKind`].
    pub kind: MaterialKind,
    /// Quantos mods têm o próprio item desse tipo.
    pub item_mods: u32,
    /// Quantos mods geram o minério.
    pub ore_mods: u32,
    /// Os mods que têm esse item ou geram o minério, com quem gera primeiro.
    pub mods: Vec<MaterialMod>,
    /// Como se sabe.
    pub evidence: MaterialEvidence,
    /// A pasta das gerações de minério (`worldgen/configured_feature`), quando alguma foi lida
    /// de um jar.
    pub ore_folder: Option<String>,
    /// Com que certeza.
    pub confidence: MaterialConfidence,
    /// O unificador do pack junta este material.
    pub unified: bool,
    /// O minério é gerado por dois ou mais mods e nada no pack resolve isso.
    pub ore_repeated: bool,
}

/// Um unificador.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UnifierRef {
    /// Nome curto (`almostunified`).
    pub id: String,
    /// Nome do mod.
    pub name: String,
    /// ID do projeto no Modrinth.
    pub modrinth_id: String,
    /// ID do projeto na CurseForge.
    pub curseforge_id: u32,
    /// Ano da última atualização, quando está parado.
    pub outdated_since: Option<u16>,
}

/// O que o unificador faz com a geração de minério.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum OreUnification {
    /// Nada: nesta versão ele não mexe nisso.
    Unsupported,
    /// Pode desligar os repetidos, mas a opção está desligada (o padrão).
    Off,
    /// Desliga os repetidos.
    On,
}

/// O que fazer com os repetidos nesta versão e neste loader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UnifierSolution {
    /// Um unificador tem arquivo para o pack e não está nele.
    Suggested {
        /// Qual.
        unifier: UnifierRef,
        /// O que ele faz com o minério, na configuração de fábrica.
        ore: OreUnification,
    },
    /// O pack já tem um unificador.
    Installed {
        /// Qual.
        unifier: UnifierRef,
        /// Chave do item no pack.
        item: String,
        /// A versão que o jar declara; `None` sem o jar no computador.
        version: Option<String>,
        /// Pasta da configuração.
        config_dir: String,
        /// O arquivo principal da configuração, se já existe.
        config_file: Option<String>,
        /// O que ele faz com o minério, pela configuração lida.
        ore: OreUnification,
    },
    /// Nenhum unificador mantido tem arquivo para esta versão.
    None,
}

/// Um gerador de materiais que está no pack: cria itens, não junta os repetidos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GeneratorRef {
    /// Nome do mod.
    pub name: String,
    /// Chave do item no pack.
    pub item: String,
}

/// O resultado da análise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DuplicatesReport {
    /// Versão do Minecraft.
    pub minecraft: String,
    /// Até a 1.12.2, a leitura é aproximada.
    pub approximate: bool,
    /// Mods lidos.
    pub mods: u32,
    /// Os materiais repetidos: primeiro os de minério em dobro, depois os de mais mods.
    pub materials: Vec<RepeatedMaterial>,
    /// O que fazer.
    pub solution: UnifierSolution,
    /// Geradores de material no pack.
    pub generators: Vec<GeneratorRef>,
}

impl DuplicatesReport {
    /// Materiais com minério de dois ou mais mods sem nada que resolva a geração: o que tira
    /// pontos da saúde do pack (T32).
    #[must_use]
    pub fn repeated_ores(&self) -> usize {
        self.materials.iter().filter(|m| m.ore_repeated).count()
    }
}

/// Analisa o pack.
///
/// # Errors
///
/// Só se os dados embutidos estiverem errados (um bug, coberto por teste).
pub fn analyze(input: &DuplicatesInput<'_>) -> Result<DuplicatesReport> {
    let data = data::get()?;
    let legacy = release_cmp(input.minecraft, "1.13").is_some_and(Ordering::is_lt);
    let (solution, config) = solution(input, data);
    let mut found = Collected::new(input, data, legacy);
    found.vanilla();
    for own in [true, false] {
        for position in 0..input.mods.len() {
            found.tags(position, own);
        }
    }
    found.names();
    for position in 0..input.mods.len() {
        found.ores(position);
    }
    let mut materials: Vec<RepeatedMaterial> = found
        .materials
        .iter()
        .filter_map(|(&material, claims)| found.repeated(material, claims, &solution, &config))
        .collect();
    materials
        .sort_by_cached_key(|m| (m.ore_mods < 2, Reverse(m.mods.len()), m.name.to_lowercase()));
    Ok(DuplicatesReport {
        minecraft: input.minecraft.to_owned(),
        approximate: legacy,
        mods: count(input.mods.iter().filter(|m| m.materials.is_some()).count()),
        materials,
        solution,
        generators: data
            .generators
            .iter()
            .filter_map(|generator| {
                Some(GeneratorRef {
                    name: generator.name.clone(),
                    item: installed(input, &generator.mod_ids, &[])?.item.to_owned(),
                })
            })
            .collect(),
    })
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// O nome do loader em `unifiers.toml`. O Quilt usa os arquivos do Fabric.
fn loader_id(loader: Loader) -> &'static str {
    match loader {
        Loader::Fabric | Loader::Quilt => "fabric",
        Loader::Forge => "forge",
        Loader::NeoForge => "neoforge",
    }
}

/// O mod do pack com um destes IDs no jar ou de um destes projetos.
fn installed<'a>(
    input: &DuplicatesInput<'a>,
    mod_ids: &[String],
    projects: &[&str],
) -> Option<&'a PackMod<'a>> {
    input.mods.iter().find(|module| {
        module
            .materials
            .is_some_and(|materials| mod_ids.iter().any(|id| materials.declares(id)))
            || module.project_id.is_some_and(|id| projects.contains(&id))
    })
}

fn solution(input: &DuplicatesInput<'_>, data: &Data) -> (UnifierSolution, UnifierConfig) {
    let loader = loader_id(input.loader);
    let refer = |unifier: &Unifier| UnifierRef {
        id: unifier.id.clone(),
        name: unifier.name.clone(),
        modrinth_id: unifier.modrinth.clone(),
        curseforge_id: unifier.curseforge,
        outdated_since: unifier.outdated_since,
    };
    for unifier in &data.unifiers {
        let curseforge = unifier.curseforge.to_string();
        let projects = [unifier.modrinth.as_str(), curseforge.as_str()];
        let Some(module) = installed(input, &unifier.mod_ids, &projects) else {
            continue;
        };
        // Só a configuração do AlmostUnified tem leitor; a do UniDict não muda o que se mostra.
        let config = if unifier.id == "almostunified" {
            UnifierConfig::read(input.config_roots, &unifier.config_dir)
        } else {
            UnifierConfig::default()
        };
        let ore = match unifier.ore_support(loader, input.minecraft) {
            Some(OreSupport::Config) if config.ores => OreUnification::On,
            Some(OreSupport::Config) => OreUnification::Off,
            Some(OreSupport::Never) | None => OreUnification::Unsupported,
        };
        let solution = UnifierSolution::Installed {
            unifier: refer(unifier),
            item: module.item.to_owned(),
            version: module.materials.and_then(|materials| {
                let mut mods = materials.mods.iter();
                let declared = mods.find(|module| unifier.mod_ids.contains(&module.id))?;
                declared.version.clone()
            }),
            config_dir: unifier.config_dir.clone(),
            config_file: config.file.clone(),
            ore,
        };
        return (solution, config);
    }
    let suggested = data.unifiers.iter().find_map(|unifier| {
        let ore = match unifier.ore_support(loader, input.minecraft)? {
            OreSupport::Never => OreUnification::Unsupported,
            OreSupport::Config => OreUnification::Off,
        };
        Some(UnifierSolution::Suggested {
            unifier: refer(unifier),
            ore,
        })
    });
    (
        suggested.unwrap_or(UnifierSolution::None),
        UnifierConfig::default(),
    )
}

/// O item de um mod para um material e um tipo.
#[derive(Debug, Clone)]
struct ItemClaim {
    /// Posição do jar; `None` para o próprio jogo.
    owner: Option<usize>,
    id: String,
    file: Option<String>,
    /// O nome de que o tipo saiu, quando não foi de uma tag.
    name: Option<String>,
}

impl ItemClaim {
    /// Uma tag vale mais que um nome.
    fn certain(&self) -> bool {
        self.name.is_none()
    }
}

/// Um item achado só pelo nome, com os sinais de que ele existe.
#[derive(Debug, Default)]
struct NamedItem<'a> {
    /// Tem modelo ou estado de bloco.
    model: bool,
    /// Tem nome no arquivo de idioma.
    lang: bool,
    /// O jar dele e o arquivo de onde saiu.
    owner: Option<(usize, &'a str)>,
}

/// A geração de minério de um mod para um material.
#[derive(Debug, Clone)]
struct OreClaim {
    owner: Option<usize>,
    block: String,
    file: Option<String>,
    source: Option<OreSource>,
    confidence: MaterialConfidence,
}

/// Tudo o que se sabe de um material.
#[derive(Debug, Default)]
struct Claims {
    /// Por tipo e espaço de nomes.
    items: BTreeMap<MaterialKind, BTreeMap<String, ItemClaim>>,
    /// Tags vistas, por tipo.
    tags: BTreeMap<MaterialKind, BTreeSet<String>>,
    /// Por espaço de nomes.
    ores: BTreeMap<String, OreClaim>,
}

/// Quem declara um mod.
#[derive(Debug, Clone, Copy)]
struct Declared {
    position: usize,
    embedded: bool,
}

/// O que um jar diz de quem é, para achar o dono de cada item sem percorrer a lista de mods.
#[derive(Debug, Default)]
struct Declares<'a> {
    /// Os mods declarados, e se só um embutido os declara.
    mods: HashMap<&'a str, bool>,
    /// Até a 1.12.2, o espaço de nomes de [`undeclared`].
    folder: Option<&'a str>,
}

struct Collected<'a> {
    input: &'a DuplicatesInput<'a>,
    data: &'a Data,
    legacy: bool,
    /// Na ordem dos jars.
    jars: Vec<Declares<'a>>,
    /// O jar que declara cada mod: o primeiro que o declara por fora ou, sem nenhum, o primeiro que
    /// o embute.
    declared: HashMap<&'a str, Declared>,
    /// Até a 1.12.2, o jar de cada espaço de nomes de [`undeclared`].
    undeclared: HashMap<&'a str, usize>,
    /// Da 1.13 em diante, o jar de cada item de um espaço de nomes que nenhum mod declara
    /// ([`complete_items`]).
    complete: HashMap<&'a str, usize>,
    /// Material de cada bloco de minério, pelas tags do pack todo.
    ore_blocks: HashMap<&'a str, usize>,
    materials: BTreeMap<usize, Claims>,
}

impl<'a> Collected<'a> {
    fn new(input: &'a DuplicatesInput<'a>, data: &'a Data, legacy: bool) -> Self {
        let mut jars: Vec<Declares<'a>> = input.mods.iter().map(|_| Declares::default()).collect();
        let mut declared: HashMap<&str, Declared> = HashMap::new();
        let mut alone = HashMap::new();
        let mut ore_blocks = HashMap::new();
        for ((position, module), jar) in input.mods.iter().enumerate().zip(&mut jars) {
            let Some(materials) = module.materials else {
                continue;
            };
            for module in &materials.mods {
                jar.mods.insert(&module.id, module.embedded);
                let found = Declared {
                    position,
                    embedded: module.embedded,
                };
                let known = declared.entry(&module.id).or_insert(found);
                if known.embedded && !found.embedded {
                    *known = found;
                }
            }
            jar.folder = undeclared(materials).filter(|_| legacy);
            if let Some(namespace) = jar.folder {
                alone.entry(namespace).or_insert(position);
            }
            for tag in &materials.tags {
                let Some((MaterialKind::Ore, material)) = known_tag(data, &tag.id) else {
                    continue;
                };
                for item in &tag.items {
                    ore_blocks.entry(item.as_str()).or_insert(material);
                }
            }
        }
        let mut complete = HashMap::new();
        for (position, module) in input.mods.iter().enumerate() {
            let Some(materials) = module.materials.filter(|_| !legacy) else {
                continue;
            };
            for id in complete_items(materials, &declared) {
                complete.entry(id).or_insert(position);
            }
        }
        Self {
            input,
            data,
            legacy,
            jars,
            declared,
            undeclared: alone,
            complete,
            ore_blocks,
            materials: BTreeMap::new(),
        }
    }

    /// Os itens do próprio jogo. O minério dele sempre aparece no mundo.
    fn vanilla(&mut self) {
        for (position, material) in self.data.materials.iter().enumerate() {
            for kind in MaterialKind::ALL {
                let Some(id) = material.vanilla_item(kind, self.input.minecraft) else {
                    continue;
                };
                let claims = self.materials.entry(position).or_default();
                claims.items.entry(kind).or_default().insert(
                    MINECRAFT.to_owned(),
                    ItemClaim {
                        owner: None,
                        id: id.to_owned(),
                        file: None,
                        name: None,
                    },
                );
                if kind == MaterialKind::Ore {
                    claims.ores.insert(
                        MINECRAFT.to_owned(),
                        OreClaim {
                            owner: None,
                            block: id.to_owned(),
                            file: None,
                            source: None,
                            confidence: MaterialConfidence::Certain,
                        },
                    );
                }
            }
        }
    }

    fn materials_of(&self, position: usize) -> Option<&'a JarMaterials> {
        self.input.mods.get(position)?.materials
    }

    /// O jar de quem é um item: o próprio jar que fala dele, se também declara o mod do espaço de
    /// nomes, ou o primeiro que o declara. Se nenhum declara, o jar que traz os arquivos do item
    /// ([`complete_items`]) ou, até a 1.12.2, o que só tem conteúdo nesse espaço de nomes. `None`
    /// para o que não é de nenhum mod do pack: tags citam itens de mods opcionais, e há jars com
    /// tradução ou modelo para outros mods.
    fn owner(&self, namespace: &str, id: &str, position: usize) -> Option<usize> {
        let own = self.jars.get(position)?;
        if let Some(first) = self.declared.get(namespace) {
            // Quem só embute o mod responde por ele se ninguém o declara por fora.
            let embedded = own.mods.get(namespace);
            let mine = embedded.is_some_and(|embedded| !embedded || first.embedded);
            return Some(if mine { position } else { first.position });
        }
        if own.folder == Some(namespace) {
            return Some(position);
        }
        let by_files = self.complete.get(id);
        by_files.or_else(|| self.undeclared.get(namespace)).copied()
    }

    /// Os itens das tags de um jar: os dele (`own`) ou os de outro, que ele só cita. Os dele vêm
    /// antes, para o arquivo mostrado ser o do próprio mod.
    fn tags(&mut self, position: usize, own: bool) {
        let Some(materials) = self.materials_of(position) else {
            return;
        };
        for tag in &materials.tags {
            let Some((kind, material)) = known_tag(self.data, &tag.id) else {
                continue;
            };
            for id in &tag.items {
                let Some((namespace, _)) = id.split_once(':').filter(|(ns, _)| *ns != MINECRAFT)
                else {
                    continue;
                };
                let owner = self.owner(namespace, id, position);
                let Some(owner) = owner.filter(|owner| (*owner == position) == own) else {
                    continue;
                };
                let claims = self.materials.entry(material).or_default();
                claims.tags.entry(kind).or_default().insert(tag.id.clone());
                claims
                    .items
                    .entry(kind)
                    .or_default()
                    .entry(namespace.to_owned())
                    .or_insert_with(|| ItemClaim {
                        owner: Some(owner),
                        id: id.clone(),
                        file: Some(tag.file.clone()),
                        name: None,
                    });
            }
        }
    }

    /// Pelos nomes, só o que as tags do pack não disseram.
    fn names(&mut self) {
        // Os modelos de um jar antigo têm nomes de textura, não de itens.
        if self.legacy {
            self.legacy_names();
        } else {
            self.modern_names();
        }
    }

    /// Um item da 1.13 em diante tem nome no idioma **e** modelo ou estado de bloco. Um só dos
    /// dois é sobra de um item que o mod tirou (o `ingot_copper` do Immersive Engineering, o
    /// `iron_nugget` do Tech Reborn). Os dois podem estar em jars diferentes de um mesmo mod, como
    /// o Thermal, que tem parte dos nomes no núcleo. O dono do item tem de trazer ao menos um: o
    /// que só outro mod diz não conta.
    fn modern_names(&mut self) {
        let mut items: BTreeMap<&'a str, NamedItem<'a>> = BTreeMap::new();
        for position in 0..self.input.mods.len() {
            for item in self.names_of(position) {
                let known = items.entry(&item.text).or_default();
                match item.source {
                    NameSource::Model => known.model = true,
                    NameSource::Lang => known.lang = true,
                    NameSource::LegacyLang => continue,
                }
                if self.owner(&item.namespace, &item.text, position) == Some(position) {
                    known.owner.get_or_insert((position, item.file.as_str()));
                }
            }
        }
        for (id, item) in items {
            let Some((owner, file)) = item.owner.filter(|_| item.model && item.lang) else {
                continue;
            };
            let Some((namespace, path)) = id.split_once(':') else {
                continue;
            };
            if let Some(named) = naming::of_item(path) {
                self.claim_name(owner, namespace, (id, file), (path, &named));
            }
        }
    }

    /// Até a 1.12.2, o arquivo de idioma é a única pista.
    fn legacy_names(&mut self) {
        for position in 0..self.input.mods.len() {
            for item in self.names_of(position) {
                let owner = self.owner(&item.namespace, &item.text, position);
                if item.source != NameSource::LegacyLang || owner != Some(position) {
                    continue;
                }
                if let Some((part, named)) = naming::of_legacy_key(&item.text) {
                    let source = (item.text.as_str(), item.file.as_str());
                    self.claim_name(position, &item.namespace, source, (part, &named));
                }
            }
        }
    }

    fn names_of(&self, position: usize) -> &'a [ItemName] {
        self.materials_of(position)
            .map_or(&[][..], |materials| materials.names.as_slice())
    }

    fn claim_name(
        &mut self,
        owner: usize,
        namespace: &str,
        (id, file): (&str, &str),
        (name, named): (&str, &naming::Named),
    ) {
        let Some(material) = self.data.find(&named.material) else {
            return;
        };
        self.materials
            .entry(material)
            .or_default()
            .items
            .entry(named.kind)
            .or_default()
            .entry(namespace.to_owned())
            .or_insert_with(|| ItemClaim {
                owner: Some(owner),
                id: id.to_owned(),
                file: Some(file.to_owned()),
                name: Some(name.to_owned()),
            });
    }

    fn ores(&mut self, position: usize) {
        let Some(materials) = self.materials_of(position) else {
            return;
        };
        for ore in &materials.ores {
            let confidence = self.ore_confidence(ore);
            for block in &ore.blocks {
                let Some((namespace, path)) = block
                    .split_once(':')
                    .filter(|(namespace, _)| *namespace != MINECRAFT)
                else {
                    continue;
                };
                let (Some(owner), Some(material)) = (
                    self.owner(namespace, block, position),
                    self.ore_material(ore, block, path),
                ) else {
                    continue;
                };
                let claim = OreClaim {
                    owner: Some(owner),
                    block: block.clone(),
                    file: Some(ore.file.clone()),
                    source: Some(ore.source),
                    confidence,
                };
                let ores = &mut self.materials.entry(material).or_default().ores;
                let known = ores
                    .entry(namespace.to_owned())
                    .or_insert_with(|| claim.clone());
                if known.confidence < confidence {
                    *known = claim;
                }
            }
        }
    }

    /// O material de um bloco gerado: pelas tags de minério do pack e, na falta, pelo nome. Na
    /// `CoFH`, o nome está no tipo do bloco (`thermalfoundation:ore/tin`) ou no da geração.
    fn ore_material(&self, ore: &OreFeature, block: &str, path: &str) -> Option<usize> {
        match ore.source {
            OreSource::ConfiguredFeature => self.ore_blocks.get(block).copied().or_else(|| {
                let named = naming::of_item(path)?;
                (named.kind == MaterialKind::Ore).then(|| self.data.find(&named.material))?
            }),
            OreSource::Cofh => match path.split_once('/') {
                Some(("ore", kind)) => self.data.find(kind),
                Some(_) => None,
                None => self.data.find(&ore.id),
            },
        }
    }

    /// Certo com um `biome_modifier` que o loader do pack lê. A pasta é `forge/` no Forge e no
    /// NeoForge 1.20.1, e `neoforge/` no NeoForge a partir da 1.20.2.
    fn ore_confidence(&self, ore: &OreFeature) -> MaterialConfidence {
        let folder = match self.input.loader {
            Loader::Fabric | Loader::Quilt => return MaterialConfidence::Probable,
            Loader::NeoForge
                if !release_cmp(self.input.minecraft, "1.20.1").is_some_and(Ordering::is_le) =>
            {
                "/neoforge/biome_modifier/"
            }
            Loader::Forge | Loader::NeoForge => "/forge/biome_modifier/",
        };
        if ore.biome_modifiers.iter().any(|file| file.contains(folder)) {
            MaterialConfidence::Certain
        } else {
            MaterialConfidence::Probable
        }
    }

    fn repeated(
        &self,
        material: usize,
        claims: &Claims,
        solution: &UnifierSolution,
        config: &UnifierConfig,
    ) -> Option<RepeatedMaterial> {
        let info = self.data.materials.get(material)?;
        let repeated = claims.items.iter().find(|(_, mods)| mods.len() >= 2);
        if repeated.is_none() && claims.ores.len() < 2 {
            return None;
        }
        let kind = repeated.map_or(MaterialKind::Ore, |(kind, _)| *kind);
        let nothing = BTreeMap::new();
        let main = claims.items.get(&kind).unwrap_or(&nothing);

        // Só quem tem o tipo de que o resumo fala ou gera o minério.
        let namespaces: BTreeSet<&String> = main.keys().chain(claims.ores.keys()).collect();
        let mut mods: Vec<MaterialMod> = namespaces
            .into_iter()
            .filter_map(|namespace| self.material_mod(namespace, main, &claims.ores))
            .collect();
        mods.sort_by_cached_key(|m| {
            (
                m.ore.is_none(),
                m.namespace == MINECRAFT,
                m.name.to_lowercase(),
            )
        });

        let tagged = main.values().filter(|claim| claim.certain()).count();
        // O jogo não é um jar.
        let jars = |only_tagged: bool| {
            let owners = main
                .values()
                .filter(|claim| claim.certain() || !only_tagged)
                .filter_map(|claim| claim.owner);
            count(owners.count())
        };
        let tags = claims.tags.get(&kind);
        let named = main.values().find_map(|claim| claim.name.clone());
        let evidence = match (tags, named) {
            // Uma tag só diz que se repete se dois mods estão nela (o jogo conta como um).
            (Some(tags), _) if tagged >= 2 => MaterialEvidence::Tag {
                tags: tags.iter().cloned().collect(),
                mods: jars(true),
            },
            (_, Some(name)) if main.len() >= 2 => MaterialEvidence::Name {
                name,
                mods: jars(false),
            },
            _ => MaterialEvidence::Ore,
        };
        let confidence = match evidence {
            _ if self.legacy => MaterialConfidence::Probable,
            MaterialEvidence::Tag { .. } => MaterialConfidence::Certain,
            MaterialEvidence::Name { .. } => MaterialConfidence::Probable,
            MaterialEvidence::Ore => {
                let certain = |ore: &&OreClaim| ore.confidence == MaterialConfidence::Certain;
                if claims.ores.values().filter(certain).count() >= 2 {
                    MaterialConfidence::Certain
                } else {
                    MaterialConfidence::Probable
                }
            }
        };

        let covers = |kind: MaterialKind| {
            let tags = claims.tags.get(&kind);
            // Até a 1.12.2 o UniDict trabalha pelo dicionário de minérios, que o jar não traz.
            self.legacy || tags.into_iter().flatten().any(|tag| config.covers(tag))
        };
        let (unified, ore_unified) = match solution {
            UnifierSolution::Installed { ore, .. } => (
                covers(kind),
                *ore == OreUnification::On && covers(MaterialKind::Ore),
            ),
            UnifierSolution::Suggested { .. } | UnifierSolution::None => (false, false),
        };
        let ore_mods = claims.ores.len();
        Some(RepeatedMaterial {
            id: info.id.clone(),
            name: info.name.clone(),
            kind,
            item_mods: count(main.len()),
            ore_mods: count(ore_mods),
            mods,
            evidence,
            ore_folder: claims
                .ores
                .values()
                .find_map(|ore| ore.source)
                .map(|source| {
                    match source {
                        OreSource::ConfiguredFeature => "worldgen/configured_feature",
                        OreSource::Cofh => "world",
                    }
                    .to_owned()
                }),
            confidence,
            unified,
            ore_repeated: ore_mods >= 2 && !ore_unified,
        })
    }

    /// Um mod da lista, com o item do tipo do cartão; quem só gera o minério mostra o bloco dele.
    fn material_mod(
        &self,
        namespace: &str,
        items: &BTreeMap<String, ItemClaim>,
        ores: &BTreeMap<String, OreClaim>,
    ) -> Option<MaterialMod> {
        let ore = ores.get(namespace);
        let (owner, item_id, file) = match (items.get(namespace), ore) {
            (Some(item), _) => (item.owner, &item.id, &item.file),
            (None, Some(ore)) => (ore.owner, &ore.block, &ore.file),
            (None, None) => return None,
        };
        let module = owner.and_then(|position| self.input.mods.get(position));
        Some(MaterialMod {
            namespace: namespace.to_owned(),
            name: module.map_or("Minecraft", |module| module.name).to_owned(),
            item: module.map(|module| module.item.to_owned()),
            item_id: item_id.clone(),
            file: file.clone(),
            ore: ore.map(|ore| ore.confidence),
            ore_file: ore.and_then(|ore| ore.file.clone()),
        })
    }
}

/// Os itens que um jar tem com certeza num espaço de nomes que nenhum mod do pack declara (o de um
/// mod que usa nos itens outro nome que não o ID dele): com modelo e nome no próprio jar, e que ele
/// põe numa tag ou gera. Sem a tag e a geração, só se essa for a única pasta de `assets/` do jar;
/// com outras, os arquivos podem ser para um mod ausente. Uma tradução nunca basta.
fn complete_items<'a>(
    materials: &'a JarMaterials,
    declared: &HashMap<&str, Declared>,
) -> Vec<&'a str> {
    let mut sources: BTreeMap<&str, (bool, bool)> = BTreeMap::new();
    for name in &materials.names {
        if declared.contains_key(name.namespace.as_str()) {
            continue;
        }
        let (model, lang) = sources.entry(&name.text).or_default();
        match name.source {
            NameSource::Model => *model = true,
            NameSource::Lang => *lang = true,
            NameSource::LegacyLang => {}
        }
    }
    sources.retain(|_, found| *found == (true, true));
    if sources.is_empty() || undeclared(materials).is_some() {
        return sources.into_keys().collect();
    }
    let tagged = materials.tags.iter().flat_map(|tag| &tag.items);
    let generated = materials.ores.iter().flat_map(|ore| &ore.blocks);
    let cited: BTreeSet<&str> = tagged.chain(generated).map(String::as_str).collect();
    sources
        .into_keys()
        .filter(|id| cited.contains(id))
        .collect()
}

/// O espaço de nomes de um jar que não usa o ID do mod nele (comum até a 1.12.2) ou não tem
/// descritor: a única pasta de `assets/` com conteúdo. Com mais de uma, ou com a do próprio mod,
/// não há como saber que a outra não é de um mod ausente.
fn undeclared(materials: &JarMaterials) -> Option<&str> {
    let [only] = materials.assets.as_slice() else {
        return None;
    };
    (!materials.declares(only)).then_some(only.as_str())
}

/// O tipo e o material de uma tag, se está na lista.
fn known_tag(data: &Data, id: &str) -> Option<(MaterialKind, usize)> {
    let named = naming::of_tag(id)?;
    Some((named.kind, data.find(&named.material)?))
}
