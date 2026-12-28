//! Leitura dos materiais de um jar e dos embutidos que o loader carrega.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Seek};

use serde_json::Value;
use zip::ZipArchive;

use super::naming;
use super::ores;
use super::{DeclaredMod, ItemName, ItemTag, JarMaterials, MATERIALS_FORMAT, NameSource};
use crate::error::Error;
use crate::limits::Limits;
use crate::model::{JarMetadata, Warning, WarningCode};
use crate::read::read_jar_bytes;
use crate::text;

/// Maior arquivo de dados lido (tag, geração de minério). Os reais têm poucos KB.
const MAX_DATA_BYTES: u64 = 512 * 1024;
/// Soma dos bytes descompactados de um jar com os embutidos, fora os próprios embutidos.
const MAX_TOTAL_BYTES: u64 = 96 * 1024 * 1024;
/// Acima disto, um JSON só é lido se for válido: o modo tolerante é para arquivos pequenos
/// escritos à mão.
const MAX_LENIENT_BYTES: usize = 256 * 1024;
/// Textos guardados ou percorridos por jar, com os embutidos: itens de tags, nomes, blocos e
/// ligações de minério. Sem um teto para a soma, muitas tags minúsculas que citam uma grande
/// repetiriam a lista dela. Cada um é contado antes de ser guardado, nunca depois. Um mod com
/// centenas de materiais tem poucos milhares.
const MAX_VALUES: usize = 100_000;
/// Um texto comprido (com o caminho que vai junto) conta por mais de um: um a cada tantos bytes.
const VALUE_BYTES: usize = 128;
/// Voltas ao abrir tags que citam outras tags.
const MAX_TAG_DEPTH: usize = 8;
/// Maior ID ou chave guardada.
const MAX_TEXT: usize = 256;
/// Maior caminho dentro de um jar. O caminho é guardado com cada item.
const MAX_PATH: usize = 512;

/// Lê o que um jar já na memória declara sobre materiais. `sha256` é o hash dos bytes
/// ([`crate::index::sha256_hex`]).
///
/// # Errors
///
/// Os de [`read_jar_bytes`]. Arquivos ilegíveis dentro do jar e embutidos que não abrem ficam de
/// fora.
pub fn read_materials(
    bytes: &[u8],
    sha256: String,
    limits: &Limits,
) -> Result<JarMaterials, Error> {
    let meta = read_jar_bytes(bytes, limits)?;
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| Error::InvalidArchive {
        detail: e.to_string(),
    })?;
    let mut walk = Walk {
        limits,
        nested_budget: limits.max_total_nested_bytes,
        room: Room {
            bytes: MAX_TOTAL_BYTES,
            values: MAX_VALUES,
            partial: false,
        },
        mods: BTreeMap::new(),
        assets: BTreeSet::new(),
        out: JarMaterials {
            format: MATERIALS_FORMAT,
            sha256,
            partial: false,
            mods: Vec::new(),
            only_assets: None,
            tags: Vec::new(),
            names: Vec::new(),
            ores: Vec::new(),
        },
    };
    walk.visit(&mut zip, &meta, "");
    let Walk {
        mut out,
        mods,
        mut assets,
        room,
        ..
    } = walk;
    out.partial = room.partial;
    out.mods = mods
        .into_iter()
        .map(|(id, (version, embedded))| DeclaredMod {
            id,
            version,
            embedded,
        })
        .collect();
    out.only_assets = assets.pop_first().filter(|_| assets.is_empty());
    Ok(out)
}

struct Walk<'l> {
    limits: &'l Limits,
    nested_budget: u64,
    room: Room,
    /// Versão de cada mod, e se só um embutido o declara.
    mods: BTreeMap<String, (Option<String>, bool)>,
    /// Até duas pastas de `assets/`: basta para saber se há uma só.
    assets: BTreeSet<String>,
    out: JarMaterials,
}

