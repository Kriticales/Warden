//! Leitura das listas de mods que os loaders e os launchers escrevem. Só valem as seções
//! conhecidas: pilhas, dependências, bibliotecas e texto livre citam jars que não são mods da
//! pasta do jogador.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use super::{ListOrigin, ListedMod, ModList, OPTIFINE, hides_version, is_hidden};
use crate::postcrash::{detect_lines, strip_formatting, text_fixed_regex as fixed_regex};
use crate::{LogLoader, Placeholder};

/// Forge até o 1.12.1: `UCHIJAAAA  id{versão} [Nome] (arquivo.jar)`.
static LEGACY_ROW: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(
        r"^[ULCHIJADE]+[ \t]+(?P<id>[^{\t]+)\{(?P<version>[^}]*)\} \[(?P<name>.*)\] \((?P<file>.+)\)$",
    )
});
/// Forge do 1.13 ao começo do 1.16: `arquivo.jar Nome {id@versão ESTADO}`.
static STATE_ROW: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(
        r"^(?P<file>\S.*?\.jar)\s+(?P<name>.*?)\s*\{(?P<id>[^@{}]+)@(?P<version>[^ {}]*) [A-Z_]+\}",
    )
});
static LOADING: LazyLock<Regex> = LazyLock::new(|| fixed_regex(r"Loading (\d+) mods?:"));
static MODS_LOADED: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r"^FML: .*?(\d+) mods loaded, \d+ mods active"));
static FOUND: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r#"Found mod file (?:"([^"]+\.jar)"|(\S.*?\.jar) of type )"#));
/// O `OptiFine` não entra na tabela de mods do Forge: aparece só na linha `FML:` ou na dele.
static OPTIFINE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(r"^(?:FML: .*Optifine |OptiFine Version: )(?P<file>OptiFine_(?P<version>\S+))")
});

/// O que marca, numa linha `Found mod file`, um jar que não está na pasta `mods`: os embutidos,
/// o próprio jogo e o loader.
const NOT_FROM_MODS_FOLDER: [&str; 9] = [
    "jarinjar",
    "jar-in-jar",
    "parent:",
    "gamelibrary",
    "production client",
    "production server",
    "pathbasedlocator",
    "minecraftlocator",
    "type langprovider",
];

/// Ids que não são mods da pasta: o jogo, o Java e o loader.
const NOT_MODS: [&str; 10] = [
    "minecraft",
    "java",
    "mcp",
    "fml",
    "forge",
    "neoforge",
    "fabricloader",
    "quilt_loader",
    "lowcodefml",
    "javafml",
];

/// Quatro números: a redação os lê como um endereço IP.
static FOUR_NUMBERS: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r"\b\d{1,3}(?:\.\d{1,3}){3}\b"));

/// Uma linha maior que isto não é de lista nenhuma, a não ser a do Fabric Loader até o 0.11, que
/// traz todos os mods.
const MAX_LINE: usize = 16 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    pack_file_hash: Option<PackHash>,
    #[serde(default)]
    cached_files: BTreeMap<String, CachedFile>,
}

