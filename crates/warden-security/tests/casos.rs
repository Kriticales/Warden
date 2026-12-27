//! Cada sinal conhecido contra os valores da fonte dele, escritos de novo aqui. O jar que casa com a
//! regra não pode sair da própria regra: se ela estiver errada, o jar também estaria.
//!
//! Para cada valor há o caso certo e casos quase iguais, que não podem acusar.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::classgen::ClassGen;
use common::{MOD_CLASS, clean_class, issues, jar, mod_jar, rule_ids, scan};
use warden_security::rules::{Pattern, Rule};
use warden_security::{Level, SignatureList};

/// Onde o valor aparece no jar.
enum Where {
    /// Texto no código, contido em outro.
    Inside(&'static [&'static str]),
    /// Texto no código, igual ao inteiro.
    Whole(&'static [&'static str]),
    /// Arquivo do jar.
    File(&'static [&'static str]),
    /// Nome de um método chamado.
    Method(&'static [&'static str]),
}

struct Case {
    rule: &'static str,
    values: Where,
    /// Textos que só parecem com os da fonte.
    lookalikes: &'static [&'static str],
}

const CASES: &[Case] = &[
    // fractureiser, docs/tech.md, estágio 1.
    Case {
        rule: "fractureiser-enderecos",
        values: Where::Inside(&["85.217.144.130", "107.189.3.101", "files-8ie.pages.dev"]),
        lookalikes: &["85.217.144.13", "files.pages.dev"],
    },
    Case {
        rule: "fractureiser-marca",
        values: Where::Whole(&["neko.run"]),
        lookalikes: &["neko.runtime"],
    },
    Case {
        rule: "fractureiser-classes",
        values: Where::File(&[
            "dev/neko/nekoclient/Client.class",
            "dev/neko/nekoinjector/Injector.class",
        ]),
        lookalikes: &["dev/neko/outromod/Client.class"],
    },
    // fractureiser, docs/tech.md, "Stage 3b", e jar-infection-scanner (`files`).
    Case {
        rule: "skyrage-enderecos",
        values: Where::Inside(&[
            "connect.skyrage.de",
            "t23e7v6uz8idz87ehugwq.skyrage.de",
            "95.214.27.172",
        ]),
        lookalikes: &["connect.skyrage.org", "95.214.27.17"],
    },
    Case {
        rule: "skyrage-endereco-dos-arquivos",
        values: Where::Inside(&["files.skyrage.de"]),
        lookalikes: &["files.skyrim.de"],
    },
    Case {
        rule: "skyrage-servicos",
        values: Where::Inside(&[
            "vmd-gnu",
            "microsoft-vm-core",
            "MicrosoftEdgeUpdateTaskMachineVM",
        ]),
        lookalikes: &["MicrosoftEdgeUpdateTaskMachineCore"],
    },
    // jNeedle, SessionLogger.kt (sem a senha) e WeirdUtils.kt (lá em Base64).
    Case {
        rule: "session-logger-webhook",
        values: Where::Inside(&["https://discord.com/api/webhooks/1080547824590139432/"]),
        lookalikes: &["https://discord.com/api/webhooks/1080547824590139433/"],
    },
    Case {
        rule: "weird-utils-pastebin",
        values: Where::Inside(&["aHR0cHM6Ly9wYXN0ZWJpbi5jb20vcmF3LzRMaG5EQ3Rm"]),
        lookalikes: &["https://pastebin.com/raw/4LhnDCtg"],
    },
    // JarMalwareScanner, um arquivo por programa.
    Case {
        rule: "silent-raven",
        // Só o começo do código do robô, em texto e em Base64.
        values: Where::Inside(&["7516557057:AAGG", "NzUxNjU1NzA1NzpBQUdH", "[SilentRaven]"]),
        lookalikes: &["7516557057", "SilentRaven"],
    },
    Case {
        rule: "ladroes-de-conta-classes",
        values: Where::File(&[
            "com/silentraven/Mod.class",
            "qw/chudvvick/myth/Main.class",
            "kingDavid/FirstRun.class",
        ]),
        lookalikes: &["com/silentravens/Mod.class", "kingDavid/Biblia.class"],
    },
    Case {
        rule: "curium-textos",
        values: Where::Inside(&[
            "wss://curium.su",
            "2f1c103b39044c312a0e",
            "2f060f7c2f1c103b39044c34290816273e0c117c020c1625231b091f2d070335291b",
            "e073aad888188992f585c821a1f493",
        ]),
        lookalikes: &["wss://curium.example"],
    },
    Case {
        rule: "donutsmp-enderecos",
        values: Where::Inside(&["https://api.donutsmp.dev/"]),
        // O endereço verdadeiro do servidor.
        lookalikes: &["https://api.donutsmp.net/"],
    },
    Case {
        rule: "adamrat-enderecos",
        values: Where::Inside(&[
            "https://ez.klavs-mazins.workers.dev",
            "https://media.discordapp.net/attachments/1391889957127458926/",
        ]),
        lookalikes: &["https://exemplo.workers.dev"],
    },
    Case {
        rule: "adamrat-metodos",
        values: Where::Method(&["vindduaptdqxujr", "daleoxrvhs"]),
        lookalikes: &["daleoxrvh"],
    },
    Case {
        rule: "adamrat-arquivo",
        values: Where::File(&["lk1gs64i84.txt"]),
        lookalikes: &["docs/lk1gs64i84.txt"],
    },
];

