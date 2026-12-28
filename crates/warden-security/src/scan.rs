//! A leitura de um jar: só depende dos bytes dele e da lista.
//!
//! Nada é extraído nem executado, e o jar é lido como o Java o lê ([`crate::archive`]). Todo arquivo
//! é olhado: jars embutidos e classes são reconhecidos pelo conteúdo, com qualquer nome.
//! Toda classe tem o constant pool lido; as instruções, só as das classes em que algo da lista
//! apareceu ou que montam textos a partir de vetores.
//!
//! Tudo o que se lê é descontado de um orçamento do jar ([`ScanLimits`]), dê certo ou não.

mod class;

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Mutex;

use warden_core::CancellationToken;
use warden_jarmeta::index::sha256_hex;
use warden_packwiz::hash::{HashFormat, curseforge_fingerprint, hash_bytes};

use crate::Error;
use crate::archive::{Archive, Data, Entry, has_end};
use crate::budget::{Budget, Stop, Turn};
use crate::coverage::{Coverage, Place, Span};
use crate::inflate::{Inflater, Trouble};
use crate::model::{Finding, IssueKind, JarHashes, JarReport, Reading, ScanIssue};
use crate::rules::SignatureList;

/// Quantas vezes a mesma regra aparece no resultado de um jar; as demais só são contadas.
const MAX_PER_RULE: u32 = 20;
/// Quantos problemas de leitura entram no resultado de um jar; os demais só são contados.
const MAX_ISSUES: usize = 50;
/// Tamanho de um trecho mostrado, em bytes.
const EXCERPT: usize = 160;
/// Tamanho de um caminho no resultado, em bytes. Um nome dentro de um zip pode ter 64 KB.
const MAX_PATH: usize = 1024;
/// O que custa abrir um arquivo do jar, em bytes olhados.
const WORK_PER_ENTRY: usize = 2 * 1024;
/// O que custa conferir uma marca de arquivo.
const WORK_PER_HEADER: usize = 64;
/// O que custa guardar um cabeçalho que o diretório não mostra. É bem mais que conferi-lo, para a lista
/// deles não tomar a memória.
const WORK_PER_UNLISTED: usize = 512;
/// Maior área de descompactação guardada para o arquivo seguinte.
const KEPT_BUFFER: usize = 4 * 1024 * 1024;

/// Limites da leitura de um jar, com os embutidos (ARCHITECTURE §21.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanLimits {
    /// Tamanho do arquivo no disco.
    pub max_file_bytes: u64,
    /// Soma do que é descompactado e guardado, inclusive o que não serviu para nada. Os recursos são
    /// olhados sem serem guardados.
    pub max_unpacked_bytes: u64,
    /// Quantas classes e jars embutidos são lidos.
    pub max_entries: usize,
    /// Profundidade dos jars embutidos (o de cima é 0).
    pub max_depth: usize,
    /// Trabalho que qualquer jar pode gastar, mais ou menos em bytes olhados: é o que limita o tempo.
    pub base_work: u64,
    /// Trabalho a mais por byte do arquivo: um mod grande precisa, e um jar feito para travar a leitura
    /// costuma ser pequeno.
    pub work_per_byte: u64,
    /// Trabalho total, de qualquer tamanho que o jar seja.
    pub max_work: u64,
}

impl ScanLimits {
    /// Quanto trabalho um jar de `bytes` pode gastar.
    pub(crate) fn work_for(&self, bytes: usize) -> u64 {
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        let more = bytes.saturating_mul(self.work_per_byte);
        self.base_work.saturating_add(more).min(self.max_work)
    }
}

impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 1024 * 1024 * 1024,
            max_unpacked_bytes: 512 * 1024 * 1024,
            max_entries: 100_000,
            max_depth: 3,
            base_work: 512 * 1024 * 1024,
            work_per_byte: 40,
            max_work: 4 * 1024 * 1024 * 1024,
        }
    }
}

