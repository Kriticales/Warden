//! Cada regra da lista contra os valores da fonte dela, escritos de novo aqui. O jar que casa com a
//! regra não pode sair da própria regra: se ela estiver errada, o jar também estaria.
//!
//! Para cada valor há o caso certo e casos quase iguais, que não podem acusar. E os casos também são
//! conferidos: cada pedaço de cada regra é estragado, um por vez, e algum caso tem de perceber.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

mod atencao;
#[path = "../common/mod.rs"]
mod common;
mod estragos;
mod sinais;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use atencao::{ATTENTION, Item};
use common::classgen::ClassGen;
use common::{MOD_CLASS, clean_class, issues, jar, mod_jar, rule_ids, scan, scan_with_list};
use sinais::{SEQUENCES, SIGNALS};
use warden_security::rules::Rule;
use warden_security::{Level, ScanLimits, SignatureList};

/// Onde o valor aparece no jar. Entre `«` e `»`, o que faz dele um sinal; sem as marcas, ele todo.
pub(crate) enum Where {
    /// Texto no código, contido em outro.
    Inside(&'static [&'static str]),
    /// Texto no código, igual ao inteiro.
    Whole(&'static [&'static str]),
    /// Arquivo do jar.
    File(&'static [&'static str]),
    /// Nome de um método chamado.
    Method(&'static [&'static str]),
}

pub(crate) struct Case {
    rule: &'static str,
    values: Where,
    /// Textos que só parecem com os da fonte.
    lookalikes: &'static [&'static str],
}

fn list() -> &'static SignatureList {
    SignatureList::builtin().expect("lista")
}

/// Um valor sem as marcas, e os mesmos com uma letra trocada em cada posição marcada. Sem marcas,
/// `whole` diz se ele todo importa.
fn variants(value: &str, whole: bool) -> (String, Vec<String>) {
    let inside = whole && !value.contains('«');
    let (mut clean, mut positions, mut inside) = (String::new(), Vec::new(), inside);
    for letter in value.chars() {
        match letter {
            '«' => inside = true,
            '»' => inside = false,
            _ => {
                if inside && letter.is_ascii() {
                    positions.push(clean.len());
                }
                clean.push(letter);
            }
        }
    }
    let swapped = |at: usize| {
        let mut other = clean.clone().into_bytes();
        other[at] = estragos::another(other[at]);
        String::from_utf8(other).expect("ASCII")
    };
    let swapped = positions.into_iter().map(swapped).collect();
    (clean, swapped)
}

/// Um jar, e se a regra tem de acusar.
struct Sample {
    what: String,
    jar: Vec<u8>,
    fires: bool,
}

fn sample(what: String, jar: Vec<u8>, fires: bool) -> Sample {
    Sample { what, jar, fires }
}

fn text_jar(text: &str) -> Vec<u8> {
    mod_jar(&ClassGen::new(MOD_CLASS).method("a").text(text).build())
}

fn jar_with(values: &Where, value: &str) -> Vec<u8> {
    match values {
        Where::Inside(_) | Where::Whole(_) => text_jar(value),
        Where::File(_) => jar(&[(value, &clean_class())]),
        Where::Method(_) => {
            let class = ClassGen::new(MOD_CLASS).method("a");
            mod_jar(&class.call("a/b", value, "()V").build())
        }
    }
}

fn of_signal(case: &Case) -> Vec<Sample> {
    let (Where::Inside(values)
    | Where::Whole(values)
    | Where::File(values)
    | Where::Method(values)) = case.values;
    let build = |value: &str, fires| {
        let jar = jar_with(&case.values, value);
        sample(value.to_owned(), jar, fires)
    };
    let mut samples = Vec::new();
    for value in values {
        let (value, swapped) = variants(value, true);
        samples.push(build(&value, true));
        samples.extend(swapped.iter().map(|other| build(other, false)));
        if matches!(case.values, Where::Whole(_)) {
            samples.push(build(&format!("{value}x"), false));
            samples.push(build(&format!("x{value}"), false));
        }
    }
    samples.extend(case.lookalikes.iter().map(|other| build(other, false)));
    samples
}

fn sequence_jar(calls: &[(&str, &str)]) -> Vec<u8> {
    let mut class = ClassGen::new(MOD_CLASS).method("a");
    for (owner, method) in calls {
        class = class.call_like(&format!("{owner}.{method}"));
    }
    mod_jar(&class.build())
}

