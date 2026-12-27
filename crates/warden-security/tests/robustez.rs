//! Entrada não confiável: limites, zip bomb, classes malformadas e truques para esconder arquivos.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

mod common;

use common::classgen::ClassGen;
use common::{MOD_CLASS, clean_class, jar, mod_jar, nested, rule_ids, scan, stage0_class};
use proptest::prelude::*;
use warden_security::{
    Error, IssueKind, JarReport, ScanIssue, ScanLimits, SignatureList, scan_jar_bytes,
};

const SIGNAL: &str = "fractureiser-estagio0-sequencia";

fn scan_with(jar: &[u8], limits: ScanLimits) -> JarReport {
    let list = SignatureList::builtin().expect("lista");
    scan_jar_bytes(jar, list, &limits).expect("jar")
}

fn issue(kind: IssueKind, nested_jar: Option<&str>, file: &str) -> ScanIssue {
    ScanIssue {
        kind,
        nested_jar: nested_jar.map(str::to_owned),
        file: Some(file.to_owned()),
    }
}

#[test]
fn nao_e_um_zip() {
    let list = SignatureList::builtin().expect("lista");
    for bytes in [&b""[..], b"PK\x03\x04", b"nada aqui"] {
        let result = scan_jar_bytes(bytes, list, &ScanLimits::default());
        assert!(matches!(result, Err(Error::InvalidArchive { .. })));
    }
}

#[test]
fn embutido_fundo_demais_nao_e_aberto_e_e_avisado() {
    let mut inner = mod_jar(&stage0_class("192.0.2.1"));
    for _ in 0..3 {
        inner = nested(&inner);
    }
    assert!(rule_ids(&scan(&inner)).contains(&SIGNAL));
    let report = scan(&nested(&inner));
    assert!(!report.has_known_signal());
    let at = ["META-INF/jars/dentro.jar"; 3].join("!/");
    assert_eq!(
        report.issues,
        [issue(
            IssueKind::TooDeep,
            Some(&at),
            "META-INF/jars/dentro.jar"
        )]
    );
}

#[test]
fn zip_bomb_para_no_limite() {
    // 40 MB de zeros comprimem para uns 40 KB; o que o zip declara não importa.
    let zeros = vec![0u8; 40 * 1024 * 1024];
    let bomb = jar(&[("dados.jar.class", &zeros), ("depois.class", b"x")]);
    let report = scan(&bomb);
    assert_eq!(
        report.issues,
        [
            issue(IssueKind::UnreadableFile, None, "dados.jar.class"),
            issue(IssueKind::UnreadableClass, None, "depois.class"),
        ],
        "uma classe não tem 40 MB"
    );

    let mut hidden = b"PK\x03\x04".to_vec();
    hidden.extend(&zeros);
    let report = scan_with(
        &jar(&[("interno", &hidden), ("depois.class", b"x")]),
        ScanLimits {
            max_unpacked_bytes: 1024 * 1024,
            ..ScanLimits::default()
        },
    );
    assert_eq!(
        report.issues,
        [issue(IssueKind::SizeLimit, None, "interno")],
        "parou ali"
    );
}

#[test]
fn a_soma_dos_embutidos_conta_para_o_limite() {
    let inner = mod_jar(&clean_class());
    let many: Vec<(String, &[u8])> = (0..10)
        .map(|i| (format!("META-INF/jars/{i}.jar"), inner.as_slice()))
        .collect();
    let many: Vec<(&str, &[u8])> = many.iter().map(|(n, b)| (n.as_str(), *b)).collect();
    let report = scan_with(
        &jar(&many),
        ScanLimits {
            max_unpacked_bytes: u64::try_from(inner.len()).expect("u64") * 4,
            ..ScanLimits::default()
        },
    );
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].kind, IssueKind::SizeLimit);
}

#[test]
fn limite_de_arquivos_conta_so_o_que_e_lido() {
    let class = clean_class();
    let files: [(&str, &[u8]); 5] = [
        ("a.png", b"1"),
        ("b.json", b"2"),
        ("A.class", &class),
        ("B.class", &class),
        ("C.class", &class),
    ];
    let limits = |max_entries| ScanLimits {
        max_entries,
        ..ScanLimits::default()
    };
    assert_eq!(scan_with(&jar(&files), limits(3)).issues, []);
    assert_eq!(
        scan_with(&jar(&files), limits(2)).issues,
        [issue(IssueKind::EntryLimit, None, "C.class")]
    );
}

#[test]
fn regra_repetida_e_contada_sem_encher_o_resultado() {
    let class = ClassGen::new(MOD_CLASS)
        .method("a")
        .call_like("java/lang/Runtime.exec")
        .build();
    let names: Vec<String> = (0..50).map(|i| format!("c/C{i}.class")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &class[..])).collect();
    let report = scan(&jar(&files));
    assert_eq!(report.findings.len(), 20);
    assert_eq!(report.omitted, 30);
}

