//! Leitura de jars sintéticos: sinais, pontos de atenção, textos escondidos e jars embutidos.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

mod common;

use common::classgen::ClassGen;
use common::{
    MOD_CLASS, TEST_HOST, attention_class, clean_class, found, has_known_signal, issues, jar,
    mod_jar, nested, rule_ids, scan, scan_with_list, shown, stage0_class,
};
use warden_security::rules::{Pattern, SignatureList};
use warden_security::{Finding, Level, Origin, Outcome, Reading};

fn find<'a>(findings: impl IntoIterator<Item = &'a Finding>, rule: &str) -> &'a Finding {
    let mut findings = findings.into_iter();
    findings
        .find(|f| f.rule == rule)
        .unwrap_or_else(|| panic!("sem o achado {rule}"))
}

#[test]
fn ca_t28_01_estagio0_do_fractureiser_gera_sinal_com_classe_e_evidencia() {
    let report = scan(&mod_jar(&stage0_class("85.217.144.130")));
    assert!(has_known_signal(&report));
    let code = find(found(&report), "fractureiser-estagio0-sequencia");
    assert_eq!(code.level, Level::KnownSignal);
    assert_eq!(code.class.as_deref(), Some("com.exemplo.Mod"));
    assert_eq!(
        code.method.as_deref(),
        Some("_1685f49242dd46ef9c553d8af1a4e0bb")
    );
    assert_eq!(code.nested_jar, None);
    assert!(code.hidden);
    for text in ["java.net.URLClassLoader", "85.217.144.130", "/dl"] {
        assert!(code.excerpt.contains(text), "{}", code.excerpt);
    }
    let address = find(found(&report), "fractureiser-enderecos");
    assert_eq!(address.excerpt, "85.217.144.130");
    assert!(address.hidden);

    // Num arquivo oficial também: o fractureiser foi distribuído em arquivos oficiais.
    assert_eq!(shown(&report, Origin::Official).len(), 2);
}

#[test]
fn ca_t28_01_sinal_num_jar_embutido() {
    let inner = nested(&mod_jar(&stage0_class("85.217.144.130")));
    let report = scan(&inner);
    let code = find(found(&report), "fractureiser-estagio0-sequencia");
    assert_eq!(code.nested_jar.as_deref(), Some("META-INF/jars/dentro.jar"));
    assert_eq!(code.class.as_deref(), Some("com.exemplo.Mod"));

    let deep = scan(&jar(&[("META-INF/jarjar/meio.jar", &inner)]));
    let code = find(found(&deep), "fractureiser-estagio0-sequencia");
    assert_eq!(
        code.nested_jar.as_deref(),
        Some("META-INF/jarjar/meio.jar!/META-INF/jars/dentro.jar")
    );
}

#[test]
fn ca_t28_01_o_padrao_vale_com_outro_endereco() {
    let report = scan(&mod_jar(&stage0_class(TEST_HOST)));
    assert!(rule_ids(&report).contains(&"fractureiser-estagio0-sequencia"));
    assert!(!rule_ids(&report).contains(&"fractureiser-enderecos"));
}

#[test]
fn ca_t28_01_o_mesmo_jar_sem_o_padrao_nao_gera_nada() {
    for clean in [
        mod_jar(&clean_class()),
        nested(&mod_jar(&clean_class())),
        jar(&[("fabric.mod.json", b"{}")]),
    ] {
        let report = scan(&clean);
        assert_eq!(report.outcome(Origin::Unofficial), Outcome::NothingFound);
    }
}

#[test]
fn a_ordem_das_chamadas_importa() {
    // As mesmas chamadas do estágio 0, de trás para a frente, e espalhadas em dois métodos.
    let list = SignatureList::builtin().expect("lista");
    let rule = list.rule("fractureiser-estagio0-sequencia").expect("regra");
    let mut backwards = ClassGen::new(MOD_CLASS).method("a");
    for call in rule.sequence.iter().rev() {
        backwards = backwards.call_like(call);
    }
    let mut split = ClassGen::new(MOD_CLASS).method("a");
    for (index, call) in rule.sequence.iter().enumerate() {
        if index == 6 {
            split = split.method("b");
        }
        split = split.call_like(call);
    }
    for class in [backwards, split] {
        assert!(!has_known_signal(&scan(&mod_jar(&class.build()))));
    }
}