/// A sequência da fonte, e quase iguais: sem uma chamada, com outro descritor, fora de ordem.
fn of_sequence(calls: &[(&str, &str)]) -> Vec<Sample> {
    let mut samples = vec![sample("como na fonte".into(), sequence_jar(calls), true)];
    let mut refused = |what: String, calls: &[(&str, &str)]| {
        samples.push(sample(what, sequence_jar(calls), false));
    };
    for index in 0..calls.len() {
        let mut fewer = calls.to_vec();
        let (owner, method) = fewer.remove(index);
        refused(format!("sem a chamada {index}"), &fewer);

        let mut other = calls.to_vec();
        let (name, _) = method.split_once('(').expect("descritor");
        let descriptor = format!("{name}(LOutro;)V");
        other[index] = (owner, &descriptor);
        refused(format!("outro descritor na {index}"), &other);

        if index > 0 && calls[index - 1] != calls[index] {
            let mut swapped = calls.to_vec();
            swapped.swap(index - 1, index);
            refused(format!("{index} trocada com a anterior"), &swapped);
        }
    }
    samples
}

fn items_jar(items: &[(&Item, String)]) -> Vec<u8> {
    let mut class = ClassGen::new(MOD_CLASS).method("a");
    for (item, value) in items {
        class = match item {
            Item::Text(_) => class.text(value),
            Item::Hidden(_) => class.hidden_text(value),
            Item::Call(_) => class.call_like(value),
            Item::File(_) => return jar(&[(value, &clean_class())]),
        };
    }
    mod_jar(&class.build())
}

/// Os casos escritos à mão, e os que acusam com cada letra marcada trocada.
fn of_attention(hits: &[&[Item]], misses: &[&[Item]]) -> Vec<Sample> {
    let mut samples = Vec::new();
    for (items, fires) in hits
        .iter()
        .map(|items| (items, true))
        .chain(misses.iter().map(|items| (items, false)))
    {
        let values: Vec<_> = items
            .iter()
            .map(|item| variants(item.value(), false))
            .collect();
        let clean: Vec<_> = items
            .iter()
            .zip(values.iter().map(|v| v.0.clone()))
            .collect();
        samples.push(sample(format!("{items:?}"), items_jar(&clean), fires));
        if !fires {
            continue;
        }
        for (index, (_, swapped)) in values.iter().enumerate() {
            // Sem o ponto entre o dono e o método, não há chamada para montar.
            let whole =
                |other: &&String| !matches!(items[index], Item::Call(_)) || other.contains('.');
            for other in swapped.iter().filter(whole) {
                let mut items = clean.clone();
                items[index].1.clone_from(other);
                samples.push(sample(other.clone(), items_jar(&items), false));
            }
        }
    }
    samples
}

/// jar-infection-scanner, `Form1.cs`, terceiro padrão: `-jar` montado byte a byte e executado.
const HIDDEN_JAR: &str = "fractureiser-jar-escondido";

fn of_hidden_jar() -> Vec<Sample> {
    const EXEC: &str = "java/lang/Runtime.exec([Ljava/lang/String;)Ljava/lang/Process;";
    let class = |hidden: &str, call: &str| {
        let class = ClassGen::new(MOD_CLASS).method("a").hidden_text(hidden);
        mod_jar(&class.call_like(call).build())
    };
    // À vista, é o que qualquer launcher faz.
    let plain = ClassGen::new(MOD_CLASS).method("a").text("-jar");
    let plain = mod_jar(&plain.call_like(EXEC).build());
    let mut samples = vec![
        sample("escondido".into(), class("-jar", EXEC), true),
        sample("à vista".into(), plain, false),
    ];
    for other in ["-jars", "java -jar", "-jaq", "qjar"] {
        samples.push(sample(other.into(), class(other, EXEC), false));
    }
    for other in [
        "java/lang/Runtime.gc()V",
        "a/b.exec([Ljava/lang/String;)Ljava/lang/Process;",
    ] {
        samples.push(sample(other.into(), class("-jar", other), false));
    }
    samples
}