#[derive(Deserialize)]
struct PackHash {
    #[serde(rename = "type")]
    kind: String,
    value: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct CachedFile {
    cached_location: Option<String>,
    only_other_side: bool,
    is_optional: bool,
    option_value: Option<bool>,
}

/// O `packwiz.json` que o packwiz-installer grava na pasta do jogo.
fn manifest(text: &str) -> Option<(ModList, Kept)> {
    let data: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let hash = data
        .pack_file_hash
        .filter(|hash| {
            hash.kind.eq_ignore_ascii_case("sha256")
                && hash.value.len() == 64
                && hash.value.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .map(|hash| hash.value);
    let pack_sha256 = hash.as_deref().map(str::to_ascii_lowercase);
    let mut files = Inventory::default();
    for (path, file) in &data.cached_files {
        if file.only_other_side || (file.is_optional && file.option_value == Some(false)) {
            continue;
        }
        let location = file.cached_location.as_deref().unwrap_or(path);
        if location.starts_with("mods/") {
            files.add(&Row {
                file: location,
                ..Row::default()
            });
        }
    }
    if pack_sha256.is_none() && files.mods.is_empty() {
        return None;
    }
    let origin = if files.mods.is_empty() {
        ListOrigin::None
    } else {
        ListOrigin::Installer
    };
    let kept = Kept {
        hash: hash.and_then(|hash| {
            let start = text.find(&hash)?;
            Some(start..start + hash.len())
        }),
        in_manifest: files.numbers.into_values().flatten().collect(),
        ..Kept::default()
    };
    let list = ModList {
        pack_sha256,
        mods: files.mods,
        origin,
        ..ModList::default()
    };
    Some((list, kept))
}

/// O que as listas de um arquivo provam não ser dado pessoal, para a redação não estragar.
#[derive(Debug, Default)]
struct Kept {
    /// Por linha, os números da coluna da versão ou do nome do jar que têm a forma de um IP.
    numbers: HashMap<usize, HashSet<String>>,
    /// Os dos arquivos do `packwiz.json`, que pode ser uma linha só.
    in_manifest: HashSet<String>,
    /// Onde está o hash do `pack.toml` no `packwiz.json`.
    hash: Option<Range<usize>>,
}

/// O que a redação de `text` deve deixar: diz, de um trecho que uma regra quer trocar (a linha e
/// a posição no texto), se ele fica. Uma versão de quatro números (`jei 15.2.0.20`) não é um
/// endereço na coluna da versão, e um nome não está dentro de um hash. Fora daí nada muda.
pub(crate) fn keeps(text: &str) -> impl Fn(usize, Range<usize>, &Placeholder) -> bool {
    let kept = read(text).1;
    move |line, range, placeholder| match placeholder {
        Placeholder::Secret => false,
        Placeholder::Ip => {
            let number = &text[range];
            kept.in_manifest.contains(number)
                || kept
                    .numbers
                    .get(&line)
                    .is_some_and(|numbers| numbers.contains(number))
        }
        _ => kept
            .hash
            .as_ref()
            .is_some_and(|hash| hash.start <= range.start && range.end <= hash.end),
    }
}

/// Uma linha de lista, como o log a escreve (campo vazio: o formato não o traz).
#[derive(Default)]
struct Row<'a> {
    file: &'a str,
    id: &'a str,
    name: &'a str,
    version: &'a str,
    nested: bool,
}

/// Uma lista em montagem, sem repetidos.
#[derive(Default)]
struct Inventory {
    /// O nome (ou o id) de cada um e o lugar dele em `mods`.
    seen: BTreeMap<String, usize>,
    mods: Vec<ListedMod>,
    /// Linhas da lista lidas, com as do jogo e do loader.
    rows: usize,
    /// Quantas o log disse que teria.
    announced: Option<usize>,
    /// A linha do arquivo que está sendo lida.
    line: usize,
    /// Os números de [`Kept`], de todas as listas do arquivo.
    numbers: HashMap<usize, HashSet<String>>,
}

impl Inventory {
    /// Outra lista do mesmo arquivo: vale a última.
    fn restart(&mut self, announced: Option<usize>) {
        *self = Self {
            announced,
            line: self.line,
            numbers: std::mem::take(&mut self.numbers),
            ..Self::default()
        };
    }

    /// Guarda os quatro números de uma versão. Com porta, barra, arroba ou outra palavra, a
    /// coluna não é só uma versão, e o número continua sendo um endereço.
    fn keep_numbers(&mut self, file: &str, version: &str) {
        let version = Some(version)
            .filter(|version| !version.contains(|c: char| c.is_whitespace() || "/\\".contains(c)));
        for cell in [Some(file), version].into_iter().flatten() {
            if cell.contains([':', '@']) {
                continue;
            }
            for found in FOUR_NUMBERS.find_iter(cell) {
                self.numbers
                    .entry(self.line)
                    .or_default()
                    .insert(found.as_str().to_owned());
            }
        }
    }

    fn add(&mut self, row: &Row<'_>) {
        self.rows += 1;
        let file = row.file.rsplit(['/', '\\']).next().unwrap_or_default();
        self.keep_numbers(file, row.version);
        let key = if file.is_empty() { row.id } else { file };
        if key.is_empty()
            || file.len() > 512
            || row.id.len() > 256
            || row.version.len() > 256
            || NOT_MODS.contains(&row.id.to_ascii_lowercase().as_str())
            || file.eq_ignore_ascii_case("minecraft.jar")
        {
            return;
        }
        if let Some(&known) = self.seen.get(&key.to_ascii_lowercase()) {
            // Um jar que também está solto na pasta é do jogador, não só de quem o embute.
            if let Some(known) = self.mods.get_mut(known) {
                known.nested &= row.nested;
            }
            return;
        }
        self.seen.insert(key.to_ascii_lowercase(), self.mods.len());
        let text = |value: &str| (!value.is_empty()).then(|| value.to_owned());
        let hidden = is_hidden(row.version) || hides_version(file);
        self.mods.push(ListedMod {
            filename: text(file),
            id: text(row.id),
            name: text(row.name),
            version: text(row.version).filter(|version| !is_hidden(version)),
            hidden,
            nested: row.nested,
        });
    }

    /// Uma linha da árvore do Fabric: `- id versão`, `|-- id versão`, `- id versão via outro`.
    fn add_fabric(&mut self, line: &str) -> bool {
        let bullet = [("- ", false), ("|-- ", true), ("\\-- ", true)]
            .into_iter()
            .find_map(|(mark, nested)| {
                let start = line.find(mark)?;
                // Antes do sinal, só o desenho da árvore.
                line[..start]
                    .chars()
                    .all(|c| c.is_whitespace() || c == '|')
                    .then(|| (&line[start + mark.len()..], nested))
            });
        let Some((entry, nested)) = bullet else {
            return false;
        };
        let mut words = entry.split_whitespace();
        let Some(id) = words.next() else {
            return false;
        };
        let (id, version) = match id.split_once('@') {
            Some(pair) => pair,
            None => (id, words.next().unwrap_or_default()),
        };
        self.add(&Row {
            id,
            version,
            nested: nested || words.next() == Some("via"),
            ..Row::default()
        });
        true
    }

    fn add_found(&mut self, line: &str) {
        let Some(captures) = FOUND.captures(line) else {
            return;
        };
        let lower = line.to_ascii_lowercase();
        if NOT_FROM_MODS_FOLDER.iter().any(|mark| lower.contains(mark)) {
            return;
        }
        if let Some(file) = captures.get(1).or_else(|| captures.get(2)) {
            self.add(&Row {
                file: file.as_str(),
                ..Row::default()
            });
        }
    }

    fn is_short(&self) -> bool {
        self.announced
            .is_some_and(|announced| self.rows < announced)
    }
}

/// A lista em que a leitura está.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    None,
    /// `Mod List:` do Forge e do NeoForge.
    Modern,
    /// `Loading N mods:` do Fabric.
    Loading,
    /// `Fabric Mods:`, com o recuo dos mods de cima.
    Fabric(Option<usize>),
    /// `Mods:` do Prism e do `MultiMC`.
    Launcher,
}

#[derive(Default)]
struct Lists {
    /// As tabelas do crash report do Forge e do NeoForge.
    tables: Inventory,
    /// A lista de arquivos do launcher.
    launcher: Inventory,
    /// `Found mod file` do latest.log e do debug.log.
    found: Inventory,
    /// As listas do Fabric, só com ids.
    fabric: Inventory,
    optifine: Option<(String, String)>,
}

impl Lists {
    fn all(&mut self) -> [&mut Inventory; 4] {
        [
            &mut self.tables,
            &mut self.launcher,
            &mut self.found,
            &mut self.fabric,
        ]
    }

