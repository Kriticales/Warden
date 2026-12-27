//! Uma classe contra a lista.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use super::excerpt;
use crate::bytecode::{Event, Method, methods};
use crate::hidden::from_base64;
use crate::pool::{Call, Pool};
use crate::rules::{CallUse, Rule, SignatureList, Target};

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
    /// A classe foi lida até onde precisava.
    pub(super) complete: bool,
}

/// O que atendeu uma condição.
enum Evidence<'a> {
    Text {
        /// Como está no código.
        raw: &'a [u8],
        /// O texto decodificado do Base64.
        decoded: Option<String>,
        at: Range<usize>,
    },
    Assembled {
        text: String,
        at: Range<usize>,
        method: String,
    },
    Call(Call<'a>),
}

impl Evidence<'_> {
    fn show(&self) -> String {
        match self {
            Self::Text { raw, decoded, at } => {
                excerpt(decoded.as_ref().map_or(raw, |text| text.as_bytes()), at)
            }
            Self::Assembled { text, at, .. } => excerpt(text.as_bytes(), at),
            Self::Call(call) => show_call(call),
        }
    }

    fn hidden(&self) -> bool {
        match self {
            Self::Text { decoded, .. } => decoded.is_some(),
            Self::Assembled { .. } => true,
            Self::Call(_) => false,
        }
    }

    /// O primeiro método em que isto aparece.
    fn method<'m>(&'m self, methods: &'m [Method]) -> Option<&'m str> {
        if let Self::Assembled { method, .. } = self {
            return Some(method);
        }
        let same = |event: &Event| match self {
            Self::Text { raw, .. } => matches!(event, Event::Text(text) if text == raw),
            Self::Call(call) => event.as_call().as_ref() == Some(call),
            Self::Assembled { .. } => false,
        };
        methods
            .iter()
            .find(|method| method.events.iter().any(same))
            .map(|method| method.name.as_str())
    }
}

fn show_call(call: &Call<'_>) -> String {
    let owner = String::from_utf8_lossy(call.owner).replace('/', ".");
    let name = String::from_utf8_lossy(call.name);
    let full = if call.name == b"<init>" {
        format!("new {owner}")
    } else {
        format!("{owner}.{name}")
    };
    excerpt(full.as_bytes(), &(0..0))
}

/// O que cada regra já tem: condição → evidência.
type Hits<'a> = BTreeMap<usize, BTreeMap<usize, Evidence<'a>>>;

pub(super) fn scan(bytes: &[u8], list: &SignatureList) -> ClassScan {
    let Some(pool) = Pool::parse(bytes) else {
        return ClassScan {
            found: Vec::new(),
            complete: false,
        };
    };
    let mut hits = Hits::new();
    for raw in pool.texts() {
        for (target, at) in list.texts.matches(raw, false) {
            let decoded = None;
            add(&mut hits, target, || Evidence::Text { raw, decoded, at });
        }
        if let Some(text) = from_base64(raw) {
            for (target, at) in list.texts.matches(text.as_bytes(), true) {
                let decoded = Some(text.clone());
                add(&mut hits, target, || Evidence::Text { raw, decoded, at });
            }
        }
    }

    let mut assembles = false;
    let mut steps: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    for call in pool.calls() {
        assembles |= makes_text_from_array(&call);
        for usage in list.calls.matches(&call) {
            match usage {
                CallUse::Condition(target) => add(&mut hits, target, || Evidence::Call(call)),
                CallUse::Step { rule, step } => {
                    steps.entry(rule).or_default().insert(step);
                }
            }
        }
    }
    // Só vale procurar a ordem se todas as chamadas da sequência estão na classe.
    let sequences: Vec<usize> = steps
        .into_iter()
        .filter(|(rule, seen)| {
            list.sequences
                .get(rule)
                .is_some_and(|s| s.len() == seen.len())
        })
        .map(|(rule, _)| rule)
        .collect();

    if !assembles && sequences.is_empty() && !hits.keys().any(|rule| done(list, *rule, &hits)) {
        return ClassScan {
            found: Vec::new(),
            complete: true,
        };
    }

    let decoded = methods(bytes, &pool);
    let complete = decoded.is_some();
    let methods = decoded.unwrap_or_default();
    for method in &methods {
        for event in &method.events {
            if let Event::Hidden(text) = event {
                assembled(list, &mut hits, text, &method.name);
            }
        }
    }
    let ordered: BTreeMap<usize, &Method> = sequences
        .into_iter()
        .filter_map(|rule| {
            let method = methods.iter().find(|m| follows(list, rule, m))?;
            Some((rule, method))
        })
        .collect();

    let class = pool
        .this_class()
        .map(|name| excerpt(name, &(0..0)).replace('/', "."));
    let candidates: BTreeSet<usize> = hits.keys().chain(ordered.keys()).copied().collect();
    let found = candidates
        .into_iter()
        .filter(|rule| done(list, *rule, &hits))
        .filter_map(|rule| {
            let in_order = ordered.get(&rule).copied();
            if in_order.is_none() && list.sequences.contains_key(&rule) {
                return None;
            }
            let evidence = hits.get(&rule);
            Some(report(rule, class.clone(), evidence, in_order, &methods))
        })
        .collect();
    ClassScan { found, complete }
}

