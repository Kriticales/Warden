//! A leitura de um jar: função pura dos bytes dele e da lista.
//!
//! Nada é extraído nem executado. Toda classe tem o constant pool lido; as instruções, só as das
//! classes em que algo da lista apareceu ou que montam textos a partir de vetores. Os jars
//! embutidos são reconhecidos pelo conteúdo, não só pelo nome ou pela pasta, e as classes também:
//! a JVM aceita `Mod.class/`, que os programas de zip mostram como pasta.

mod class;

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::ops::Range;

use warden_jarmeta::index::sha256_hex;
use warden_packwiz::hash::{HashFormat, curseforge_fingerprint, hash_bytes};
use zip::ZipArchive;

use crate::Error;
use crate::model::{Finding, IssueKind, JarHashes, JarReport, ScanIssue};
use crate::rules::SignatureList;

/// Maior classe aceita. A JVM não chega perto: um método tem no máximo 64 KiB.
const MAX_CLASS_BYTES: u64 = 16 * 1024 * 1024;
/// Quantas vezes a mesma regra aparece no resultado de um jar; as demais só são contadas.
const MAX_PER_RULE: u32 = 20;
/// Quantos problemas de leitura entram no resultado de um jar.
const MAX_ISSUES: usize = 50;
/// Tamanho de um trecho mostrado, em bytes.
const EXCERPT: usize = 160;

/// Limites da leitura de um jar, com os embutidos (ARCHITECTURE §21.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanLimits {
    /// Tamanho do arquivo no disco.
    pub max_file_bytes: u64,
    /// Soma do que é descompactado: classes e jars embutidos.
    pub max_unpacked_bytes: u64,
    /// Quantas classes e jars embutidos são lidos.
    pub max_entries: usize,
    /// Profundidade dos jars embutidos (o de cima é 0).
    pub max_depth: usize,
}

impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 1024 * 1024 * 1024,
            max_unpacked_bytes: 512 * 1024 * 1024,
            max_entries: 50_000,
            max_depth: 3,
        }
    }
}

/// Procura num jar, e nos embutidos nele, tudo o que está na lista.
///
/// # Errors
///
/// [`Error::InvalidArchive`] se os bytes não são um zip.
pub fn scan_jar_bytes(
    bytes: &[u8],
    list: &SignatureList,
    limits: &ScanLimits,
) -> Result<JarReport, Error> {
    let hashes = JarHashes {
        sha1: hash_bytes(HashFormat::Sha1, bytes),
        sha256: sha256_hex(bytes),
        sha512: hash_bytes(HashFormat::Sha512, bytes),
        curseforge: curseforge_fingerprint(bytes),
    };
    let mut scanner = Scanner {
        list,
        max_depth: limits.max_depth,
        bytes_left: limits.max_unpacked_bytes,
        entries_left: limits.max_entries,
        stopped: false,
        findings: Vec::new(),
        per_rule: HashMap::new(),
        omitted: 0,
        issues: Vec::new(),
    };
    scanner.file_hashes([&hashes.sha256, &hashes.sha1], None);
    scanner
        .archive(bytes, None, 0)
        .map_err(|detail| Error::InvalidArchive { detail })?;
    let mut findings = scanner.findings;
    findings.sort_by_key(|finding| finding.level);
    Ok(JarReport {
        list_version: list.version().to_owned(),
        hashes,
        findings,
        omitted: scanner.omitted,
        issues: scanner.issues,
    })
}

/// O que fazer com um arquivo do jar.
enum Kind {
    Class,
    Jar,
    /// Recurso comum: não é aberto.
    Resource,
    /// Nome que não diz o que é: decide-se pelos primeiros bytes.
    Unknown,
}

impl Kind {
    fn of(name: &str) -> Self {
        /// Quase todos os arquivos de um mod que não são classes. Abrir milhares de texturas só
        /// para olhar 8 bytes custaria mais que o resto da leitura.
        const RESOURCES: [&str; 20] = [
            "png",
            "json",
            "ogg",
            "mcmeta",
            "lang",
            "nbt",
            "txt",
            "md",
            "toml",
            "cfg",
            "obj",
            "mtl",
            "fsh",
            "vsh",
            "glsl",
            "xml",
            "html",
            "properties",
            "java",
            "kotlin_module",
        ];
        // `Mod.class/` é uma classe para a JVM.
        let file = name.trim_end_matches('/');
        let extension = file
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase());
        match extension.as_deref() {
            Some("class") => Self::Class,
            Some("jar") => Self::Jar,
            Some(ext) if RESOURCES.contains(&ext) => Self::Resource,
            _ => Self::Unknown,
        }
    }

    fn sniff(start: &[u8]) -> Self {
        match start {
            // Um programa universal do macOS começa igual; depois vem quantas arquiteturas tem, um
            // número menor que a versão de qualquer classe (45).
            [0xCA, 0xFE, 0xBA, 0xBE, _, _, high, low] if [*high, *low] >= [0, 45] => Self::Class,
            [b'P', b'K', 3, 4, ..] => Self::Jar,
            _ => Self::Resource,
        }
    }
}