impl Walk<'_> {
    fn visit<R: Read + Seek>(&mut self, zip: &mut ZipArchive<R>, meta: &JarMetadata, prefix: &str) {
        for module in &meta.mods {
            // Um marcador que o empacotamento não trocou não é uma versão.
            let version = module.version.clone().filter(|text| !text.contains("${"));
            let id = module.id.to_ascii_lowercase();
            // O jar de fora é visitado antes dos embutidos.
            let known = self.mods.entry(id).or_insert((None, !prefix.is_empty()));
            known.0 = known.0.take().or(version);
        }
        let mut jar = JarFiles {
            names: zip
                .file_names()
                .flatten()
                .map(|name| name.to_string())
                .filter(|name| name.len() <= MAX_PATH)
                .collect(),
            zip,
            room: &mut self.room,
        };
        for namespace in jar.names.iter().filter_map(|name| asset_namespace(name)) {
            if self.assets.len() == 2 {
                break;
            }
            if !namespace.eq_ignore_ascii_case("minecraft") {
                self.assets.insert(namespace.to_ascii_lowercase());
            }
        }
        let tags = tags(&mut jar, prefix);
        let ores = ores::read(&mut jar, prefix);
        // Um item que o jar põe numa tag ou gera interessa mesmo que o nome dele não diga o tipo.
        let items = tags.iter().flat_map(|tag| &tag.items);
        let cited: BTreeSet<&str> = items
            .chain(ores.iter().flat_map(|ore| &ore.blocks))
            .map(String::as_str)
            .collect();
        let names = names(&mut jar, prefix, self.limits, &cited);
        self.out.tags.extend(tags);
        self.out.names.extend(names);
        self.out.ores.extend(ores);
        // Os nomes das entradas não ficam na memória enquanto os embutidos são lidos.
        drop(jar);

        // Os embutidos que a leitura dos metadados já recusou. Um que falta no jar não é um corte.
        let refused = |warning: &Warning| warning.code == WarningCode::UnreadableNestedJar;
        self.room.partial |= meta.warnings.iter().any(refused);
        for nested in &meta.nested {
            let Some(nested_meta) = nested.metadata.as_deref() else {
                continue;
            };
            if nested.path.len() > MAX_PATH {
                self.room.partial = true;
                continue;
            }
            let max = self.limits.max_nested_jar_bytes.min(self.nested_budget);
            let Some(entry) = read_entry(zip, nested.path.trim_start_matches('/'), max) else {
                continue;
            };
            self.nested_budget = self.nested_budget.saturating_sub(len(&entry.bytes));
            self.room.partial |= entry.cut;
            if !entry.whole {
                continue;
            }
            let Ok(mut inner) = ZipArchive::new(Cursor::new(entry.bytes)) else {
                continue;
            };
            self.visit(
                &mut inner,
                nested_meta,
                &format!("{prefix}{}!/", nested.path),
            );
        }
    }
}

/// O que ainda cabe na leitura de um jar com os embutidos.
struct Room {
    /// Bytes a descompactar ([`MAX_TOTAL_BYTES`]).
    bytes: u64,
    /// Textos a guardar ou percorrer ([`MAX_VALUES`]).
    values: usize,
    /// Algo já ficou de fora por não caber.
    partial: bool,
}

impl Room {
    /// Conta um texto de `bytes` bytes; `false` quando não cabe mais nada.
    fn take(&mut self, bytes: usize) -> bool {
        let left = self.values.checked_sub(1 + bytes / VALUE_BYTES);
        self.values = left.unwrap_or(0);
        self.partial |= left.is_none();
        left.is_some()
    }

    /// Ainda cabe algum texto? Só para perguntar quando há mais a ler.
    fn left(&mut self) -> bool {
        self.partial |= self.values == 0;
        self.values > 0
    }
}

/// As entradas de um zip aberto, com o que ainda cabe da leitura toda.
pub(super) struct JarFiles<'a, R> {
    /// Nomes das entradas, em ordem.
    pub(super) names: BTreeSet<String>,
    zip: &'a mut ZipArchive<R>,
    room: &'a mut Room,
}