#[test]
fn ca_t28_04_ponto_de_atencao_so_em_jar_nao_oficial() {
    let report = scan(&mod_jar(&attention_class()));
    assert!(!has_known_signal(&report));

    let unofficial = shown(&report, Origin::Unofficial);
    let seen: Vec<_> = unofficial
        .iter()
        .map(|f| {
            assert_eq!(f.level, Level::Attention);
            assert_eq!(f.class.as_deref(), Some("com.exemplo.Mod"));
            (f.rule.as_str(), f.method.as_deref(), f.excerpt.as_str())
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("executa-programa", Some("rodar"), "java.lang.Runtime.exec"),
            (
                "webhook-discord",
                Some("enviar"),
                "https://discord.com/api/webhooks/000000000000000000/teste-sintetico"
            ),
            ("ip-fixo", Some("enviar"), "http://192.0.2.10:8080/dados"),
        ]
    );

    assert_eq!(report.outcome(Origin::Official), Outcome::NothingFound);
}

#[test]
fn mod_oficial_que_executa_um_programa_nao_gera_nada() {
    // O Sodium faz isto para descobrir a placa de vídeo (ADR-0040).
    let class = ClassGen::new("net/exemplo/GraphicsAdapterProbe")
        .method("findAdapters")
        .text("lspci")
        .call_like("java/lang/ProcessBuilder.<init>([Ljava/lang/String;)V")
        .call_like("java/lang/ProcessBuilder.start()Ljava/lang/Process;")
        .build();
    let report = scan(&mod_jar(&class));
    assert_eq!(rule_ids(&report), ["executa-programa"]);
    assert_eq!(report.outcome(Origin::Official), Outcome::NothingFound);
    assert_eq!(found(&report)[0].excerpt, "new java.lang.ProcessBuilder");
}

#[test]
fn texto_escondido_de_tres_jeitos() {
    let address = "http://85.217.144.130:8080/dl";
    let base64 = "aHR0cDovLzg1LjIxNy4xNDQuMTMwOjgwODAvZGw=";
    let start = || ClassGen::new(MOD_CLASS).method("abrir");
    for (how, class) in [
        ("bytes", start().hidden_text(address)),
        ("chars", start().hidden_chars(address)),
        (
            "Base64",
            start()
                .text(base64)
                .call_like("java/util/Base64$Decoder.decode(Ljava/lang/String;)[B"),
        ),
        ("Base64 em bytes", start().hidden_text(base64)),
    ] {
        let report = scan(&mod_jar(&class.build()));
        let found = find(found(&report), "fractureiser-enderecos");
        assert_eq!(found.excerpt, address, "{how}");
        assert_eq!(found.method.as_deref(), Some("abrir"), "{how}");
        assert!(found.hidden, "{how}");
        assert!(rule_ids(&report).contains(&"texto-escondido"), "{how}");
    }
    let plain = scan(&mod_jar(&start().text(address).build()));
    assert!(!find(found(&plain), "fractureiser-enderecos").hidden);
    assert!(!rule_ids(&plain).contains(&"texto-escondido"));
}

#[test]
fn ip_que_nao_e_endereco_de_alguem_fica_de_fora() {
    let ip = |text: &str| {
        let class = ClassGen::new(MOD_CLASS).method("a").text(text).build();
        rule_ids(&scan(&mod_jar(&class))).contains(&"ip-fixo")
    };
    for address in [
        "203.0.113.10",
        "http://203.0.113.10/x",
        "203.0.113.10:25565",
        "ftp://eu@203.0.113.10",
    ] {
        assert!(ip(address), "{address}");
    }
    for other in [
        "127.0.0.1",
        "http://localhost",
        "192.168.0.10",
        "http://172.16.0.1/",
        "0.0.0.0",
        "255.255.255.255",
        "224.0.2.60",
        "8.8.8.8",
        "1.20.1.0",
        "versão 203.0.113.10",
        "14.23.5.2859",
        "1.3.132.0",
        "2.16.840.1",
        "203.0.113.300",
    ] {
        assert!(!ip(other), "{other}");
    }
}