const CLASS: &str = "java/lang/Class";
const FOR_NAME: &str = "forName(Ljava/lang/String;)Ljava/lang/Class;";
const STRING: &str = "java/lang/String";
const FROM_BYTES: &str = "<init>([B)V";
const BASE64: &str = "java/util/Base64";
const DECODER: &str = "java/util/Base64$Decoder";
const GET_DECODER: &str = "getDecoder()Ljava/util/Base64$Decoder;";
const DECODE_TEXT: &str = "decode(Ljava/lang/String;)[B";
const CONCAT: &str = "concat(Ljava/lang/String;)Ljava/lang/String;";
const FILE: &str = "java/io/File";
const GET_PATH: &str = "getPath()Ljava/lang/String;";
const RUNTIME: &str = "java/lang/Runtime";
const GET_RUNTIME: &str = "getRuntime()Ljava/lang/Runtime;";
const EXEC: &str = "exec([Ljava/lang/String;)Ljava/lang/Process;";
const PROCESS: &str = "java/lang/Process";
const THREAD: &str = "java/lang/Thread";
const BUILDER: &str = "java/lang/StringBuilder";
const APPEND: &str = "append(Ljava/lang/String;)Ljava/lang/StringBuilder;";

/// As sequências de chamadas, como nas fontes: dono e método com descritor.
const SEQUENCES: &[(&str, &[(&str, &str)])] = &[
    // nekodetector, Detector.java, SIG1.
    (
        "fractureiser-estagio0-sequencia",
        &[
            (STRING, FROM_BYTES),
            (STRING, FROM_BYTES),
            (CLASS, FOR_NAME),
            (
                CLASS,
                "getConstructor([Ljava/lang/Class;)Ljava/lang/reflect/Constructor;",
            ),
            (STRING, FROM_BYTES),
            (STRING, FROM_BYTES),
            (STRING, FROM_BYTES),
            (
                "java/net/URL",
                "<init>(Ljava/lang/String;Ljava/lang/String;ILjava/lang/String;)V",
            ),
            (
                "java/lang/reflect/Constructor",
                "newInstance([Ljava/lang/Object;)Ljava/lang/Object;",
            ),
            (
                CLASS,
                "forName(Ljava/lang/String;ZLjava/lang/ClassLoader;)Ljava/lang/Class;",
            ),
            (STRING, FROM_BYTES),
            (
                CLASS,
                "getMethod(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;",
            ),
            (
                "java/lang/reflect/Method",
                "invoke(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;",
            ),
        ],
    ),
    // nekodetector, Detector.java, SIG2.
    (
        "fractureiser-comando-escondido",
        &[
            (RUNTIME, GET_RUNTIME),
            (BASE64, GET_DECODER),
            (STRING, CONCAT),
            (DECODER, DECODE_TEXT),
            (STRING, FROM_BYTES),
            (FILE, GET_PATH),
            (RUNTIME, EXEC),
        ],
    ),
    // jNeedle, Skyrage.kt, Upd1.
    (
        "skyrage-atualizador",
        &[
            (BASE64, GET_DECODER),
            (STRING, CONCAT),
            (DECODER, DECODE_TEXT),
            (STRING, FROM_BYTES),
            (FILE, GET_PATH),
            (RUNTIME, EXEC),
            (PROCESS, "waitFor()I"),
            (THREAD, "sleep(J)V"),
            (FILE, "delete()Z"),
            (THREAD, "sleep(J)V"),
            (STRING, "getBytes()[B"),
            (BASE64, GET_DECODER),
            (DECODER, DECODE_TEXT),
        ],
    ),
    // jNeedle, Skyrage.kt, Upd2.
    (
        "skyrage-instalador",
        &[
            (RUNTIME, GET_RUNTIME),
            (BUILDER, "<init>()V"),
            (BUILDER, APPEND),
            (BASE64, "getEncoder()Ljava/util/Base64$Encoder;"),
            (
                "java/util/Base64$Encoder",
                "encodeToString([B)Ljava/lang/String;",
            ),
            (BUILDER, APPEND),
            (BUILDER, "toString()Ljava/lang/String;"),
            (STRING, FROM_BYTES),
            (FILE, GET_PATH),
            (RUNTIME, EXEC),
            (PROCESS, "waitFor()I"),
            (FILE, "delete()Z"),
        ],
    ),
    // jNeedle, Yoinkrat.kt.
    (
        "yoinkrat-webhooks",
        &[
            (
                "java/util/Arrays",
                "asList([Ljava/lang/Object;)Ljava/util/List;",
            ),
            (BASE64, GET_DECODER),
            ("java/util/Random", "<init>()V"),
            ("java/util/Random", "nextInt(I)I"),
            ("java/util/List", "get(I)Ljava/lang/Object;"),
            (STRING, "getBytes(Ljava/nio/charset/Charset;)[B"),
            (DECODER, "decode([B)[B"),
            (STRING, FROM_BYTES),
            (THREAD, "<init>(Ljava/lang/Runnable;)V"),
            (THREAD, "start()V"),
        ],
    ),
];