impl<R: Read + Seek> JarFiles<'_, R> {
    /// Um arquivo de texto, até `max` bytes e dentro do orçamento. O que foi descompactado conta
    /// mesmo quando o arquivo é recusado.
    fn text(&mut self, name: &str, max: u64) -> Option<String> {
        let entry = read_entry(self.zip, name, max.min(self.room.bytes))?;
        self.room.bytes = self.room.bytes.saturating_sub(len(&entry.bytes));
        self.room.partial |= entry.cut;
        entry.whole.then(|| text::decode(&entry.bytes).text)
    }

    /// Conta estes textos, de um arquivo só, e fica com os que ainda cabem.
    pub(super) fn keep(&mut self, mut list: Vec<String>) -> Vec<String> {
        list.retain(|text| self.room.take(text.len()));
        list
    }

    /// Ainda cabe algum texto?
    pub(super) fn has_room(&mut self) -> bool {
        self.room.left()
    }

    /// Conta o texto que vai com um arquivo; `false` quando não cabe mais nada.
    pub(super) fn take(&mut self, bytes: usize) -> bool {
        self.room.take(bytes)
    }

    /// Um JSON de até [`MAX_DATA_BYTES`].
    pub(super) fn json(&mut self, name: &str) -> Option<Value> {
        self.json_up_to(name, MAX_DATA_BYTES)
    }

    fn json_up_to(&mut self, name: &str, max: u64) -> Option<Value> {
        let text = self.text(name, max)?;
        if text.len() <= MAX_LENIENT_BYTES {
            crate::lenient_json::parse(&text).ok().map(|p| p.value)
        } else {
            serde_json::from_str(&text).ok()
        }
    }

    /// Entradas `.json` de `data/<ns>/<pasta>/…`, com o ID (`<ns>:<caminho>`) de cada uma.
    pub(super) fn data(&self, folder: &str) -> Vec<(String, String)> {
        self.names
            .iter()
            .filter_map(|name| {
                let (namespace, rest) = name.strip_prefix("data/")?.split_once('/')?;
                let path = rest
                    .strip_prefix(folder)?
                    .strip_prefix('/')?
                    .strip_suffix(".json")?;
                Some((resource_id(&format!("{namespace}:{path}"))?, name.clone()))
            })
            .collect()
    }
}

fn len(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

/// Uma entrada descompactada.
struct EntryBytes {
    bytes: Vec<u8>,
    /// `false` se passa do limite ou está corrompida: os bytes são só o começo.
    whole: bool,
    /// Passa do limite.
    cut: bool,
}

/// Uma entrada, até pouco mais de `max` bytes (contados depois de descompactar).
fn read_entry<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str, max: u64) -> Option<EntryBytes> {
    let index = zip.index_for_name(name)?;
    let file = zip.by_index(index).ok()?;
    let mut bytes = Vec::new();
    let read = file.take(max.saturating_add(1)).read_to_end(&mut bytes);
    let cut = len(&bytes) > max;
    let whole = read.is_ok() && !cut;
    Some(EntryBytes { bytes, whole, cut })
}

/// Um ID completo e válido (`tin_ore` → `minecraft:tin_ore`), em minúsculas.
pub(super) fn resource_id(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_TEXT {
        return None;
    }
    let (namespace, path) = text.split_once(':').unwrap_or(("minecraft", text));
    let valid = |part: &str, slash: bool| {
        !part.is_empty()
            && !part.contains("..")
            && part.bytes().all(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-') || (slash && b == b'/')
            })
    };
    (valid(namespace, false) && valid(path, true))
        .then(|| format!("{namespace}:{path}").to_ascii_lowercase())
}

/// A pasta de `assets/` com modelo de item, bloco ou idioma.
fn asset_namespace(name: &str) -> Option<&str> {
    let (namespace, rest) = name.strip_prefix("assets/")?.split_once('/')?;
    let content = ["models/item/", "blockstates/", "items/", "lang/"]
        .iter()
        .any(|folder| rest.len() > folder.len() && rest.starts_with(folder));
    content.then_some(namespace)
}

/// As tags de material de `forge` e `c`, com as tags do próprio jar abertas.
fn tags<R: Read + Seek>(jar: &mut JarFiles<'_, R>, prefix: &str) -> Vec<ItemTag> {
    let mut files: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // `tags/items` até a 1.20.6; `tags/item` a partir da 1.21.
    for folder in ["tags/items", "tags/item"] {
        for (id, file) in jar.data(folder) {
            files.entry(id).or_default().push(file);
        }
    }
    let wanted: Vec<String> = files
        .keys()
        .filter(|id| naming::of_tag(id).is_some())
        .cloned()
        .collect();
    let mut read: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut out = Vec::new();
    for id in wanted {
        if !jar.room.left() {
            break;
        }
        let mut items = BTreeSet::new();
        let mut seen = BTreeSet::from([id.clone()]);
        let mut level = vec![id.clone()];
        'levels: for _ in 0..MAX_TAG_DEPTH {
            let mut next = Vec::new();
            for tag in &level {
                // Cada valor conta quando a tag é aberta e a cada vez que outra a cita.
                let opened = !read.contains_key(tag);
                if opened {
                    if !jar.room.left() {
                        break 'levels;
                    }
                    let paths = files.get(tag).map_or(&[][..], Vec::as_slice);
                    read.insert(tag.clone(), open_tag(jar, paths));
                }
                for value in read.get(tag).into_iter().flatten() {
                    if !opened && !jar.take(value.len()) {
                        break 'levels;
                    }
                    match value.strip_prefix('#') {
                        Some(other) => {
                            if seen.insert(other.to_owned()) {
                                next.push(other.to_owned());
                            }
                        }
                        None => {
                            items.insert(value.clone());
                        }
                    }
                }
            }
            if next.is_empty() {
                break;
            }
            level = next;
        }
        if let Some(file) = files.get(&id).and_then(|paths| paths.first())
            && !items.is_empty()
            && jar.take(prefix.len() + file.len())
        {
            out.push(ItemTag {
                file: format!("{prefix}{file}"),
                id,
                items: items.into_iter().collect(),
            });
        }
    }
    out
}