/// Procura num jar, e nos embutidos nele, tudo o que está na lista.
///
/// # Errors
///
/// [`Error::InvalidArchive`] se os bytes não são um jar que o Java abriria; [`Error::Cancelled`] se
/// `cancel` foi acionado no meio. **Um erro nunca quer dizer que o jar está limpo:** ele não foi
/// conferido, e quem chama tem de dizer isso, como em [`crate::Outcome::NotFullyRead`].
pub fn scan_jar_bytes(
    bytes: &[u8],
    list: &SignatureList,
    limits: &ScanLimits,
    cancel: &CancellationToken,
) -> Result<JarReport, Error> {
    let heavy = Mutex::new(());
    scan_in_turn(bytes, list, limits, cancel, Turn::new(&heavy))
}

/// Como [`scan_jar_bytes`], quando há outras leituras ao mesmo tempo.
pub(crate) fn scan_in_turn(
    bytes: &[u8],
    list: &SignatureList,
    limits: &ScanLimits,
    cancel: &CancellationToken,
    turn: Turn<'_>,
) -> Result<JarReport, Error> {
    let archive = Archive::open(bytes).map_err(|detail| Error::InvalidArchive {
        detail: detail.to_owned(),
    })?;
    let hashes = JarHashes {
        sha1: hash_bytes(HashFormat::Sha1, bytes),
        sha256: sha256_hex(bytes),
        sha512: hash_bytes(HashFormat::Sha512, bytes),
        curseforge: curseforge_fingerprint(bytes),
    };
    let mut scanner = Scanner {
        list,
        max_depth: limits.max_depth,
        budget: Budget::new(limits, bytes.len(), cancel, turn),
        inflater: Inflater::new(),
        findings: Vec::new(),
        per_rule: HashMap::new(),
        omitted: 0,
        issues: Vec::new(),
        more_issues: 0,
    };
    scanner.file_hashes([&hashes.sha256, &hashes.sha1], None);
    if scanner.archive(&archive, None, 0) == Err(Stop::Cancelled) {
        return Err(Error::Cancelled);
    }
    let mut findings = scanner.findings;
    findings.sort_by_key(|finding| finding.level);
    Ok(JarReport::new(
        list.version().to_owned(),
        hashes,
        Reading::new(scanner.issues, scanner.more_issues),
        findings,
        scanner.omitted,
    ))
}

/// O que fazer com um arquivo do jar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Class,
    Jar,
    /// Só interessa se esconder um zip.
    Resource,
}

impl Kind {
    /// O conteúdo decide. O nome vale quando ele não diz nada: uma classe ou um jar estragado tem
    /// de virar aviso, e um jar pode ter outra coisa antes do zip.
    fn of(name: &str, start: &[u8]) -> Self {
        // `Mod.class/` é uma classe para a JVM, e os programas de zip a mostram como pasta.
        let file = name.trim_end_matches('/');
        let extension = file.rsplit_once('.').map_or("", |(_, extension)| extension);
        let named = |wanted: &str| extension.eq_ignore_ascii_case(wanted);
        match start {
            [b'P', b'K', 3, 4, ..] => Self::Jar,
            _ if named("jar") => Self::Jar,
            // Um programa universal do macOS começa igual; depois vem quantas arquiteturas tem, um
            // número menor que a versão de qualquer classe (45).
            [0xCA, 0xFE, 0xBA, 0xBE, _, _, high, low] if [*high, *low] >= [0, 45] => Self::Class,
            // Uma pasta chamada `x.class/` não tem conteúdo.
            [] if name.ends_with('/') => Self::Resource,
            _ if named("class") => Self::Class,
            _ => Self::Resource,
        }
    }
}

/// O que se soube de um arquivo ao descompactá-lo.
struct Unpacked {
    kind: Kind,
    /// Como em [`crate::inflate::Content`].
    exact: bool,
    cut: bool,
    trouble: Option<Trouble>,
}

struct Scanner<'a> {
    list: &'a SignatureList,
    max_depth: usize,
    budget: Budget<'a>,
    inflater: Inflater,
    findings: Vec<Finding>,
    per_rule: HashMap<usize, u32>,
    omitted: u32,
    issues: Vec<ScanIssue>,
    more_issues: u32,
}