    /// O começo da lista do Fabric. Até o Fabric Loader 0.11, ela vem toda na mesma linha
    /// (`id@versão, id@versão`).
    fn loading(&mut self, line: &str) -> bool {
        let Some(header) = LOADING.captures(line) else {
            return false;
        };
        self.fabric.restart(header[1].parse().ok());
        let start = header.get(0).map_or(line.len(), |all| all.end());
        for item in line[start..].split(',') {
            if let Some((id, version)) = item.trim().split_once('@') {
                self.fabric.add(&Row {
                    id,
                    version,
                    ..Row::default()
                });
            }
        }
        true
    }

    /// Uma linha que se reconhece sozinha, fora de seção.
    fn standalone(&mut self, line: &str) -> bool {
        if let Some(captures) = OPTIFINE_LINE.captures(line) {
            self.optifine = Some((captures["file"].to_owned(), captures["version"].to_owned()));
        }
        if let Some(captures) = MODS_LOADED.captures(line) {
            self.tables.restart(captures[1].parse().ok());
            return true;
        }
        if let Some(row) = LEGACY_ROW.captures(line) {
            self.tables.add(&Row {
                file: row.name("file").map_or("", |m| m.as_str()),
                id: row.name("id").map_or("", |m| m.as_str()),
                name: row.name("name").map_or("", |m| m.as_str()),
                version: row.name("version").map_or("", |m| m.as_str()),
                nested: false,
            });
            return true;
        }
        // Forge 1.12.2: `| LCHIJA | id | versão | arquivo.jar | assinatura |`.
        if let Some(row) = line.strip_prefix('|') {
            // Com os espaços: há ids com barra (`opencomputers|core`).
            let cells: Vec<&str> = row.split(" | ").map(str::trim).collect();
            if let [state, id, version, file, ..] = cells[..]
                && !state.is_empty()
                && state.chars().all(|c| "ULCHIJADE".contains(c))
            {
                self.tables.add(&Row {
                    file,
                    id,
                    version,
                    ..Row::default()
                });
                return true;
            }
        }
        if line.contains("Found mod file") {
            self.found.add_found(line);
            return true;
        }
        false
    }