/// Os casos de uma regra. `None`: é de hash, conferida à parte.
fn samples_of(rule: &Rule) -> Option<Vec<Sample>> {
    if hashes_of(rule).next().is_some() {
        return None;
    }
    if rule.id == HIDDEN_JAR {
        return Some(of_hidden_jar());
    }
    let signal = SIGNALS.iter().find(|case| case.rule == rule.id);
    let sequence = SEQUENCES.iter().find(|(id, _)| *id == rule.id);
    let attention = ATTENTION.iter().find(|case| case.rule == rule.id);
    let samples = signal
        .map(of_signal)
        .or_else(|| sequence.map(|(_, calls)| of_sequence(calls)))
        .or_else(|| attention.map(|case| of_attention(case.hits, case.misses)));
    // Uma regra nova precisa entrar aqui.
    Some(samples.unwrap_or_else(|| panic!("{} sem caso", rule.id)))
}

/// As regras que o jar gera. O jar tem de ser lido até o fim.
fn seen(jar: &[u8]) -> BTreeSet<String> {
    let report = scan(jar);
    assert_eq!(issues(&report), []);
    rule_ids(&report).into_iter().map(str::to_owned).collect()
}

/// Um valor de um programa conhecido não pode parecer outro, e um ponto de atenção não pode parecer um
/// programa conhecido.
#[test]
fn cada_caso_gera_so_o_sinal_dele() {
    let known = |jar: &[u8]| -> BTreeSet<String> {
        let ids = seen(jar).into_iter();
        ids.filter(|id| list().rule(id).expect("regra").level == Level::KnownSignal)
            .collect()
    };
    for rule in list().rules() {
        let hits = samples_of(rule).unwrap_or_default().into_iter();
        for sample in hits.filter(|sample| sample.fires) {
            let expected = match rule.level {
                Level::KnownSignal => BTreeSet::from([rule.id.clone()]),
                Level::Attention => BTreeSet::new(),
            };
            let found = known(&sample.jar);
            // Duas sequências da mesma família têm um pedaço em comum.
            let family = !rule.sequence.is_empty() && found.is_superset(&expected);
            assert!(found == expected || family, "{}: {found:?}", sample.what);
        }
    }
}

/// Os outros testes percorrem as regras da lista: sem este, apagar uma inteira não falharia.
#[test]
fn a_lista_tem_exatamente_as_regras_dos_casos() {
    let written = SIGNALS.iter().map(|case| case.rule);
    let sequences = SEQUENCES.iter().map(|(id, _)| *id);
    let attention = ATTENTION.iter().map(|case| case.rule);
    let mut cases: Vec<&str> = written.chain(sequences).chain(attention).collect();
    cases.push(HIDDEN_JAR);
    cases.extend(source_hashes().into_keys());
    cases.sort_unstable();
    let mut listed: Vec<&str> = list().rules().iter().map(|rule| rule.id.as_str()).collect();
    listed.sort_unstable();
    assert_eq!(listed, cases);
}

/// Os níveis, para uma regra não trocar de lado sem ninguém ver.
#[test]
fn o_nivel_de_cada_regra_e_o_esperado() {
    let attention: BTreeSet<&str> = ATTENTION.iter().map(|case| case.rule).collect();
    for rule in list().rules() {
        let expected = attention.contains(rule.id.as_str());
        assert_eq!(rule.level == Level::Attention, expected, "{}", rule.id);
    }
}

/// Uma lista com estas regras, que ganham por nome a posição delas. `None` se alguma não é aceita.
fn list_of(rules: &[toml::Table]) -> Option<SignatureList> {
    SignatureList::parse(&estragos::list_with(rules)).ok()
}

/// As posições das regras da lista que o jar gera.
fn fired(list: &SignatureList, sample: &Sample) -> BTreeSet<usize> {
    let position = |id: &str| id.trim_start_matches("r-").parse().expect("posição");
    let report = scan_with_list(&sample.jar, list, &ScanLimits::default());
    rule_ids(&report).into_iter().map(position).collect()
}