struct Scanner<'a> {
    list: &'a SignatureList,
    max_depth: usize,
    bytes_left: u64,
    entries_left: usize,
    /// Um limite foi atingido: nada mais é lido.
    stopped: bool,
    findings: Vec<Finding>,
    per_rule: HashMap<usize, u32>,
    omitted: u32,
    issues: Vec<ScanIssue>,
}

impl Scanner<'_> {
    /// Lê um jar. `Err`: não é um zip.
    fn archive(&mut self, bytes: &[u8], jar: Option<&str>, depth: usize) -> Result<(), String> {
        let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        self.paths(&zip, jar);
        let mut buffer = Vec::new();
        for index in 0..zip.len() {
            if self.stopped {
                break;
            }
            let (name, kind) = match read_entry(&mut zip, index, self.bytes_left, &mut buffer) {
                Ok(Entry { name, kind }) => (name, kind),
                Err(Unread { name, too_large }) => {
                    let kind = if too_large {
                        self.stopped = true;
                        IssueKind::SizeLimit
                    } else {
                        IssueKind::UnreadableFile
                    };
                    self.issue(kind, jar, name);
                    continue;
                }
            };
            if matches!(kind, Kind::Resource | Kind::Unknown) {
                continue;
            }
            let Some(left) = self.entries_left.checked_sub(1) else {
                self.stopped = true;
                self.issue(IssueKind::EntryLimit, jar, Some(name));
                break;
            };
            self.entries_left = left;
            self.bytes_left = self
                .bytes_left
                .saturating_sub(u64::try_from(buffer.len()).unwrap_or(u64::MAX));
            if matches!(kind, Kind::Class) {
                self.class(&buffer, &name, jar);
            } else {
                self.nested(&buffer, &name, jar, depth + 1);
            }
        }
        Ok(())
    }

    fn nested(&mut self, bytes: &[u8], name: &str, parent: Option<&str>, depth: usize) {
        if depth > self.max_depth {
            self.issue(IssueKind::TooDeep, parent, Some(name.to_owned()));
            return;
        }
        let path = parent.map_or_else(|| name.to_owned(), |parent| format!("{parent}!/{name}"));
        let sha256 = sha256_hex(bytes);
        self.file_hashes([&sha256, &hash_bytes(HashFormat::Sha1, bytes)], Some(&path));
        if self.archive(bytes, Some(&path), depth).is_err() {
            self.issue(IssueKind::UnreadableJar, parent, Some(name.to_owned()));
        }
    }

    fn class(&mut self, bytes: &[u8], file: &str, jar: Option<&str>) {
        if !self.list.class_hashes.is_empty() {
            let hash = sha256_hex(bytes);
            if let Some(rule) = self.list.class_hashes.get(&hash) {
                let class = file.trim_end_matches('/').trim_end_matches(".class");
                let class = Some(class.replace('/', "."));
                self.finding(*rule, jar, class, None, (hash, false));
            }
        }
        let scan = class::scan(bytes, self.list);
        for seen in scan.found {
            let class = Some(seen.class.unwrap_or_else(|| file.to_owned()));
            self.finding(
                seen.rule,
                jar,
                class,
                seen.method,
                (seen.excerpt, seen.hidden),
            );
        }
        if !scan.complete {
            self.issue(IssueKind::UnreadableClass, jar, Some(file.to_owned()));
        }
    }

    /// Regras por caminho: valem para o jar inteiro, então a evidência é o primeiro arquivo.
    fn paths(&mut self, zip: &ZipArchive<Cursor<&[u8]>>, jar: Option<&str>) {
        let mut seen: HashMap<usize, HashMap<usize, String>> = HashMap::new();
        for name in zip.file_names().flatten() {
            for (target, _) in self.list.paths.matches(name.as_bytes(), false) {
                seen.entry(target.rule)
                    .or_default()
                    .entry(target.condition)
                    .or_insert_with(|| name.clone().into_owned());
            }
        }
        for (index, rule) in self.list.rules().iter().enumerate() {
            let Some(conditions) = seen.get(&index) else {
                continue;
            };
            if conditions.len() == rule.paths.len()
                && let Some(first) = conditions.get(&0)
            {
                let excerpt = excerpt(first.as_bytes(), &(0..0));
                self.finding(index, jar, Some(excerpt.clone()), None, (excerpt, false));
            }
        }
    }

    fn file_hashes(&mut self, hashes: [&String; 2], jar: Option<&str>) {
        for hash in hashes {
            if let Some(rule) = self.list.file_hashes.get(hash) {
                self.finding(*rule, jar, None, None, (hash.clone(), false));
            }
        }
    }

    fn finding(
        &mut self,
        rule: usize,
        jar: Option<&str>,
        class: Option<String>,
        method: Option<String>,
        (excerpt, hidden): (String, bool),
    ) {
        let Some(found) = self.list.rules().get(rule) else {
            return;
        };
        let count = self.per_rule.entry(rule).or_default();
        *count += 1;
        if *count > MAX_PER_RULE {
            self.omitted += 1;
            return;
        }
        self.findings.push(Finding {
            rule: found.id.clone(),
            level: found.level,
            nested_jar: jar.map(str::to_owned),
            class,
            method,
            excerpt,
            hidden,
        });
    }

    fn issue(&mut self, kind: IssueKind, jar: Option<&str>, file: Option<String>) {
        // Os limites param a leitura: entram mesmo depois de muitos problemas menores.
        let limit = matches!(kind, IssueKind::SizeLimit | IssueKind::EntryLimit);
        if limit || self.issues.len() < MAX_ISSUES {
            self.issues.push(ScanIssue {
                kind,
                nested_jar: jar.map(str::to_owned),
                file,
            });
        }
    }
}