fn list() -> &'static SignatureList {
    SignatureList::builtin().expect("lista")
}

/// Os sinais conhecidos que o jar gera. O jar tem de ser lido até o fim.
fn signals(jar: &[u8]) -> BTreeSet<String> {
    let report = scan(jar);
    assert_eq!(issues(&report), []);
    let ids = rule_ids(&report).into_iter();
    ids.filter(|id| list().rule(id).expect("regra").level == Level::KnownSignal)
        .map(str::to_owned)
        .collect()
}

fn only(rule: &str) -> BTreeSet<String> {
    BTreeSet::from([rule.to_owned()])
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

fn values(case: &Case) -> &'static [&'static str] {
    match case.values {
        Where::Inside(values)
        | Where::Whole(values)
        | Where::File(values)
        | Where::Method(values) => values,
    }
}

#[test]
fn cada_valor_da_fonte_gera_o_sinal_dele_e_so_ele() {
    for case in CASES {
        for value in values(case) {
            let found = signals(&jar_with(&case.values, value));
            assert_eq!(found, only(case.rule), "{value}");
        }
    }
}

#[test]
fn quase_igual_nao_gera_sinal() {
    let none = BTreeSet::new();
    for case in CASES {
        for lookalike in case.lookalikes {
            let found = signals(&jar_with(&case.values, lookalike));
            assert_eq!(found, none, "{}: {lookalike}", case.rule);
        }
        for value in values(case) {
            if matches!(case.values, Where::Whole(_)) {
                assert_eq!(signals(&text_jar(&format!("{value}x"))), none);
                assert_eq!(signals(&text_jar(&format!("x{value}"))), none);
            }
        }
    }
}

/// As partes de cada valor que a lista procura, com uma letra trocada em cada posição: nenhuma pode
/// ser aceita. Assim um padrão curto demais na lista também aparece.
#[test]
fn uma_letra_trocada_nao_gera_sinal() {
    // O que há em volta do valor no texto da fonte não faz parte do sinal.
    const AROUND: [&str; 7] = [
        "https://discord.",
        "wss://",
        "https://media.",
        "https://ez.",
        "https://",
        "/",
        "Mod.class",
    ];
    for case in CASES {
        // Num caminho, o nome da classe é livre; numa lista de Base64, a letra troca outra coisa.
        if matches!(case.values, Where::File(_)) || case.rule == "weird-utils-pastebin" {
            continue;
        }
        for value in values(case) {
            let start = AROUND
                .iter()
                .find(|around| value.starts_with(**around))
                .map_or(0, |around| around.len());
            for at in start..value.trim_end_matches('/').len() {
                let mut other = value.as_bytes().to_vec();
                other[at] = if other[at] == b'q' { b'k' } else { b'q' };
                let other = String::from_utf8(other).expect("ASCII");
                let found = signals(&jar_with(&case.values, &other));
                assert!(!found.contains(case.rule), "{other}");
            }
        }
    }
}

fn sequence_jar(calls: &[(&str, &str)]) -> Vec<u8> {
    let mut class = ClassGen::new(MOD_CLASS).method("a");
    for (owner, method) in calls {
        class = class.call_like(&format!("{owner}.{method}"));
    }
    mod_jar(&class.build())
}

#[test]
fn cada_sequencia_da_fonte_gera_o_sinal_dela() {
    for (rule, calls) in SEQUENCES {
        assert!(signals(&sequence_jar(calls)).contains(*rule), "{rule}");
    }
}

