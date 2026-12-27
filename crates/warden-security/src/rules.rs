//! A lista de sinais: `data/signatures.toml`, embutida no app (ADR-0041).
//!
//! O formato está descrito no começo do próprio arquivo e na ADR-0300. Resumo: cada `[[regra]]` tem
//! `id`, `nivel` (`sinal` ou `atencao`), `descricao`, `fonte` e **um** tipo de padrão:
//!
//! - **de classe**: `textos`, `ocultos`, `chamadas` e `sequencia`, todos na mesma classe;
//! - **de caminho**: `caminhos`, nos nomes dos arquivos do jar;
//! - **de hash**: `classes_sha256`, `arquivos_sha256` ou `arquivos_sha1`.
//!
//! `textos`, `ocultos`, `chamadas` e `caminhos` são listas de listas: de cada lista de dentro basta
//! um item; todas as de fora precisam aparecer.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::LazyLock;

use regex::bytes::{Regex, RegexBuilder, RegexSet, RegexSetBuilder};
use serde::Deserialize;
use warden_jarmeta::index::sha256_hex;

use crate::Error;
use crate::model::Level;
use crate::pool::Call;

/// Formato de `signatures.toml` que esta versão entende.
const LIST_FORMAT: u32 = 1;
/// Sobe quando a leitura dos jars muda de um jeito que muda o resultado: invalida o cache, como uma
/// lista nova.
const SCANNER: u32 = 2;

static BUILTIN: LazyLock<Result<SignatureList, String>> = LazyLock::new(|| {
    SignatureList::parse(include_str!("../data/signatures.toml")).map_err(|e| match e {
        Error::InvalidList(detail) => detail,
        other => other.to_string(),
    })
});

/// Uma regra, como está na lista.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Identificador estável, em kebab-case.
    pub id: String,
    /// Sinal conhecido ou ponto de atenção.
    #[serde(rename = "nivel")]
    pub level: Level,
    /// O que foi visto, em português, para mostrar ao usuário.
    #[serde(rename = "descricao")]
    pub description: String,
    /// URL pública de onde a regra veio.
    #[serde(rename = "fonte")]
    pub source: String,
    /// Textos do código, inclusive os escondidos em bytes ou em Base64.
    #[serde(rename = "textos", default)]
    pub texts: Vec<Vec<Pattern>>,
    /// Como `textos`, mas só os escondidos.
    #[serde(rename = "ocultos", default)]
    pub hidden: Vec<Vec<Pattern>>,
    /// Métodos chamados: `dono/Classe.metodo`, com ou sem o descritor. Dono `*`: qualquer um.
    #[serde(rename = "chamadas", default)]
    pub calls: Vec<Vec<String>>,
    /// Chamadas nesta ordem dentro do mesmo método (outras no meio não atrapalham).
    #[serde(rename = "sequencia", default)]
    pub sequence: Vec<String>,
    /// Nomes de arquivos do jar.
    #[serde(rename = "caminhos", default)]
    pub paths: Vec<Vec<Pattern>>,
    /// SHA-256 de uma classe.
    #[serde(rename = "classes_sha256", default)]
    pub class_sha256: Vec<String>,
    /// SHA-256 do jar inteiro.
    #[serde(rename = "arquivos_sha256", default)]
    pub file_sha256: Vec<String>,
    /// SHA-1 do jar inteiro, para os casos publicados só assim.
    #[serde(rename = "arquivos_sha1", default)]
    pub file_sha1: Vec<String>,
}

/// Como um texto é reconhecido.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Pattern {
    /// O texto contém isto.
    Contains(String),
    /// O texto é exatamente isto.
    Exact {
        /// O texto.
        #[serde(rename = "exato")]
        exact: String,
    },
    /// O texto casa com a expressão regular.
    Regex {
        /// A expressão (crate `regex`; só ASCII).
        regex: String,
        /// Um texto que casa, para conferir a regra.
        #[serde(rename = "exemplo")]
        example: String,
        /// Textos que casam com isto não contam.
        #[serde(rename = "exceto", default)]
        except: Option<String>,
    },
}

impl Pattern {
    fn as_regex(&self) -> String {
        match self {
            Self::Contains(text) => regex::escape(text),
            Self::Exact { exact } => format!("^{}$", regex::escape(exact)),
            Self::Regex { regex, .. } => regex.clone(),
        }
    }