impl Scanner<'_> {
    /// Lê um jar. `Err`: nada mais deve ser lido.
    fn archive(
        &mut self,
        archive: &Archive<'_>,
        jar: Option<&str>,
        depth: usize,
    ) -> Result<(), Stop> {
        // Um aviso por jar. Sem diretório nenhum, já saiu outro.
        let mut warned = archive.directories() != 1;
        if archive.directories() > 1 {
            self.issue(IssueKind::AmbiguousArchive, jar, None);
        } else if let Some(file) = archive.disputed() {
            self.issue(IssueKind::AmbiguousArchive, jar, Some(&file));
            warned = true;
        }
        let result = self.paths(archive.entries(), jar);
        result.map_err(|stop| self.stop(stop, jar, None))?;
        let mut spans = Vec::new();
        self.files(archive, archive.entries(), jar, depth, &mut spans)?;
        self.shifted(archive, jar, depth, &mut warned)?;

        // O que só aparece para quem lê o jar em sequência.
        let mut coverage = Coverage::new(spans);
        let mut unlisted = Vec::new();
        let mut hidden = None;
        let held = self.budget.held();
        let result = self.budget.work(archive.size());
        result.map_err(|stop| self.stop(stop, jar, None))?;
        for at in archive.header_marks() {
            // O nome e o campo extra são percorridos, e os de vários cabeçalhos podem ser os mesmos.
            let result = (self.budget).work(WORK_PER_HEADER + archive.header_size(at));
            result.map_err(|stop| self.stop(stop, jar, None))?;
            let Some(header) = archive.header(at) else {
                continue;
            };
            let place = coverage.place(&header);
            if place == Place::Hidden {
                hidden = hidden.or(Some(header));
            }
            if place != Place::Listed {
                let result = self.budget.work(WORK_PER_UNLISTED);
                result.map_err(|stop| self.stop(stop, jar, None))?;
                self.budget.hold(size_of::<Entry<'_>>());
                unlisted.push(header);
            }
        }
        let Some(hidden) = hidden else {
            self.budget.release_to(held);
            return Ok(());
        };
        if !warned {
            self.issue(IssueKind::AmbiguousArchive, jar, Some(&hidden.name()));
        }
        let result = self.paths(unlisted.iter().copied(), jar);
        result.map_err(|stop| self.stop(stop, jar, None))?;
        self.files(archive, unlisted.into_iter(), jar, depth, &mut Vec::new())?;
        self.budget.release_to(held);
        Ok(())
    }

    /// Lê arquivos do jar, e põe em `spans` o pedaço dele que cada um ocupa.
    fn files<'b>(
        &mut self,
        archive: &Archive<'b>,
        entries: impl Iterator<Item = Entry<'b>>,
        jar: Option<&str>,
        depth: usize,
        spans: &mut Vec<Span<'b>>,
    ) -> Result<(), Stop> {
        let mut buffer = Vec::new();
        for entry in entries {
            let held = self.budget.held();
            let span = self
                .entry(archive, &entry, jar, depth, &mut buffer)
                .map_err(|stop| self.stop(stop, jar, Some(&entry.name())))?;
            if buffer.capacity() > KEPT_BUFFER {
                buffer = Vec::new();
            }
            self.budget.release_to(held);
            self.budget.hold(size_of::<Span<'_>>());
            spans.extend(span);
        }
        Ok(())
    }

    /// Lê um arquivo do jar. Devolve o pedaço do jar que ele ocupa.
    fn entry<'b>(
        &mut self,
        archive: &Archive<'b>,
        entry: &Entry<'b>,
        jar: Option<&str>,
        depth: usize,
        buffer: &mut Vec<u8>,
    ) -> Result<Option<Span<'b>>, Stop> {
        self.budget.work(WORK_PER_ENTRY + entry.name.len())?;
        let name = entry.name();
        let Some(data) = archive.data(entry) else {
            self.issue(IssueKind::UnreadableFile, jar, Some(&name));
            return Ok(None);
        };
        let content = self.content(data, entry, true, jar, depth, buffer)?;
        if content.trouble == Some(Trouble::Broken) || !data.marked {
            self.issue(IssueKind::UnreadableFile, jar, Some(&name));
        }
        match content.trouble {
            Some(Trouble::Stop(stop)) => Err(stop),
            // Quem lê em sequência não para onde o diretório diz: para ele, este arquivo é outro.
            _ if content.cut => Ok(None),
            _ => Ok(Some(Span::new(*entry, &data, content.exact))),
        }
    }

    /// Descompacta um arquivo e, se for uma classe ou um jar, lê o que saiu.
    fn content(
        &mut self,
        data: Data<'_>,
        entry: &Entry<'_>,
        trust_name: bool,
        jar: Option<&str>,
        depth: usize,
        buffer: &mut Vec<u8>,
    ) -> Result<Unpacked, Stop> {
        let name = entry.name();
        let mut kind = Kind::Resource;
        let mut choose = |start: &[u8]| {
            kind = Kind::of(if trust_name { &name } else { "" }, start);
            kind != Kind::Resource
        };
        let mut content =
            self.inflater
                .read(data, entry.method, &mut self.budget, buffer, &mut choose);
        if content.may_hide_zip {
            // Um zip com outra coisa antes, ou só um arquivo com a mesma marca.
            content = self
                .inflater
                .read(data, entry.method, &mut self.budget, buffer, &mut |_| true);
            if Archive::open(content.bytes).is_ok() {
                kind = Kind::Jar;
            }
        }
        let unreadable = content.trouble == Some(Trouble::Broken) || !data.marked;
        // O que saiu é lido mesmo que falte o resto. Se não saiu nada, o defeito diz tudo.
        if !(content.bytes.is_empty() && unreadable) {
            match kind {
                Kind::Class => {
                    self.budget.entry()?;
                    self.class(content.bytes, &name, jar)?;
                    // Um zip pode vir depois de uma classe, ou dentro de um pedaço dela que a JVM ignora.
                    self.budget.work(content.bytes.len())?;
                    if has_end(content.bytes) && Archive::open(content.bytes).is_ok() {
                        self.budget.entry()?;
                        self.nested(content.bytes, &name, jar, depth + 1)?;
                    }
                }
                Kind::Jar if content.trouble.is_none() => {
                    self.budget.entry()?;
                    self.nested(content.bytes, &name, jar, depth + 1)?;
                }
                Kind::Jar | Kind::Resource => {}
            }
        }
        Ok(Unpacked {
            kind,
            exact: content.exact,
            cut: content.cut,
            trouble: content.trouble,
        })
    }

    /// Lê o que só o `zipfs` do Java 8 acha, num jar com outra coisa antes ([`Archive::shifted`]).
    ///
    /// Num jar comum, o que há nesses lugares é um pedaço qualquer dos arquivos: só vira aviso se for
    /// uma classe ou um jar, e só o conteúdo diz isso.
    fn shifted(
        &mut self,
        archive: &Archive<'_>,
        jar: Option<&str>,
        depth: usize,
        warned: &mut bool,
    ) -> Result<(), Stop> {
        let mut buffer = Vec::new();
        for (entry, data) in archive.shifted() {
            let name = entry.name();
            let held = self.budget.held();
            let result = self.budget.work(WORK_PER_ENTRY + entry.name.len());
            result.map_err(|stop| self.stop(stop, jar, Some(&name)))?;
            let content = self
                .content(data, &entry, false, jar, depth, &mut buffer)
                .map_err(|stop| self.stop(stop, jar, Some(&name)))?;
            if let Some(Trouble::Stop(stop)) = content.trouble {
                return Err(self.stop(stop, jar, Some(&name)));
            }
            if content.kind != Kind::Resource && !*warned {
                self.issue(IssueKind::AmbiguousArchive, jar, Some(&name));
                *warned = true;
            }
            self.budget.release_to(held);
        }
        Ok(())
    }

    fn nested(
        &mut self,
        bytes: &[u8],
        name: &str,
        parent: Option<&str>,
        depth: usize,
    ) -> Result<(), Stop> {
        if depth > self.max_depth {
            self.issue(IssueKind::TooDeep, parent, Some(name));
            return Ok(());
        }
        // Os dois hashes.
        self.budget.work(bytes.len() * 2)?;
        let path = parent.map_or_else(|| name.to_owned(), |parent| format!("{parent}!/{name}"));
        let path = shortened(&path);
        let sha256 = sha256_hex(bytes);
        self.file_hashes([&sha256, &hash_bytes(HashFormat::Sha1, bytes)], Some(&path));
        let archive = Archive::open(bytes).unwrap_or_else(|_| {
            self.issue(IssueKind::UnreadableJar, parent, Some(name));
            Archive::without_directory(bytes)
        });
        self.archive(&archive, Some(&path), depth)
    }

    fn class(&mut self, bytes: &[u8], file: &str, jar: Option<&str>) -> Result<(), Stop> {
        if !self.list.class_hashes.is_empty() {
            self.budget.work(bytes.len())?;
            let hash = sha256_hex(bytes);
            if let Some(rule) = self.list.class_hashes.get(&hash) {
                let class = file.trim_end_matches('/').trim_end_matches(".class");
                let class = Some(shortened(class).replace('/', "."));
                self.finding(*rule, jar, class, None, (hash, false));
            }
        }
        let scan = class::scan(bytes, self.list, &mut self.budget);
        for seen in scan.found {
            let class = Some(seen.class.unwrap_or_else(|| shortened(file)));
            self.finding(
                seen.rule,
                jar,
                class,
                seen.method,
                (seen.excerpt, seen.hidden),
            );
        }
        if !scan.complete {
            self.issue(IssueKind::UnreadableClass, jar, Some(file));
        }
        scan.stopped.map_or(Ok(()), Err)
    }

    /// Regras por caminho: valem para o jar inteiro, então a evidência é o primeiro arquivo.
    fn paths<'b>(
        &mut self,
        entries: impl Iterator<Item = Entry<'b>>,
        jar: Option<&str>,
    ) -> Result<(), Stop> {
        let mut seen: HashMap<usize, HashMap<usize, String>> = HashMap::new();
        for entry in entries {
            // Uma vez para o nome como está, e outra para o que um leitor faz dele.
            self.budget.work(entry.name.len() * 2)?;
            let names = [Some(Cow::Borrowed(entry.name)), usual_name(entry.name)];
            for name in names.into_iter().flatten() {
                for (target, _) in self.list.paths.matches(&name, false) {
                    seen.entry(target.rule)
                        .or_default()
                        .entry(target.condition)
                        .or_insert_with(|| excerpt(entry.name, &(0..0)));
                }
            }
        }
        for (index, rule) in self.list.rules().iter().enumerate() {
            let Some(conditions) = seen.get(&index) else {
                continue;
            };
            if conditions.len() == rule.paths.len()
                && let Some(first) = conditions.get(&0)
            {
                self.finding(
                    index,
                    jar,
                    Some(first.clone()),
                    None,
                    (first.clone(), false),
                );
            }
        }
        Ok(())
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

    /// Põe no relatório o limite que parou a leitura, com o lugar em que foi.
    fn stop(&mut self, stop: Stop, jar: Option<&str>, file: Option<&str>) -> Stop {
        let Stop::Limit(kind) = stop else {
            return stop;
        };
        self.push_issue(kind, jar, file);
        Stop::Reported
    }

    fn issue(&mut self, kind: IssueKind, jar: Option<&str>, file: Option<&str>) {
        if self.issues.len() < MAX_ISSUES {
            self.push_issue(kind, jar, file);
        } else {
            self.more_issues += 1;
        }
    }

    fn push_issue(&mut self, kind: IssueKind, jar: Option<&str>, file: Option<&str>) {
        self.issues.push(ScanIssue {
            kind,
            nested_jar: jar.map(str::to_owned),
            file: file.map(shortened),
        });
    }
}