/// Os valores de uma tag, sem repetição, até onde couber. Costuma ser um arquivo só; são mais
/// quando os nomes só diferem na pasta (`tags/item` e `tags/items`) ou nas maiúsculas.
fn open_tag<R: Read + Seek>(jar: &mut JarFiles<'_, R>, paths: &[String]) -> BTreeSet<String> {
    let mut values = BTreeSet::new();
    for path in paths {
        for value in tag_values(jar, path) {
            if values.contains(&value) {
                continue;
            }
            if !jar.take(value.len()) {
                return values;
            }
            values.insert(value);
        }
    }
    values
}

/// Os valores de um arquivo de tag: IDs e, com `#`, outras tags. Uma entrada pode ser o ID ou
/// `{"id": …, "required": false}`.
pub(super) fn tag_values<R: Read + Seek>(jar: &mut JarFiles<'_, R>, file: &str) -> Vec<String> {
    let Some(json) = jar.json(file) else {
        return Vec::new();
    };
    json.get("values")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_str().or_else(|| value.get("id")?.as_str()))
        .filter_map(|value| match value.strip_prefix('#') {
            Some(tag) => Some(format!("#{}", resource_id(tag)?)),
            None => resource_id(value),
        })
        .collect()
}

/// Itens com nome de material, e os `cited` pelas tags e gerações do jar: pelos modelos e estados de bloco e pelo arquivo de idioma em
/// inglês, que todo mod traz.
fn names<R: Read + Seek>(
    jar: &mut JarFiles<'_, R>,
    prefix: &str,
    limits: &Limits,
    cited: &BTreeSet<&str>,
) -> Vec<ItemName> {
    let wanted = |id: &str, path: &str| naming::of_item(path).is_some() || cited.contains(id);
    let mut modern: BTreeMap<(String, NameSource), String> = BTreeMap::new();
    let mut legacy: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut langs = Vec::new();
    // De trás para a frente, o modelo é o primeiro de cada item: é o arquivo que fica.
    for name in jar.names.iter().rev() {
        let Some((namespace, rest)) = name
            .strip_prefix("assets/")
            .and_then(|rest| rest.split_once('/'))
        else {
            continue;
        };
        if namespace == "minecraft" {
            continue;
        }
        if let Some(path) = ["blockstates/", "items/", "models/item/"]
            .iter()
            .find_map(|folder| rest.strip_prefix(folder))
            .and_then(|path| path.strip_suffix(".json"))
        {
            if let Some(id) = resource_id(&format!("{namespace}:{path}"))
                && wanted(&id, path)
                && !insert_new(&mut modern, (id, NameSource::Model), name, prefix, jar.room)
            {
                break;
            }
        } else if rest.eq_ignore_ascii_case("lang/en_us.json")
            || rest.eq_ignore_ascii_case("lang/en_us.lang")
        {
            langs.push((namespace.to_ascii_lowercase(), name.clone()));
        }
    }
    'files: for (namespace, file) in langs.into_iter().rev() {
        if !jar.room.left() {
            break;
        }
        if file.to_ascii_lowercase().ends_with(".json") {
            let Some(Value::Object(keys)) = jar.json_up_to(&file, limits.max_descriptor_bytes)
            else {
                continue;
            };
            for (owner, item) in keys.keys().filter_map(|key| modern_key(key, &namespace)) {
                let id = resource_id(&format!("{owner}:{item}"));
                let Some(id) = id.filter(|id| wanted(id, &item)) else {
                    continue;
                };
                let model = (id, NameSource::Model);
                if owner != namespace && !modern.contains_key(&model) {
                    continue;
                }
                let key = (model.0, NameSource::Lang);
                if !insert_new(&mut modern, key, &file, prefix, jar.room) {
                    break 'files;
                }
            }
        } else if let Some(text) = jar.text(&file, limits.max_descriptor_bytes) {
            for key in text.lines().filter_map(legacy_key) {
                let key = (namespace.clone(), key.to_owned());
                if !insert_new(&mut legacy, key, &file, prefix, jar.room) {
                    break 'files;
                }
            }
        }
    }
    let modern = modern.into_iter().filter_map(|((id, source), file)| {
        Some(ItemName {
            namespace: id.split_once(':')?.0.to_owned(),
            text: id,
            source,
            file: format!("{prefix}{file}"),
        })
    });
    let legacy = legacy
        .into_iter()
        .map(|((namespace, text), file)| ItemName {
            namespace,
            text,
            source: NameSource::LegacyLang,
            file: format!("{prefix}{file}"),
        });
    modern.chain(legacy).collect()
}