    /// Um texto que casa com o padrão.
    #[must_use]
    pub fn example(&self) -> &str {
        match self {
            Self::Contains(text) | Self::Exact { exact: text } => text,
            Self::Regex { example, .. } => example,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListFile {
    formato: u32,
    data: String,
    #[serde(rename = "regra", default)]
    rules: Vec<Rule>,
}

/// A lista pronta para usar.
#[derive(Debug)]
pub struct SignatureList {
    version: String,
    date: String,
    rules: Vec<Rule>,
    pub(crate) texts: PatternSet,
    pub(crate) paths: PatternSet,
    pub(crate) calls: CallIndex,
    /// Por regra com `sequencia`.
    pub(crate) sequences: HashMap<usize, Vec<CallPattern>>,
    pub(crate) class_hashes: HashMap<String, usize>,
    pub(crate) file_hashes: HashMap<String, usize>,
}

impl SignatureList {
    /// A lista que veio com o app.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidList`], se o arquivo embutido estiver errado (bug: o `cargo xtask
    /// check-signatures` da CI não deixa passar).
    pub fn builtin() -> Result<&'static Self, Error> {
        BUILTIN.as_ref().map_err(|e| Error::InvalidList(e.clone()))
    }

    /// Lê e confere uma lista.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidList`] com o motivo: TOML inválido, formato desconhecido ou regra errada.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let file: ListFile = toml::from_str(text).map_err(|e| invalid(e.to_string()))?;
        if file.formato != LIST_FORMAT {
            return Err(invalid(format!("formato {} desconhecido", file.formato)));
        }
        if !is_date(&file.data) {
            return Err(invalid(format!("data {:?} fora de AAAA-MM-DD", file.data)));
        }
        let mut ids = BTreeSet::new();
        for rule in &file.rules {
            check_rule(rule).map_err(|why| invalid(format!("regra {:?}: {why}", rule.id)))?;
            if !ids.insert(rule.id.as_str()) {
                return Err(invalid(format!("regra {:?}: ID repetido", rule.id)));
            }
        }
        let digest = sha256_hex(text.as_bytes());
        let mut list = Self {
            version: format!("{}-{SCANNER}-{}", file.data, digest.get(..12).unwrap_or("")),
            date: file.data,
            texts: PatternSet::default(),
            paths: PatternSet::default(),
            calls: CallIndex::default(),
            sequences: HashMap::new(),
            class_hashes: HashMap::new(),
            file_hashes: HashMap::new(),
            rules: file.rules,
        };
        list.compile()?;
        Ok(list)
    }

    fn compile(&mut self) -> Result<(), Error> {
        let mut texts = Vec::new();
        let mut paths = Vec::new();
        for (index, rule) in self.rules.iter().enumerate() {
            // Cada lista de dentro, e a sequência, é uma condição da regra.
            let mut condition = 0;
            for (group, hidden_only) in [(&rule.texts, false), (&rule.hidden, true)] {
                for any in group {
                    let target = Target {
                        rule: index,
                        condition,
                    };
                    texts.extend(any.iter().map(|p| (p, target, hidden_only)));
                    condition += 1;
                }
            }
            for any in &rule.calls {
                for call in any {
                    let target = Target {
                        rule: index,
                        condition,
                    };
                    let pattern =
                        CallPattern::parse(call).ok_or_else(|| invalid(format!("{call:?}")))?;
                    self.calls.add(pattern, CallUse::Condition(target));
                }
                condition += 1;
            }
            if !rule.sequence.is_empty() {
                let steps: Vec<CallPattern> = rule
                    .sequence
                    .iter()
                    .map(|call| {
                        CallPattern::parse(call).ok_or_else(|| invalid(format!("{call:?}")))
                    })
                    .collect::<Result<_, _>>()?;
                for (step, pattern) in steps.iter().enumerate() {
                    let usage = CallUse::Step { rule: index, step };
                    self.calls.add(pattern.clone(), usage);
                }
                self.sequences.insert(index, steps);
            }
            for (condition, any) in rule.paths.iter().enumerate() {
                let target = Target {
                    rule: index,
                    condition,
                };
                paths.extend(any.iter().map(|p| (p, target, false)));
            }
            let own = |hash: &String| (hash.clone(), index);
            self.class_hashes.extend(rule.class_sha256.iter().map(own));
            let files = rule.file_sha256.iter().chain(&rule.file_sha1);
            self.file_hashes.extend(files.map(own));
        }
        self.texts = PatternSet::new(&texts)?;
        self.paths = PatternSet::new(&paths)?;
        Ok(())
    }

    /// Identifica o resultado de uma leitura: muda quando a lista ou o jeito de ler mudam.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Data da lista, `AAAA-MM-DD`.
    #[must_use]
    pub fn date(&self) -> &str {
        &self.date
    }

    /// As regras, na ordem do arquivo.
    #[must_use]
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// Uma regra pelo ID, como em [`crate::Finding::rule`].
    #[must_use]
    pub fn rule(&self, id: &str) -> Option<&Rule> {
        self.rules.iter().find(|rule| rule.id == id)
    }
}

impl Rule {
    /// Quantas condições a regra de classe tem, sem contar a sequência.
    pub(crate) fn class_conditions(&self) -> usize {
        self.texts.len() + self.hidden.len() + self.calls.len()
    }
}

fn invalid(detail: String) -> Error {
    Error::InvalidList(detail)
}

fn check_rule(rule: &Rule) -> Result<(), String> {
    let kebab = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    if rule.id.is_empty() || !rule.id.bytes().all(kebab) {
        return Err("ID fora de kebab-case".into());
    }
    if rule.description.trim().is_empty() {
        return Err("sem descrição".into());
    }
    if !rule.source.starts_with("https://") {
        return Err("a fonte tem de ser um endereço https".into());
    }
    let class = rule.class_conditions() > 0 || !rule.sequence.is_empty();
    let path = !rule.paths.is_empty();
    let hashes = [&rule.class_sha256, &rule.file_sha256, &rule.file_sha1];
    let hash = hashes.iter().any(|list| !list.is_empty());
    if [class, path, hash].into_iter().filter(|x| *x).count() != 1 {
        return Err("a regra precisa de um tipo de padrão, e só um".into());
    }
    let groups = [&rule.texts, &rule.hidden, &rule.paths];
    if groups.iter().any(|g| g.iter().any(Vec::is_empty)) || rule.calls.iter().any(Vec::is_empty) {
        return Err("lista vazia".into());
    }
    for pattern in groups.into_iter().flatten().flatten() {
        check_pattern(pattern)?;
    }
    for (list, length) in hashes.into_iter().zip([64, 64, 40]) {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if let Some(wrong) = list
            .iter()
            .find(|h| h.len() != length || !h.bytes().all(hex))
        {
            return Err(format!("hash {wrong:?} inválido"));
        }
    }
    Ok(())
}

fn check_pattern(pattern: &Pattern) -> Result<(), String> {
    if pattern.example().len() < 4 {
        return Err(format!("{pattern:?} é curto demais"));
    }
    if let Pattern::Regex { except, .. } = pattern {
        let example = pattern.example().as_bytes();
        let matches = |text: &str| {
            build_regex(text)
                .map(|regex| regex.is_match(example))
                .map_err(|e| e.to_string())
        };
        let excluded = except.as_deref().map(matches).transpose()?;
        if !matches(&pattern.as_regex())? || excluded == Some(true) {
            return Err(format!("o exemplo {:?} não casa", pattern.example()));
        }
    }
    Ok(())
}

fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

fn build_regex(pattern: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern).unicode(false).build()
}