/// O nome como o `zipfs` e as versões por Java de um jar (`META-INF/versions/9/…`) o mostram ao
/// carregador, se for outro: sem barra no começo nem repetida, e sem a pasta da versão.
fn usual_name(name: &[u8]) -> Option<Cow<'_, [u8]>> {
    let doubled = name.starts_with(b"/") || name.windows(2).any(|pair| pair == b"//");
    let mut usual = Cow::Borrowed(name);
    if doubled {
        let parts = name.split(|byte| *byte == b'/');
        let parts: Vec<&[u8]> = parts.filter(|part| !part.is_empty()).collect();
        usual = Cow::Owned(parts.join(&b'/'));
    }
    let versioned = usual.strip_prefix(b"META-INF/versions/".as_slice());
    if let Some(rest) = versioned {
        let slash = rest.iter().position(|byte| *byte == b'/')?;
        return Some(Cow::Owned(rest.get(slash + 1..)?.to_vec()));
    }
    doubled.then_some(usual)
}

/// O caminho em uma linha, cortado no começo se for longo demais: o fim diz qual é o arquivo.
fn shortened(path: &str) -> String {
    let from = path.ceil_char_boundary(path.len().saturating_sub(MAX_PATH));
    let mut out = if from > 0 { "…" } else { "" }.to_owned();
    out.extend(path.get(from..).unwrap_or_default().chars().map(visible));
    out
}

