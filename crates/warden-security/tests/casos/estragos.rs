//! Estraga uma regra da lista, um pedaço por vez, para provar que os casos percebem.

use toml::{Table, Value};

/// Outra letra no lugar desta.
pub(crate) fn another(letter: u8) -> u8 {
    if letter == b'q' { b'k' } else { b'q' }
}

/// Uma lista só com estas regras. O nome de cada uma passa a ser a posição dela.
pub(crate) fn list_with(rules: &[Table]) -> String {
    let named = |(at, rule): (usize, &Table)| {
        let mut rule = rule.clone();
        rule.insert("id".into(), Value::String(format!("r-{at}")));
        Value::Table(rule)
    };
    let mut list = Table::new();
    list.insert("formato".into(), Value::Integer(1));
    list.insert("data".into(), Value::String("2026-01-01".into()));
    let rules = rules.iter().enumerate().map(named).collect();
    list.insert("regra".into(), Value::Array(rules));
    toml::to_string(&list).expect("TOML")
}

/// Estragos de um mesmo pedaço da regra: o que mudou, e a regra estragada.
pub(crate) struct Damages {
    /// Quando o pedaço é uma de várias alternativas, a regra só com as outras. As estragadas trazem só a
    /// alternativa: montar a lista com todas a cada estrago demoraria.
    pub(crate) others: Option<Table>,
    pub(crate) rules: Vec<(String, Table)>,
}

pub(crate) fn of(rule: &Table) -> Vec<Damages> {
    let mut out = Vec::new();
    let alone = |what: String, rule: Table| Damages {
        others: None,
        rules: vec![(what, rule)],
    };
    for key in ["textos", "ocultos", "chamadas", "caminhos"] {
        let Some(groups) = rule.get(key).and_then(Value::as_array) else {
            continue;
        };
        for index in 0..groups.len() {
            let mut fewer = groups.clone();
            fewer.remove(index);
            let what = format!("sem a condição {key} {index}");
            out.push(alone(what, with(rule, key, fewer)));

            let group = groups[index].as_array().expect("lista");
            let with_group = |group: Vec<Value>| {
                let mut groups = groups.clone();
                groups[index] = Value::Array(group);
                with(rule, key, groups)
            };
            for (at, value) in group.iter().enumerate() {
                let mut others = group.clone();
                others.remove(at);
                let others = (!others.is_empty()).then(|| with_group(others));
                if let Some(others) = &others {
                    out.push(alone(format!("sem {value}"), others.clone()));
                }
                let damaged = damaged_value(value).into_iter();
                let rules = damaged.map(|value| (value.to_string(), with_group(vec![value])));
                out.push(Damages {
                    others,
                    rules: rules.collect(),
                });
            }
        }
    }
    if let Some(steps) = rule.get("sequencia").and_then(Value::as_array) {
        let mut rules = Vec::new();
        let mut change = |what: String, steps: Vec<Value>| {
            rules.push((what, with(rule, "sequencia", steps)));
        };
        for at in 0..steps.len() {
            let mut fewer = steps.clone();
            fewer.remove(at);
            change(format!("sem a chamada {at}"), fewer);
            if at > 0 && steps[at - 1] != steps[at] {
                let mut swapped = steps.clone();
                swapped.swap(at - 1, at);
                change(format!("chamada {at} trocada com a anterior"), swapped);
            }
            for damaged in damaged_value(&steps[at]) {
                let mut steps = steps.clone();
                steps[at] = damaged;
                change(format!("{} na posição {at}", steps[at]), steps);
            }
        }
        out.push(Damages {
            others: None,
            rules,
        });
    }
    out
}

fn with(rule: &Table, key: &str, value: Vec<Value>) -> Table {
    let mut rule = rule.clone();
    if value.is_empty() {
        rule.remove(key);
    } else {
        rule.insert(key.into(), Value::Array(value));
    }
    rule
}