/// Confere os casos da regra e estraga cada pedaço dela, um por vez. Devolve quantos estragos fez e
/// os que nenhum caso percebeu.
fn unnoticed_damages(table: &toml::Table) -> (usize, Vec<String>) {
    let id = table["id"].as_str().expect("id");
    let samples = samples_of(list().rule(id).expect("regra")).unwrap_or_default();
    let whole = list_of(std::slice::from_ref(table)).expect("lista");
    // Um caso errado perceberia qualquer estrago.
    for sample in &samples {
        let found = !fired(&whole, sample).is_empty();
        assert_eq!(found, sample.fires, "{id}: {}", sample.what);
    }
    let mut unnoticed = Vec::new();
    let mut total = 0;
    for piece in estragos::of(table) {
        // O que outra alternativa acusa não diz nada sobre esta.
        let others = piece.others.map(|rule| list_of(&[rule]).expect("lista"));
        let elsewhere = |sample: &&Sample| {
            let others = others.as_ref();
            others.is_some_and(|others| !fired(others, sample).is_empty())
        };
        // Os casos vêm na ordem da regra: os deste pedaço começam no primeiro que só ele acusa.
        let own = samples.iter().position(|s| s.fires && !elsewhere(&s));
        let (before, after) = samples.split_at(own.unwrap_or(0));

        // Todos os estragos numa lista só, para ler cada jar uma vez. Se a regra estragada nem é aceita,
        // o app não abre a lista, e tudo falha.
        let mut damages = piece.rules;
        let rules = |damages: &[(String, toml::Table)]| -> Vec<toml::Table> {
            damages.iter().map(|(_, rule)| rule.clone()).collect()
        };
        let all = list_of(&rules(&damages)).or_else(|| {
            damages.retain(|(_, rule)| list_of(std::slice::from_ref(rule)).is_some());
            list_of(&rules(&damages))
        });
        let Some(all) = all else { continue };
        total += damages.len();
        let mut left: BTreeSet<usize> = (0..damages.len()).collect();
        for sample in after.iter().chain(before) {
            if left.is_empty() {
                break;
            }
            let fired = fired(&all, sample);
            let noticed = |at: &usize| fired.contains(at) != sample.fires;
            if left.iter().any(noticed) && !elsewhere(&sample) {
                left.retain(|at| !noticed(at));
            }
        }
        unnoticed.extend(left.iter().map(|at| format!("{id}: {}", damages[*at].0)));
    }
    (total, unnoticed)
}

fn values_and_damages(level: Level) {
    let text = include_str!("../../data/signatures.toml");
    let whole: toml::Table = text.parse().expect("TOML");
    let rules = whole["regra"].as_array().expect("regras").iter();
    let rules: Vec<&toml::Table> = rules
        .map(|rule| rule.as_table().expect("regra"))
        .filter(|rule| {
            list()
                .rule(rule["id"].as_str().expect("id"))
                .expect("regra")
                .level
                == level
        })
        .filter(|rule| rule.keys().all(|key| !key.contains("_sha")))
        .collect();
    let next = AtomicUsize::new(0);
    let results = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    while let Some(rule) = rules.get(next.fetch_add(1, Ordering::Relaxed)) {
                        results.push(unnoticed_damages(rule));
                    }
                    results
                })
            })
            .collect();
        let results = threads
            .into_iter()
            .map(|thread| thread.join().expect("casos"));
        results.flatten().collect::<Vec<_>>()
    });
    let total: usize = results.iter().map(|(total, _)| total).sum();
    let unnoticed: Vec<&String> = results
        .iter()
        .flat_map(|(_, unnoticed)| unnoticed)
        .collect();
    assert!(
        unnoticed.is_empty(),
        "de {total} estragos, passaram: {unnoticed:#?}"
    );
    assert!(total > 100, "{total}");
}

#[test]
fn cada_valor_de_um_sinal_e_conferido() {
    values_and_damages(Level::KnownSignal);
}

#[test]
fn cada_valor_de_um_ponto_de_atencao_e_conferido() {
    values_and_damages(Level::Attention);
}

/// Os hashes copiados das fontes, por regra.
fn source_hashes() -> BTreeMap<&'static str, BTreeSet<&'static str>> {
    let mut sources: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for line in include_str!("fontes/hashes.txt").lines() {
        if !line.starts_with('#') {
            let (rule, hash) = line.split_once(' ').expect("regra e hash");
            assert!(sources.entry(rule).or_default().insert(hash), "{hash}");
        }
    }
    sources
}

/// Não há como montar um arquivo com um hash dado: confere-se que a
/// lista tem exatamente estes, e `sinais.rs` confere que um hash da lista é reconhecido.
#[test]
fn os_hashes_da_lista_sao_os_das_fontes() {
    let mut listed: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for rule in list().rules() {
        for hash in hashes_of(rule) {
            listed.entry(&rule.id).or_default().insert(hash);
        }
    }
    assert_eq!(listed, source_hashes());
}

fn hashes_of(rule: &Rule) -> impl Iterator<Item = &str> {
    let hashes = [&rule.class_sha256, &rule.file_sha256, &rule.file_sha1];
    hashes.into_iter().flatten().map(String::as_str)
}