fn add<'a>(hits: &mut Hits<'a>, target: Target, evidence: impl FnOnce() -> Evidence<'a>) {
    hits.entry(target.rule)
        .or_default()
        .entry(target.condition)
        .or_insert_with(evidence);
}

/// Um texto montado byte a byte; ele também pode ser um Base64.
fn assembled(list: &SignatureList, hits: &mut Hits<'_>, text: &str, method: &str) {
    let inner = from_base64(text.as_bytes());
    for text in [Some(text), inner.as_deref()].into_iter().flatten() {
        for (target, at) in list.texts.matches(text.as_bytes(), true) {
            add(hits, target, || Evidence::Assembled {
                text: text.to_owned(),
                at,
                method: method.to_owned(),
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
fn follows(list: &SignatureList, rule: usize, method: &Method) -> bool {
    let Some(sequence) = list.sequences.get(&rule) else {
        return false;
    };
    let mut pending = sequence.iter();
    let mut next = pending.next();
    for call in method.events.iter().filter_map(Event::as_call) {
        match next {
            Some(pattern) if pattern.matches(&call) => next = pending.next(),
            Some(_) => {}
            None => break,
        }
    }
    next.is_none()
}

fn report(
    rule: usize,
    class: Option<String>,
    evidence: Option<&BTreeMap<usize, Evidence<'_>>>,
    in_order: Option<&Method>,
    methods: &[Method],
) -> Seen {
    let mut shown: Vec<String> = Vec::new();
    let mut hidden = false;
    for item in evidence.into_iter().flat_map(BTreeMap::values) {
        hidden |= item.hidden();
        shown.push(item.show());
    }
    if let Some(method) = in_order {
        // Numa sequência, o que o método escondia diz mais do que os nomes das chamadas.
        let texts = method.events.iter().filter_map(|event| match event {
            Event::Hidden(text) => Some(excerpt(text.as_bytes(), &(0..0))),
            _ => None,
        });
        let before = shown.len();
        shown.extend(texts.take(8));
        hidden |= shown.len() > before;
        if shown.is_empty() {
            let calls = method.events.iter().filter_map(Event::as_call);
            shown.extend(calls.take(4).map(|call| show_call(&call)));
        }
    }
    let method = in_order.map(|m| m.name.as_str()).or_else(|| {
        let mut items = evidence.into_iter().flat_map(BTreeMap::values);
        items.find_map(|item| item.method(methods))
    });
    Seen {
        rule,
        class,
        method: method.map(|name| excerpt(name.as_bytes(), &(0..0))),
        excerpt: shown.join(" · "),
        hidden,
    }
}