#[test]
fn sequencia_quase_igual_nao_gera_sinal() {
    for (rule, calls) in SEQUENCES {
        let refused = |calls: &[(&str, &str)], what: String| {
            let found = signals(&sequence_jar(calls));
            assert!(!found.contains(*rule), "{rule}: {what}");
        };
        for index in 0..calls.len() {
            let mut fewer = calls.to_vec();
            let (owner, method) = fewer.remove(index);
            refused(&fewer, format!("sem a chamada {index}"));

            let mut other = calls.to_vec();
            let (name, _) = method.split_once('(').expect("descritor");
            let descriptor = format!("{name}(LOutro;)V");
            other[index] = (owner, &descriptor);
            refused(&other, format!("outro descritor na {index}"));

            if index > 0 && calls[index - 1] != calls[index] {
                let mut swapped = calls.to_vec();
                swapped.swap(index - 1, index);
                refused(&swapped, format!("{index} trocada com a anterior"));
            }
        }
    }
}

/// jar-infection-scanner, `Form1.cs`, terceiro padrão: `-jar` montado byte a byte e executado.
#[test]
fn jar_escondido_do_fractureiser() {
    let rule = "fractureiser-jar-escondido";
    let class = |hidden: &str, call: &str| {
        let class = ClassGen::new(MOD_CLASS).method("a").hidden_text(hidden);
        signals(&mod_jar(&class.call_like(call).build()))
    };
    let exec = "java/lang/Runtime.exec([Ljava/lang/String;)Ljava/lang/Process;";
    assert_eq!(class("-jar", exec), only(rule));
    assert_eq!(class("-jars", exec), BTreeSet::new());
    assert_eq!(class("java -jar", exec), BTreeSet::new());
    assert_eq!(class("-jar", "java/lang/Runtime.gc()V"), BTreeSet::new());
    // À vista, é o que qualquer launcher faz.
    let plain = ClassGen::new(MOD_CLASS).method("a").text("-jar");
    let plain = mod_jar(&plain.call_like(exec).build());
    assert_eq!(signals(&plain), BTreeSet::new());
}

/// Os hashes copiados das fontes. Não há como montar um arquivo com um hash dado: confere-se que a
/// lista tem exatamente estes, e `sinais.rs` confere que um hash da lista é reconhecido.
#[test]
fn os_hashes_da_lista_sao_os_das_fontes() {
    let mut sources: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for line in include_str!("fontes/hashes.txt").lines() {
        if !line.starts_with('#') {
            let (rule, hash) = line.split_once(' ').expect("regra e hash");
            assert!(sources.entry(rule).or_default().insert(hash), "{hash}");
        }
    }
    let mut listed: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for rule in list().rules() {
        for hash in hashes_of(rule) {
            listed.entry(&rule.id).or_default().insert(hash);
        }
    }
    assert_eq!(listed, sources);
}

fn hashes_of(rule: &Rule) -> impl Iterator<Item = &str> {
    let hashes = [&rule.class_sha256, &rule.file_sha256, &rule.file_sha1];
    hashes.into_iter().flatten().map(String::as_str)
}

/// Um sinal novo, ou um valor novo num sinal, precisa entrar aqui.
#[test]
fn nenhum_sinal_fica_sem_caso() {
    for rule in list().rules() {
        if rule.level != Level::KnownSignal || hashes_of(rule).next().is_some() {
            continue;
        }
        if rule.id == "fractureiser-jar-escondido" {
            continue;
        }
        if !rule.sequence.is_empty() {
            assert!(
                SEQUENCES.iter().any(|(id, _)| *id == rule.id),
                "{}",
                rule.id
            );
            continue;
        }
        let case = CASES.iter().find(|case| case.rule == rule.id);
        let case = case.unwrap_or_else(|| panic!("{} sem caso", rule.id));
        let patterns: usize = rule.texts.iter().chain(&rule.paths).map(Vec::len).sum();
        let calls: usize = rule.calls.iter().map(Vec::len).sum();
        // Uma expressão com alternativas conta uma vez por alternativa.
        let inside = |pattern: &Pattern| pattern_alternatives(pattern) - 1;
        let extra: usize = rule.paths.iter().flatten().map(inside).sum();
        assert_eq!(values(case).len(), patterns + calls + extra, "{}", rule.id);
        assert!(!case.lookalikes.is_empty(), "{}", rule.id);
    }
}

fn pattern_alternatives(pattern: &Pattern) -> usize {
    match pattern {
        Pattern::Regex { regex, .. } => regex.matches('|').count() + 1,
        _ => 1,
    }
}