#[test]
fn classe_e_jar_escondidos_no_nome() {
    let class = stage0_class("192.0.2.1");
    let inner = mod_jar(&class);
    let files: [(&str, &[u8]); 4] = [
        // A JVM carrega `Mod.class/`, que os programas de zip mostram como pasta.
        ("com/exemplo/Mod.class/", &class),
        ("dados/config", &class),
        ("dados/lib.dat", &inner),
        ("META-INF/outro/lugar.JAR", &inner),
    ];
    for file in files {
        let report = scan(&jar(&[file]));
        assert!(rule_ids(&report).contains(&SIGNAL), "{}", file.0);
        assert_eq!(report.issues, [], "{}", file.0);
    }
    // Uma pasta com nome de classe não é um problema.
    assert_eq!(scan(&jar(&[("x.class/", b"")])).issues, []);
}

#[test]
fn embutido_e_classe_ilegiveis_viram_aviso() {
    let class = clean_class();
    let half = &class[..class.len() / 3];
    let report = scan(&jar(&[
        ("META-INF/jars/ruim.jar", b"nada"),
        ("Cortada.class", half),
        ("Outra.class", b"texto"),
    ]));
    assert_eq!(
        report.issues,
        [
            issue(IssueKind::UnreadableJar, None, "META-INF/jars/ruim.jar"),
            issue(IssueKind::UnreadableClass, None, "Cortada.class"),
            issue(IssueKind::UnreadableClass, None, "Outra.class"),
        ]
    );
}

#[test]
fn avisos_demais_sao_cortados_mas_o_do_limite_fica() {
    let names: Vec<String> = (0..80).map(|i| format!("{i}.class")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    let report = scan_with(
        &jar(&files),
        ScanLimits {
            max_entries: 70,
            ..ScanLimits::default()
        },
    );
    assert_eq!(report.issues.len(), 51);
    assert_eq!(report.issues[50].kind, IssueKind::EntryLimit);
}

/// Classe com um `tableswitch` ou `lookupswitch` que declara dois bilhões de casos: o `cafebabe`
/// reservaria a memória antes de ler.
#[test]
fn switch_gigante_nao_pede_memoria() {
    for table in [
        // tableswitch: padrão, de 0 a 2^31-2.
        &[
            0xAA, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x7F, 0xFF, 0xFF, 0xFE,
        ][..],
        // lookupswitch: padrão e 2^31-1 pares.
        &[0xAB, 0, 0, 0, 0, 0, 0, 0, 0x7F, 0xFF, 0xFF, 0xFF],
    ] {
        let class = ClassGen::new(MOD_CLASS)
            .method("a")
            .raw(table)
            .method("b")
            .text("http://85.217.144.130/")
            .hidden_text("https://exemplo.invalid/")
            .build();
        let report = scan(&mod_jar(&class));
        // O que está no constant pool é visto do mesmo jeito; só o método não se sabe.
        assert!(rule_ids(&report).contains(&"fractureiser-enderecos"));
        assert_eq!(report.findings[0].method, None);
        assert_eq!(
            report.issues,
            [issue(
                IssueKind::UnreadableClass,
                None,
                "com/exemplo/Mod.class"
            )]
        );
    }
}

#[test]
fn trecho_com_quebras_e_lixo_fica_em_uma_linha() {
    let text = format!(
        "{}\nhttp://85.217.144.130/\u{1}\t{}",
        "a".repeat(5000),
        "b".repeat(5000)
    );
    let class = ClassGen::new(MOD_CLASS).method("a").text(&text).build();
    let report = scan(&mod_jar(&class));
    let excerpt = &report.findings[0].excerpt;
    assert!(excerpt.contains("85.217.144.130"));
    assert!(excerpt.chars().count() < 200);
    assert!(!excerpt.chars().any(char::is_control));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Qualquer classe estragada termina sem pânico.
    #[test]
    fn classe_estragada_nunca_derruba(
        flips in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..12),
        cut in any::<prop::sample::Index>(),
        truncate in any::<bool>(),
    ) {
        let mut class = stage0_class("192.0.2.1");
        for (at, value) in flips {
            let at = at.index(class.len() - 8) + 8;
            class[at] = value;
        }
        if truncate {
            class.truncate(cut.index(class.len()));
        }
        scan(&mod_jar(&class));
    }

    /// Qualquer jar estragado termina com um resultado ou com o erro de arquivo inválido.
    #[test]
    fn jar_estragado_nunca_derruba(
        flips in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..12),
    ) {
        let mut bytes = nested(&mod_jar(&stage0_class("192.0.2.1")));
        for (at, value) in flips {
            let at = at.index(bytes.len());
            bytes[at] = value;
        }
        let list = SignatureList::builtin().expect("lista");
        let result = scan_jar_bytes(&bytes, list, &ScanLimits::default());
        let expected = matches!(result, Ok(_) | Err(Error::InvalidArchive { .. }));
        prop_assert!(expected);
    }
}
