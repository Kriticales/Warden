//! Uma classe contra a lista.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use super::excerpt;
use crate::budget::{Budget, Stop};
use crate::bytecode::{Event, Method, each_method};
use crate::hidden::from_base64;
use crate::pool::{Call, Pool, plain};
use crate::rules::{CallUse, Rule, SignatureList, Target};

/// Cada texto passa por todos os padrões da lista, e de novo pelos que casaram.
const WORK_PER_TEXT_BYTE: usize = 4;
/// O que custa procurar um texto montado byte a byte, além do tamanho dele. Cabem milhares, de duas
/// letras, num método só.
const WORK_PER_HIDDEN: usize = 256;
/// Quantos textos escondidos aparecem no trecho de uma sequência.
const SHOWN_TEXTS: usize = 8;
/// Quantas chamadas, quando não há texto.
const SHOWN_CALLS: usize = 4;

/// Uma regra que casou.
pub(super) struct Seen {
    pub(super) rule: usize,
    /// Nome da classe com pontos.
    pub(super) class: Option<String>,
    pub(super) method: Option<String>,
    pub(super) excerpt: String,
    pub(super) hidden: bool,
}

pub(super) struct ClassScan {
    pub(super) found: Vec<Seen>,
    /// A classe foi lida até onde precisava, a não ser que a leitura tenha parado.
    pub(super) complete: bool,
    /// O teto do jar foi atingido, ou a leitura foi cancelada, no meio desta classe.
    pub(super) stopped: Option<Stop>,
}

impl ClassScan {
    fn nothing(complete: bool, stopped: Option<Stop>) -> Self {
        Self {
            found: Vec::new(),
            complete,
            stopped,
        }
    }
}

/// O que atendeu uma condição.
struct Evidence<'a> {
    shown: String,
    hidden: bool,
    source: Source,
    /// O primeiro método em que aparece.
    method: Option<&'a [u8]>,
}

/// Como reconhecer a evidência nas instruções. Só índices: comparar os textos custaria o tamanho
/// deles a cada instrução.
#[derive(PartialEq, Eq)]
enum Source {
    Text(u16),
    Call([u16; 3]),
    /// Já veio das instruções.
    Assembled,
}

impl Evidence<'_> {
    fn is_in(&self, method: &Method<'_>) -> bool {
        method.events.iter().any(|event| match event {
            Event::Text(index) => self.source == Source::Text(*index),
            Event::Call(call) => self.source == Source::Call(call.key),
            Event::Hidden(_) => false,
        })
    }
}

/// O método que faz as chamadas de uma sequência, na ordem.
struct InOrder<'a> {
    method: &'a [u8],
    texts: Vec<String>,
    calls: Vec<String>,
}

impl<'a> InOrder<'a> {
    fn new(method: &Method<'a>) -> Self {
        let texts = method.hidden().take(SHOWN_TEXTS);
        Self {
            method: method.name,
            texts: texts.map(|text| start_of(text.as_bytes())).collect(),
            calls: method.calls().take(SHOWN_CALLS).map(show_call).collect(),
        }
    }
}

/// O que cada regra já tem: condição → evidência.
type Hits<'a> = BTreeMap<usize, BTreeMap<usize, Evidence<'a>>>;

/// O que apareceu antes de a leitura parar também vale.
pub(super) fn scan(bytes: &[u8], list: &SignatureList, budget: &mut Budget<'_>) -> ClassScan {
    if let Err(stop) = budget.work(bytes.len()) {
        return ClassScan::nothing(true, Some(stop));
    }
    let Some(pool) = Pool::parse(bytes) else {
        return ClassScan::nothing(false, None);
    };
    let mut hits = Hits::new();
    let mut stopped = in_texts(&pool, list, budget, &mut hits).err();
    let (assembles, sequences) = in_calls(&pool, list, &mut hits);
    if !assembles && sequences.is_empty() && !hits.keys().any(|rule| done(list, *rule, &hits)) {
        return ClassScan::nothing(true, stopped);
    }

    let mut ordered: BTreeMap<usize, InOrder<'_>> = BTreeMap::new();
    let mut complete = true;
    if stopped.is_none() {
        let read = each_method(bytes, &pool, budget, |method, budget| {
            for evidence in hits.values_mut().flat_map(BTreeMap::values_mut) {
                if evidence.method.is_none() && evidence.is_in(method) {
                    evidence.method = Some(method.name);
                }
            }
            for text in method.hidden() {
                budget.work(WORK_PER_HIDDEN + text.len() * WORK_PER_TEXT_BYTE)?;
                assembled(list, &mut hits, text, method.name);
            }
            for rule in &sequences {
                if !ordered.contains_key(rule) && follows(list, *rule, method) {
                    ordered.insert(*rule, InOrder::new(method));
                }
            }
            Ok(())
        });
        match read {
            Ok(whole) => complete = whole,
            Err(stop) => stopped = Some(stop),
        }
    }

    let class = pool
        .this_class()
        .map(|name| start_of(name).replace('/', "."));
    let candidates: BTreeSet<usize> = hits.keys().chain(ordered.keys()).copied().collect();
    let found = candidates
        .into_iter()
        .filter(|rule| done(list, *rule, &hits))
        .filter_map(|rule| {
            let in_order = ordered.get(&rule);
            if in_order.is_none() && list.sequences.contains_key(&rule) {
                return None;
            }
            Some(report(rule, class.clone(), hits.get(&rule), in_order))
        })
        .collect();
    ClassScan {
        found,
        complete,
        stopped,
    }
}