/// Um espaço no lugar do que não aparece ou muda a ordem do que está em volta: um nome dentro de um jar
/// pode ter qualquer coisa.
fn visible(letter: char) -> char {
    match letter {
        '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => ' ',
        _ if letter.is_control() => ' ',
        _ => letter,
    }
}

/// Um pedaço de `text` em volta de `at`, em uma linha.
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
            .map(visible),
    );
    if end < text.len() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Os dois mods reais que mais gastam, e um jar pequeno feito para travar a leitura.
    #[test]
    fn o_teto_de_trabalho_cresce_com_o_arquivo() {
        const MB: u64 = 1024 * 1024;
        let limits = ScanLimits::default();
        let work = |megabytes: usize| limits.work_for(megabytes * 1024 * 1024) / MB;
        assert_eq!([work(0), work(1), work(8)], [512, 552, 832]);
        // Os mods reais que mais gastam, o Cobblemon (133 MB) e o Essential (54 MB), têm folga de duas vezes.
        assert!(work(133) > 2 * 1501 && work(54) > 2 * 1172);
        assert_eq!([work(1000), work(usize::MAX >> 21)], [4096, 4096]);
        let lower = ScanLimits {
            max_work: 100,
            ..limits
        };
        assert_eq!(lower.work_for(usize::MAX), 100);
    }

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
    fn caminho_longo_e_cortado_no_comeco() {
        assert_eq!(shortened("a/b.jar"), "a/b.jar");
        assert_eq!(shortened("a\0/\n\u{202E}raj.b\u{7F}é"), "a /  raj.b é");
        let cut = shortened(&format!("{}/fim.jar", "á".repeat(5000)));
        assert!(cut.starts_with("…á") && cut.ends_with("á/fim.jar"));
        assert!(cut.len() <= MAX_PATH + 4);
    }

    #[test]
    fn o_conteudo_decide_e_o_nome_desempata() {
        const ZIP: &[u8] = b"PK\x03\x04\0\0\0\0";
        let magic = |version| [0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, version];
        for (name, start, kind) in [
            ("assets/a.png", ZIP, Kind::Jar),
            ("Mod.class", ZIP, Kind::Jar),
            ("x.JAR", b"lixo", Kind::Jar),
            ("dados/config", &magic(52), Kind::Class),
            ("programa", &magic(2), Kind::Resource), // Mach-O
            ("a/Mod.class", b"lixo", Kind::Class),
            ("a/Mod.class/", b"lixo", Kind::Class),
            ("a/Mod.class", b"", Kind::Class),
            ("a/pasta.class/", b"", Kind::Resource),
            ("a/pasta/", b"", Kind::Resource),
            ("a.b/dados", b"PK", Kind::Resource),
        ] {
            assert_eq!(Kind::of(name, start), kind, "{name} {start:?}");
        }
    }
}