/// Uma condição de uma regra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) rule: usize,
    pub(crate) condition: usize,
}

#[derive(Debug)]
struct PatternUse {
    target: Target,
    hidden_only: bool,
    /// A mesma expressão do conjunto, que só diz se casou, não onde.
    regex: Regex,
    except: Option<Regex>,
}

/// Todos os textos (ou caminhos) da lista, procurados de uma vez.
#[derive(Debug, Default)]
pub(crate) struct PatternSet {
    set: RegexSet,
    uses: Vec<PatternUse>,
}

impl PatternSet {
    fn new(patterns: &[(&Pattern, Target, bool)]) -> Result<Self, Error> {
        let build = |text: &str| build_regex(text).map_err(|e| invalid(e.to_string()));
        let set = RegexSetBuilder::new(patterns.iter().map(|(p, ..)| p.as_regex()))
            .unicode(false)
            .build()
            .map_err(|e| invalid(e.to_string()))?;
        let uses = patterns
            .iter()
            .map(|(pattern, target, hidden_only)| {
                let except = match pattern {
                    Pattern::Regex {
                        except: Some(except),
                        ..
                    } => Some(build(except)?),
                    _ => None,
                };
                Ok(PatternUse {
                    target: *target,
                    hidden_only: *hidden_only,
                    regex: build(&pattern.as_regex())?,
                    except,
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self { set, uses })
    }

    /// O que no texto casa com a lista: a condição atendida e onde está.
    pub(crate) fn matches(&self, text: &[u8], hidden: bool) -> Vec<(Target, Range<usize>)> {
        // A maioria dos textos não casa com nada: `is_match` não monta o resultado.
        if !self.set.is_match(text) {
            return Vec::new();
        }
        self.set
            .matches(text)
            .into_iter()
            .filter_map(|index| self.uses.get(index))
            .filter(|usage| hidden || !usage.hidden_only)
            .filter(|usage| !usage.except.as_ref().is_some_and(|e| e.is_match(text)))
            .filter_map(|usage| Some((usage.target, usage.regex.find(text)?.range())))
            .collect()
    }
}

/// `dono/Classe.metodo(descritor)retorno`, com o descritor opcional.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CallPattern {
    /// `None`: qualquer dono.
    owner: Option<String>,
    name: String,
    descriptor: Option<String>,
}

impl CallPattern {
    fn parse(text: &str) -> Option<Self> {
        let (path, descriptor) = match text.find('(') {
            Some(at) => (text.get(..at)?, Some(text.get(at..)?.to_owned())),
            None => (text, None),
        };
        let (owner, name) = path.rsplit_once('.')?;
        if owner.is_empty() || name.is_empty() || owner.contains('.') {
            return None;
        }
        Some(Self {
            owner: (owner != "*").then(|| owner.to_owned()),
            name: name.to_owned(),
            descriptor,
        })
    }

    fn signature_matches(&self, call: &Call<'_>) -> bool {
        self.name.as_bytes() == call.name
            && self
                .descriptor
                .as_ref()
                .is_none_or(|d| d.as_bytes() == call.descriptor)
    }

    pub(crate) fn matches(&self, call: &Call<'_>) -> bool {
        let owner = self.owner.as_ref();
        owner.is_none_or(|o| o.as_bytes() == call.owner) && self.signature_matches(call)
    }
}

/// Para que serve uma chamada numa regra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallUse {
    Condition(Target),
    /// Passo de uma `sequencia`.
    Step {
        rule: usize,
        step: usize,
    },
}

/// As chamadas da lista, por dono.
#[derive(Debug, Default)]
pub(crate) struct CallIndex {
    by_owner: HashMap<Vec<u8>, Vec<(CallPattern, CallUse)>>,
    any_owner: Vec<(CallPattern, CallUse)>,
    /// Maior dono da lista. Um nome maior nem é procurado: a tabela leria até 64 KB dele a cada
    /// citação.
    longest_name: usize,
}

impl CallIndex {
    fn add(&mut self, pattern: CallPattern, usage: CallUse) {
        let owner = pattern.owner.as_ref().map_or(0, String::len);
        self.longest_name = self.longest_name.max(owner);
        match &pattern.owner {
            Some(owner) => self
                .by_owner
                .entry(owner.clone().into_bytes())
                .or_default()
                .push((pattern, usage)),
            None => self.any_owner.push((pattern, usage)),
        }
    }

    pub(crate) fn matches(&self, call: &Call<'_>) -> impl Iterator<Item = CallUse> {
        Some(call.owner)
            .filter(|owner| owner.len() <= self.longest_name)
            .and_then(|owner| self.by_owner.get(owner))
            .into_iter()
            .flatten()
            .chain(&self.any_owner)
            .filter(move |(pattern, _)| pattern.signature_matches(call))
            .map(|(_, usage)| *usage)
    }
}