/// Procura a lista nos textos do constant pool, como estão e decodificados do Base64.
fn in_texts(
    pool: &Pool<'_>,
    list: &SignatureList,
    budget: &mut Budget<'_>,
    hits: &mut Hits<'_>,
) -> Result<(), Stop> {
    for (index, raw) in pool.texts() {
        budget.work(raw.len() * WORK_PER_TEXT_BYTE)?;
        let text = plain(raw);
        let decoded = from_base64(&text);
        let forms = [
            (Some(&*text), false),
            (decoded.as_ref().map(String::as_bytes), true),
        ];
        for (text, hidden) in forms {
            let Some(text) = text else { continue };
            for (target, at) in list.texts.matches(text, hidden) {
                add(hits, target, || Evidence {
                    shown: excerpt(text, &at),
                    hidden,
                    source: Source::Text(index),
                    method: None,
                });
            }
        }
    }
    Ok(())
}

/// Procura a lista nos métodos citados. Devolve se a classe monta textos a partir de vetores e as
/// sequências que ela pode ter: as que têm todas as chamadas na classe.
fn in_calls(pool: &Pool<'_>, list: &SignatureList, hits: &mut Hits<'_>) -> (bool, Vec<usize>) {
    let mut assembles = false;
    let mut steps: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    for call in pool.calls() {
        assembles |= makes_text_from_array(&call);
        for usage in list.calls.matches(&call) {
            match usage {
                CallUse::Condition(target) => add(hits, target, || Evidence {
                    shown: show_call(&call),
                    hidden: false,
                    source: Source::Call(call.key),
                    method: None,
                }),
                CallUse::Step { rule, step } => {
                    steps.entry(rule).or_default().insert(step);
                }
            }
        }
    }
    let whole = |rule: &usize, seen: &BTreeSet<usize>| {
        let sequence = list.sequences.get(rule);
        sequence.is_some_and(|sequence| sequence.len() == seen.len())
    };
    let sequences = steps.into_iter().filter(|(rule, seen)| whole(rule, seen));
    (assembles, sequences.map(|(rule, _)| rule).collect())
}

fn add<'a>(hits: &mut Hits<'a>, target: Target, evidence: impl FnOnce() -> Evidence<'a>) {
    hits.entry(target.rule)
        .or_default()
        .entry(target.condition)
        .or_insert_with(evidence);
}

/// Um texto montado byte a byte; ele também pode ser um Base64.
fn assembled<'a>(list: &SignatureList, hits: &mut Hits<'a>, text: &str, method: &'a [u8]) {
    let inner = from_base64(text.as_bytes());
    for text in [Some(text), inner.as_deref()].into_iter().flatten() {
        for (target, at) in list.texts.matches(text.as_bytes(), true) {
            add(hits, target, || Evidence {
                shown: excerpt(text.as_bytes(), &at),
                hidden: true,
                source: Source::Assembled,
                method: Some(method),
            });
        }
    }
}

/// `new String(byte[]…)`, `new String(char[]…)` e `String.valueOf(char[]…)`.
fn makes_text_from_array(call: &Call<'_>) -> bool {
    call.owner == b"java/lang/String"
        && (call.descriptor.starts_with(b"([B") || call.descriptor.starts_with(b"([C"))
        && matches!(call.name, b"<init>" | b"valueOf" | b"copyValueOf")
}

/// As condições da regra (fora a sequência) estão todas atendidas.
fn done(list: &SignatureList, rule: usize, hits: &Hits<'_>) -> bool {
    let needed = list.rules().get(rule).map_or(1, Rule::class_conditions);
    hits.get(&rule).map_or(0, BTreeMap::len) == needed
}

/// O método faz as chamadas da sequência, naquela ordem.
fn follows(list: &SignatureList, rule: usize, method: &Method<'_>) -> bool {
    let Some(sequence) = list.sequences.get(&rule) else {
        return false;
    };
    let mut pending = sequence.iter();
    let mut next = pending.next();
    for call in method.calls() {
        match next {
            Some(pattern) if pattern.matches(call) => next = pending.next(),
            Some(_) => {}
            None => break,
        }
    }
    next.is_none()
}

fn show_call(call: &Call<'_>) -> String {
    let owner = start_of(call.owner).replace('/', ".");
    let full = if call.name == b"<init>" {
        format!("new {owner}")
    } else {
        format!("{owner}.{}", start_of(call.name))
    };
    start_of(full.as_bytes())
}

/// O começo de um texto, em uma linha.
fn start_of(text: &[u8]) -> String {
    const START: Range<usize> = 0..0;
    excerpt(text, &START)
}

fn report(
    rule: usize,
    class: Option<String>,
    evidence: Option<&BTreeMap<usize, Evidence<'_>>>,
    in_order: Option<&InOrder<'_>>,
) -> Seen {
    let evidence = || evidence.into_iter().flat_map(BTreeMap::values);
    let mut shown: Vec<&str> = evidence().map(|item| item.shown.as_str()).collect();
    let mut hidden = evidence().any(|item| item.hidden);
    if let Some(found) = in_order {
        // Numa sequência, o que o método escondia diz mais do que os nomes das chamadas.
        shown.extend(found.texts.iter().map(String::as_str));
        hidden |= !found.texts.is_empty();
        if shown.is_empty() {
            shown.extend(found.calls.iter().map(String::as_str));
        }
    }
    let method = in_order
        .map(|found| found.method)
        .or_else(|| evidence().find_map(|item| item.method));
    Seen {
        rule,
        class,
        method: method.map(start_of),
        excerpt: shown.join(" · "),
        hidden,
    }
}