    /// Uma linha da tabela do Forge desde o 1.13. `false`: a tabela acabou.
    fn modern(&mut self, raw: &str) -> bool {
        // As colunas têm largura fixa: um nome cortado não perde espaços na leitura.
        let line = raw.trim();
        if let Some(row) = STATE_ROW.captures(line) {
            self.tables.add(&Row {
                file: row.name("file").map_or("", |m| m.as_str()),
                id: row.name("id").map_or("", |m| m.as_str()),
                name: row.name("name").map_or("", |m| m.as_str()),
                version: row.name("version").map_or("", |m| m.as_str()),
                nested: false,
            });
            return true;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let [file, name, id, version, ..] = cells[..] else {
            return false;
        };
        self.tables.add(&Row {
            file,
            id,
            name,
            version,
            nested: false,
        });
        true
    }

    /// Uma linha de `Fabric Mods:`. `false`: a lista acabou.
    fn fabric_crash(&mut self, raw: &str, top: &mut Option<usize>) -> bool {
        let line = raw.trim();
        let Some((id, label)) = line.split_once(": ") else {
            return false;
        };
        let indent = raw.len() - raw.trim_start().len();
        let top = *top.get_or_insert(indent);
        if indent < top || id.contains(' ') {
            return false;
        }
        let (name, version) = label.rsplit_once(' ').unwrap_or(("", label));
        self.fabric.add(&Row {
            id,
            name: name.trim(),
            version,
            nested: indent > top,
            file: "",
        });
        true
    }

    /// Uma linha de `Mods:` do launcher. `false`: a lista acabou.
    fn launcher(&mut self, line: &str) -> bool {
        let Some((mark, name)) = line.split_once(' ') else {
            return false;
        };
        if !mark.starts_with('[') || !mark.ends_with(']') {
            return false;
        }
        // `[✔]` ligado, `[✘]` desligado; pastas têm outro sinal. O launcher tira a extensão.
        if matches!(mark, "[✔]" | "[✔️]" | "[✓]" | "[x]" | "[X]") {
            let name = name.trim();
            self.launcher.add(&Row {
                file: &format!("{}.jar", name.trim_end_matches(".jar")),
                ..Row::default()
            });
        }
        true
    }
}

/// Lê a lista de mods, o Minecraft e o loader de um log, crash report ou `packwiz.json`.
///
/// Sem lista nenhuma, `mods` sai vazio; o diagnóstico do travamento
/// ([`crate::analyze_text`]) não depende dela.
#[must_use]
pub fn extract(text: &str) -> ModList {
    read(text).0
}

fn read(text: &str) -> (ModList, Kept) {
    if text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('{')
        && let Some(read) = manifest(text)
    {
        return read;
    }
    let text = strip_formatting(text.trim_start_matches('\u{feff}'));
    let context = detect_lines(text.lines());
    let mut result = ModList {
        minecraft: context.minecraft,
        loader: context.loader,
        ..ModList::default()
    };
    let mut lists = Lists::default();
    let mut section = Section::None;
    for (number, raw) in text.lines().enumerate() {
        for list in lists.all() {
            list.line = number;
        }
        let line = raw.trim();
        if raw.len() > MAX_LINE {
            section = Section::None;
            if lists.loading(line) {
                section = Section::Loading;
                result.loader.get_or_insert(LogLoader::Fabric);
            }
            continue;
        }
        let goes_on = match &mut section {
            Section::None => false,
            Section::Modern => lists.modern(raw),
            Section::Loading => lists.fabric.add_fabric(line),
            Section::Fabric(top) => lists.fabric_crash(raw, top),
            Section::Launcher => lists.launcher(line),
        };
        if goes_on {
            continue;
        }
        section = match line {
            "Mod List:" => Section::Modern,
            "Fabric Mods:" => Section::Fabric(None),
            "Mods:" => Section::Launcher,
            _ => Section::None,
        };
        if section != Section::None || lists.standalone(line) {
            continue;
        }
        if lists.loading(line) {
            section = Section::Loading;
            result.loader.get_or_insert(LogLoader::Fabric);
        }
    }
    let mut kept = Kept::default();
    for list in lists.all() {
        for (line, numbers) in list.numbers.drain() {
            kept.numbers.entry(line).or_default().extend(numbers);
        }
    }
    // As tabelas do crash report nunca são a última coisa dele.
    let cut = matches!(section, Section::Modern | Section::Fabric(_));
    if result.loader.is_none() && !lists.tables.mods.is_empty() {
        result.loader = Some(LogLoader::Forge);
    }
    let best = [lists.tables, lists.launcher, lists.found, lists.fabric]
        .into_iter()
        .find(|list| !list.mods.is_empty());
    if let Some(mut best) = best {
        result.truncated = cut || best.is_short();
        if let Some((file, version)) = &lists.optifine {
            best.add(&Row {
                file: &format!("{file}.jar"),
                id: OPTIFINE,
                name: "OptiFine",
                version,
                nested: false,
            });
        }
        result.mods = best.mods;
        result.origin = ListOrigin::Game;
    }
    (result, kept)
}