/// Leitura incompleta nunca sai como "nada encontrado", com ou sem arquivo oficial.
#[test]
fn nao_achei_nada_e_nao_olhei_tudo_sao_resultados_diferentes() {
    let clean = clean_class();
    let attention = attention_class();
    let signal = stage0_class("85.217.144.130");
    let outcomes = |class: &[u8], broken: bool| {
        let mut files: Vec<(&str, &[u8])> = vec![("com/exemplo/Mod.class", class)];
        if broken {
            files.push(("Quebrada.class", b"nada"));
        }
        let report = scan(&jar(&files));
        assert_eq!(report.reading == Reading::Complete, !broken);
        [Origin::Official, Origin::Unofficial].map(|origin| match report.outcome(origin) {
            Outcome::NothingFound => "nada",
            Outcome::NotFullyRead => "não li tudo",
            Outcome::Found { fully_read, .. } if fully_read => "achei",
            Outcome::Found { .. } => "achei, e não li tudo",
        })
    };
    assert_eq!(outcomes(&clean, false), ["nada", "nada"]);
    assert_eq!(outcomes(&clean, true), ["não li tudo", "não li tudo"]);
    assert_eq!(outcomes(&attention, false), ["nada", "achei"]);
    assert_eq!(
        outcomes(&attention, true),
        ["não li tudo", "achei, e não li tudo"]
    );
    assert_eq!(outcomes(&signal, false), ["achei", "achei"]);
    assert_eq!(outcomes(&signal, true), ["achei, e não li tudo"; 2]);
}

fn json_of(value: &impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(value).expect("JSON")
}

/// O que a interface e o cache recebem.
#[test]
fn o_resultado_em_json_diz_se_a_leitura_foi_completa() {
    let complete = scan(&mod_jar(&clean_class()));
    assert_eq!(json_of(&complete)["reading"]["state"], "complete");
    let outcome = complete.outcome(Origin::Official);
    assert_eq!(json_of(&outcome)["outcome"], "nothingFound");

    let broken = scan(&jar(&[("A.class", b"nada")]));
    let reading = &json_of(&broken)["reading"];
    assert_eq!(reading["state"], "partial");
    assert_eq!(reading["issues"][0]["kind"], "unreadableClass");
    let outcome = broken.outcome(Origin::Official);
    assert_eq!(json_of(&outcome)["outcome"], "notFullyRead");
}

#[test]
fn hash_do_jar_e_da_classe() {
    let class = clean_class();
    let inner = mod_jar(&class);
    let class_sha256 = warden_jarmeta::index::sha256_hex(&class);
    let jar_sha256 = warden_jarmeta::index::sha256_hex(&inner);
    let jar_sha1 = scan(&inner).hashes.sha1;
    let list = |field: &str, hash: &str| {
        let text = format!(
            "formato = 1\ndata = \"2026-01-01\"\n[[regra]]\nid = \"caso\"\nnivel = \"sinal\"\n\
             descricao = \"Caso\"\nfonte = \"https://exemplo.invalid\"\n{field} = [\"{hash}\"]\n"
        );
        SignatureList::parse(&text).expect("lista")
    };
    let limits = warden_security::ScanLimits::default();
    let outer = nested(&inner);
    for (field, hash) in [
        ("arquivos_sha256", &jar_sha256),
        ("arquivos_sha1", &jar_sha1),
        ("classes_sha256", &class_sha256),
    ] {
        let list = list(field, hash);
        for (jar, at) in [(&inner, None), (&outer, Some("META-INF/jars/dentro.jar"))] {
            let report = scan_with_list(jar, &list, &limits);
            assert_eq!(rule_ids(&report), ["caso"], "{field}");
            let found = &found(&report)[0];
            assert_eq!(&found.excerpt, hash);
            assert_eq!(found.nested_jar.as_deref(), at);
            let class = (field == "classes_sha256").then_some("com.exemplo.Mod");
            assert_eq!(found.class.as_deref(), class);
        }
    }
}

#[test]
fn a_lista_embutida_casa_com_os_jars_sinteticos_dela() {
    let list = SignatureList::builtin().expect("lista");
    let (problems, tested) = common::check_list(list);
    assert_eq!(problems, Vec::<String>::new());
    assert!(tested >= 30, "{tested}");
    for (_, jar) in common::all_samples(list) {
        assert!(issues(&scan(&jar)).is_empty());
    }
}

#[test]
fn a_lista_nao_guarda_senhas_de_webhooks_nem_de_robos() {
    let list = SignatureList::builtin().expect("lista");
    for rule in list.rules() {
        for pattern in rule.texts.iter().chain(&rule.hidden).flatten() {
            let text = match pattern {
                Pattern::Contains(text) => text,
                other => other.example(),
            };
            assert!(!looks_like_token(text), "{}: {text}", rule.id);
        }
    }
}

/// Uma senha de webhook tem 68 caracteres e a de um robô do Telegram, 35 depois dos dois-pontos.
fn looks_like_token(text: &str) -> bool {
    let after = |mark: &str| text.split_once(mark).map_or("", |(_, rest)| rest);
    let webhook = after("webhooks/").split_once('/').map_or("", |(_, t)| t);
    webhook.len() >= 60 || after(":AA").len() >= 33
}