struct Entry {
    name: String,
    kind: Kind,
}

struct Unread {
    name: Option<String>,
    /// Não coube no que falta do limite.
    too_large: bool,
}

/// Lê um arquivo do jar para `buffer`, se for classe ou jar.
fn read_entry(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    index: usize,
    bytes_left: u64,
    buffer: &mut Vec<u8>,
) -> Result<Entry, Unread> {
    let unread = |name: Option<&String>| Unread {
        name: name.cloned(),
        too_large: false,
    };
    buffer.clear();
    let mut file = zip.by_index(index).map_err(|_| unread(None))?;
    let name = file.name().map_err(|_| unread(None))?.into_owned();
    let mut kind = Kind::of(&name);
    if matches!(kind, Kind::Resource) {
        return Ok(Entry { name, kind });
    }
    if matches!(kind, Kind::Unknown) {
        file.by_ref()
            .take(8)
            .read_to_end(buffer)
            .map_err(|_| unread(Some(&name)))?;
        kind = Kind::sniff(buffer);
        if matches!(kind, Kind::Resource) {
            return Ok(Entry { name, kind });
        }
    }
    // O tamanho que o zip declara não é confiável: conta-se o que sai de verdade.
    let limit = if matches!(kind, Kind::Class) {
        bytes_left.min(MAX_CLASS_BYTES)
    } else {
        bytes_left
    };
    file.take(limit.saturating_add(1))
        .read_to_end(buffer)
        .map_err(|_| unread(Some(&name)))?;
    let size = u64::try_from(buffer.len()).unwrap_or(u64::MAX);
    if size > limit {
        return Err(Unread {
            name: Some(name),
            too_large: size > bytes_left,
        });
    }
    // Uma pasta chamada `x.class/` não tem conteúdo.
    if buffer.is_empty() && name.ends_with('/') {
        kind = Kind::Resource;
    }
    Ok(Entry { name, kind })
}

/// Um pedaço de `text` em volta de `at`, em uma linha, sem caracteres de controle.
fn excerpt(text: &[u8], at: &Range<usize>) -> String {
    let start = if text.len() <= EXCERPT {
        0
    } else {
        // O que casou fica perto do começo do trecho.
        at.start.saturating_sub(EXCERPT / 4)
    };
    let end = text.len().min(start + EXCERPT);
    let piece = String::from_utf8_lossy(text.get(start..end).unwrap_or_default());
    let mut out: String = if start > 0 { "…" } else { "" }.to_owned();
    out.extend(
        piece
            .trim_matches(char::REPLACEMENT_CHARACTER)
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c }),
    );
    if end < text.len() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trecho_mostra_o_que_casou_em_uma_linha() {
        assert_eq!(excerpt(b"curto\nem duas", &(0..5)), "curto em duas");
        let long = format!("{}ALVO{}", "á".repeat(300), "b".repeat(300));
        let at = long.find("ALVO").expect("alvo");
        let cut = excerpt(long.as_bytes(), &(at..at + 4));
        assert!(cut.contains("áALVOb"), "{cut}");
        assert!(cut.starts_with("…á") && cut.ends_with("b…"), "{cut}");
        assert!(cut.len() < EXCERPT + 10);
    }

    #[test]
    fn tipo_pelo_nome_e_pelo_conteudo() {
        assert!(matches!(Kind::of("a/Mod.class"), Kind::Class));
        assert!(matches!(Kind::of("a/Mod.class/"), Kind::Class));
        assert!(matches!(Kind::of("META-INF/jars/x.JAR"), Kind::Jar));
        assert!(matches!(Kind::of("assets/a.png"), Kind::Resource));
        assert!(matches!(Kind::of("a.b/dados"), Kind::Unknown));
        assert!(matches!(Kind::sniff(b"PK\x03\x04"), Kind::Jar));
        assert!(matches!(Kind::sniff(b"PK"), Kind::Resource));
        let magic = |version| [0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, version];
        assert!(matches!(Kind::sniff(&magic(52)), Kind::Class));
        assert!(matches!(Kind::sniff(&magic(2)), Kind::Resource), "Mach-O");
    }
}