/// Guarda um nome e o arquivo dele, se ainda não está na lista; `false` quando não cabe mais nada.
/// O caminho vai com cada nome e pode ser comprido, então conta também.
fn insert_new<K: Ord>(
    names: &mut BTreeMap<K, String>,
    key: K,
    file: &str,
    prefix: &str,
    room: &mut Room,
) -> bool {
    match names.entry(key) {
        Entry::Occupied(_) => true,
        Entry::Vacant(slot) => {
            let fits = room.take(prefix.len() + file.len());
            if fits {
                slot.insert(file.to_owned());
            }
            fits
        }
    }
}

/// `item.mekanism.ingot_tin` → `mekanism` e `ingot_tin`. O jogo troca por pontos as barras do ID
/// (`item.a.parts.tin_dust` é o `a:parts/tin_dust`); um sufixo (`item.mekanism.ingot_tin.desc`) é de
/// outro texto, e o nome que sobra não é de material.
///
/// O espaço de nomes costuma ser o da pasta do arquivo. O Thermal Foundation traz na pasta dele os
/// nomes dos itens `thermal:…`: nesse caso quem chama confere se o jar tem o modelo do item.
fn modern_key<'k>(key: &'k str, folder: &'k str) -> Option<(&'k str, String)> {
    let rest = key
        .strip_prefix("item.")
        .or_else(|| key.strip_prefix("block."))?;
    let own = rest
        .strip_prefix(folder)
        .and_then(|rest| rest.strip_prefix('.'));
    let (namespace, item) = match own {
        Some(item) => (folder, item),
        None => rest.split_once('.')?,
    };
    Some((namespace, item.replace('.', "/")))
}

/// A chave de uma linha de `.lang`, sem o `.name`, se é de um item ou bloco com nome de
/// material.
fn legacy_key(line: &str) -> Option<&str> {
    let (key, _) = line.split_once('=')?;
    let key = key.trim();
    let key = key.strip_suffix(".name")?;
    let item = key.starts_with("item.") || key.starts_with("tile.");
    (item && key.len() <= MAX_TEXT && naming::of_legacy_key(key).is_some()).then_some(key)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    /// Sem isto, um jar com muitos arquivos grandes demais daria trabalho sem limite.
    #[test]
    fn arquivo_recusado_tambem_gasta_o_orcamento() {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file("a.json", zip::write::SimpleFileOptions::default())
            .expect("entrada");
        writer.write_all(&[b' '; 5000]).expect("entrada");
        let mut zip = ZipArchive::new(writer.finish().expect("zip")).expect("zip");
        let mut room = Room {
            bytes: 10_000,
            values: 1,
            partial: false,
        };
        let mut jar = JarFiles {
            names: BTreeSet::new(),
            zip: &mut zip,
            room: &mut room,
        };
        assert_eq!(jar.text("a.json", 4000), None);
        assert_eq!(jar.room.bytes, 10_000 - 4001);
        assert_eq!(jar.text("a.json", 5000).map(|text| text.len()), Some(5000));
        assert_eq!(jar.text("a.json", 5000), None);
        assert_eq!(jar.room.bytes, 0);
    }
}