fn damaged_value(value: &Value) -> Vec<Value> {
    if let Some(text) = value.as_str() {
        return damaged_text(text).into_iter().map(Value::String).collect();
    }
    let table = value.as_table().expect("padrão");
    if let Some(exact) = table.get("exato").and_then(Value::as_str) {
        let mut out = vec![Value::String(exact.to_owned())];
        out.extend(damaged_text(exact).into_iter().map(|text| {
            let mut table = Table::new();
            table.insert("exato".into(), Value::String(text));
            Value::Table(table)
        }));
        return out;
    }
    let regex = table["regex"].as_str().expect("expressão");
    let except = table.get("exceto").and_then(Value::as_str);
    let mut out: Vec<Value> = damaged_regex(regex)
        .into_iter()
        .map(|regex| pattern(&regex, except))
        .collect();
    if let Some(except) = except {
        out.push(pattern(regex, None));
        let damaged = damaged_regex(except).into_iter();
        out.extend(damaged.map(|except| pattern(regex, Some(&except))));
    }
    out
}

/// O exemplo de uma regra estragada não casaria mais com ela, e a lista seria recusada antes de os
/// casos serem conferidos: este casa sempre.
fn pattern(regex: &str, except: Option<&str>) -> Value {
    let mut table = Table::new();
    table.insert(
        "regex".into(),
        Value::String(format!(r"(?:{regex})|\Azzzz\z")),
    );
    table.insert("exemplo".into(), Value::String("zzzz".into()));
    if let Some(except) = except {
        table.insert("exceto".into(), Value::String(except.to_owned()));
    }
    Value::Table(table)
}

/// Uma letra trocada em cada posição, e sem a primeira ou a última.
fn damaged_text(text: &str) -> Vec<String> {
    let mut out: Vec<String> = (0..text.len()).map(|at| replaced(text, at)).collect();
    out.push(text[1..].to_owned());
    out.push(text[..text.len() - 1].to_owned());
    out
}

fn replaced(text: &str, at: usize) -> String {
    let mut bytes = text.as_bytes().to_vec();
    bytes[at] = another(bytes[at]);
    String::from_utf8(bytes).expect("ASCII")
}

/// Letras trocadas, alternativas a menos, partes que deixam de ser exigidas.
fn damaged_regex(regex: &str) -> Vec<String> {
    let bytes = regex.as_bytes();
    let without = |from: usize, to: usize| format!("{}{}", &regex[..from], &regex[to..]);
    let mut out = Vec::new();
    // Onde cada alternativa começa, por grupo aberto.
    let mut starts = vec![0];
    let mut several = vec![false];
    // A última letra fora dos grupos.
    let mut last = None;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => {
                // Âncoras deixam de existir, e o ponto passa a ser qualquer letra.
                match bytes[at + 1] {
                    b'.' => out.push(without(at, at + 1)),
                    b'\\' => {}
                    _ => out.push(without(at, at + 2)),
                }
                at += 2;
                continue;
            }
            b'[' => {
                let end = at + regex[at..].find(']').expect("classe fechada");
                if &regex[at..=end] == r"[\\/]" {
                    for only in ["/", r"\\"] {
                        out.push(format!("{}{only}{}", &regex[..at], &regex[end + 1..]));
                    }
                }
                at = end + 1;
                continue;
            }
            b'{' => {
                at += regex[at..].find('}').expect("repetição fechada") + 1;
                continue;
            }
            b'(' if regex[at..].starts_with("(?i)") => {
                out.push(without(at, at + 4));
                at += 4;
                if starts.len() == 1 {
                    starts[0] = at;
                }
                continue;
            }
            b'(' => {
                starts.push(at + 1);
                several.push(false);
            }
            b'|' | b')' => {
                let start = starts.pop().expect("grupo");
                let more = several.pop().expect("grupo");
                if bytes[at] == b'|' {
                    out.push(without(start, at + 1));
                    starts.push(at + 1);
                    several.push(true);
                } else if more {
                    // A última alternativa, com a barra que vem antes dela.
                    out.push(without(start - 1, at));
                }
            }
            b'^' | b'$' | b'?' | b'+' | b'*' => out.push(without(at, at + 1)),
            b'.' => {}
            _ => {
                out.push(replaced(regex, at));
                if starts.len() == 1 {
                    last = Some(at);
                }
            }
        }
        at += 1;
    }
    // Do fim dela em diante, nada mais é exigido. Quem percebe isso perceberia um corte maior, que
    // aceita tudo o que este aceita.
    out.extend(last.map(|last| regex[..last].to_owned()));
    if several == [true] {
        out.push(regex[..starts[0] - 1].to_owned());
    }
    out
}
