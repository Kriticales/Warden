//! Jars feitos para enganar ou travar a leitura, mas que o Java aceita. Cada caso veio da revisão
//! da W-01 ou foi conferido no Java 21 com uma classe que só imprime um texto (ADR-0301).

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

mod common;

use common::classgen::ClassGen;
use common::zipraw::Member;
use common::{
    MOD_CLASS, clean_class, issues, jar, mod_jar, nested, rule_ids, scan, scan_with, stage0_class,
    zipgen,
};
use warden_security::{IssueKind, Origin, Outcome, ScanIssue, ScanLimits};

const CLASS_FILE: &str = "com/exemplo/Mod.class";
const SEQUENCE: &str = "fractureiser-estagio0-sequencia";
const ADDRESS: &str = "fractureiser-enderecos";
const HOST: &str = "85.217.144.130";

/// Uma anotação com etiqueta de valor inválida. A JVM ignora o atributo inteiro.
const BROKEN_ANNOTATION: [u8; 9] = [0, 1, 0, 1, 0, 1, 0, 1, b'!'];

/// O jar é lido até o fim e o endereço conhecido aparece.
#[track_caller]
fn sees_address(jar: &[u8]) {
    let report = scan(jar);
    assert_eq!(issues(&report), []);
    assert!(rule_ids(&report).contains(&ADDRESS), "{report:?}");
}

fn address_class() -> ClassGen {
    ClassGen::new(MOD_CLASS).method("a").text(HOST)
}

// Achado 1: a leitura não desce por recursão.
#[test]
fn code_dentro_de_code_nao_estoura_a_pilha() {
    // De dentro para fora: pilha, variáveis, uma instrução, sem exceções e um atributo.
    let mut levels = Vec::new();
    let level = 8 + 1 + 4;
    let depth: u32 = 200_000;
    let name = [0, 1]; // o primeiro texto do pool é "Code"
    for index in (0..depth).rev() {
        levels.extend([0, 1, 0, 1, 0, 0, 0, 1, 0xB1, 0, 0]);
        levels.extend(u16::from(index > 0).to_be_bytes());
        if index > 0 {
            levels.extend(name);
            levels.extend((index * level + (index - 1) * 6).to_be_bytes());
        }
    }
    let class = ClassGen::new(MOD_CLASS)
        .unused_texts([b"Code".to_vec()])
        .method("a")
        .attribute("RuntimeVisibleAnnotations", &BROKEN_ANNOTATION)
        .attribute("Code", &levels)
        .method("b")
        .hidden_text(HOST)
        .build();
    sees_address(&mod_jar(&class));
}

// Achado 2: a JVM não confere o CRC, nem o tamanho declarado.
#[test]
fn crc_errado_nao_esconde_a_classe() {
    let jar = mod_jar(&address_class().build());
    sees_address(&zipgen::wrong_crc(jar.clone(), CLASS_FILE));
    let inner = zipgen::wrong_crc(nested(&jar), "META-INF/jars/dentro.jar");
    sees_address(&inner);
}

#[test]
fn tamanho_declarado_errado_nao_esconde_a_classe() {
    let jar = mod_jar(&address_class().build());
    sees_address(&zipgen::declared_size(jar.clone(), CLASS_FILE, 10));
    sees_address(&zipgen::declared_size(jar, CLASS_FILE, 1 << 30));
}

#[test]
fn compressao_quebrada_depois_da_classe_nao_a_esconde() {
    // O Java 21 recusa este arquivo; olhar o que saiu é precaução com outros leitores.
    let class = address_class().build();
    let mut broken = common::deflate_open(&class);
    broken.extend([0xFF; 4]);
    let stored = common::stored_jar(&[(CLASS_FILE, &broken)]);
    let report = scan(&zipgen::method(stored, CLASS_FILE, 8));
    assert!(rule_ids(&report).contains(&ADDRESS));
    assert_eq!(
        issues(&report),
        [(IssueKind::UnreadableFile, CLASS_FILE.to_owned())]
    );
}

#[test]
fn diretorio_do_zip_e_lido_como_o_java_le() {
    let class = address_class().build();
    let real = jar(&[("a.txt", b"nada"), (CLASS_FILE, &class)]);
    sees_address(&zipgen::declared_count(real.clone(), 1));

    let noise: Vec<u8> = (0..8192u32)
        .map(|i| i.wrapping_mul(2_654_435_761).to_be_bytes()[0])
        .collect();
    let decoy = jar(&[("isca.png", &noise)]);
    // Quem lê em sequência vê o arquivo da isca, que não está no diretório de verdade.
    let warning = [(IssueKind::AmbiguousArchive, "isca.png")];
    sees_address_and_warns(&zipgen::decoy_directory(&real, &decoy), &warning);

    let one = jar(&[(CLASS_FILE, &class)]);
    sees_address(&zipgen::wide(&one));
    sees_address_and_warns(&zipgen::decoy_directory_64(&one, &decoy), &warning);
}

#[test]
fn o_que_ha_em_volta_do_zip_nao_o_esconde() {
    let real = mod_jar(&address_class().build());
    let before = [b"#!/bin/sh\nexit\n".as_slice(), &real].concat();
    sees_address(&before);
    let after = [real.as_slice(), &[b'x'; 500]].concat();
    sees_address(&after);
    // O Java lê o fim em blocos, e acha um pouco além do maior comentário possível.
    let far = [real.as_slice(), &vec![0; 65_600]].concat();
    sees_address(&far);
    // Uma marca de fim solta no lixo não aponta para um diretório.
    let marked = [real.as_slice(), b"PK\x05\x06", &[0xFF; 40]].concat();
    sees_address(&marked);
}

/// O diretório aponta para um lugar que não tem um arquivo.
#[test]
fn arquivo_que_nao_esta_onde_o_diretorio_diz_e_avisado() {
    let jar = zipgen::moved(mod_jar(&address_class().build()), CLASS_FILE, 1);
    sees_address_and_warns(
        &jar,
        &[
            (IssueKind::UnreadableFile, CLASS_FILE),
            (IssueKind::AmbiguousArchive, CLASS_FILE),
        ],
    );
}

// Achado 3: nenhuma classe fica sem ser olhada só pelo tamanho.
#[test]
fn classe_com_mais_de_16_mb_e_lida() {
    let padding = (0..300u32).map(|index| {
        let mut text = vec![b'a'; 60_000];
        text.extend(index.to_string().as_bytes());
        text
    });
    let class = ClassGen::new(MOD_CLASS)
        .unused_texts(padding)
        .method("a")
        .hidden_text(HOST)
        .build();
    assert!(class.len() > 17 * 1024 * 1024);
    sees_address(&mod_jar(&class));
}

// Achado 5: a JVM recusa método com mais de 65.535 bytes de código.
#[test]
fn metodo_grande_demais_e_recusado_e_avisado() {
    let method = |size: usize| {
        let class = ClassGen::new(MOD_CLASS)
            .method("a")
            .raw(&vec![0; size - 1]) // `nop`; o `return` vem depois
            .method("b")
            .hidden_text(HOST)
            .build();
        scan(&mod_jar(&class))
    };
    let largest = method(65_535);
    assert_eq!(issues(&largest), []);
    let too_large = method(65_536);
    assert_eq!(
        issues(&too_large),
        [(IssueKind::UnreadableClass, CLASS_FILE.to_owned())]
    );
    // Os outros métodos continuam sendo lidos.
    for report in [&largest, &too_large] {
        assert!(rule_ids(report).contains(&ADDRESS));
    }
}

// Achado 6: o que a JVM ignora não desliga a leitura das instruções.
#[test]
fn atributo_que_a_jvm_ignora_nao_desliga_a_leitura() {
    for name in [
        "RuntimeVisibleAnnotations",
        "RuntimeInvisibleTypeAnnotations",
        "AnnotationDefault",
        "Record",
        "QualquerCoisa",
    ] {
        let class = ClassGen::new(MOD_CLASS)
            .method("a")
            .attribute(name, &BROKEN_ANNOTATION)
            .hidden_text(HOST)
            .build();
        sees_address(&mod_jar(&class));
    }
}

// Textos com letras comuns gravadas em 2 ou 3 bytes: a JVM aceita até a versão 47.
#[test]
fn texto_com_letras_alongadas_e_visto() {
    let two: Vec<u8> = HOST
        .bytes()
        .flat_map(|b| [0xC0 | (b >> 6), 0x80 | (b & 0x3F)])
        .collect();
    let three: Vec<u8> = HOST
        .bytes()
        .flat_map(|b| [0xE0, 0x80 | (b >> 6), 0x80 | (b & 0x3F)])
        .collect();
    for text in [two, three] {
        let class = ClassGen::new(MOD_CLASS).version(47, 0);
        let report = scan(&mod_jar(&class.method("a").raw_text(&text).build()));
        assert!(rule_ids(&report).contains(&ADDRESS));
        assert_eq!(common::found(&report)[0].excerpt, HOST);
    }
}

// Achado 4: o trabalho é proporcional ao que o jar tem.
#[test]
fn texto_e_chamada_repetidos_sao_olhados_uma_vez() {
    let long = "a".repeat(65_000);
    for class in [
        ClassGen::new(MOD_CLASS).same_text(&long, 60_000),
        ClassGen::new(MOD_CLASS).same_call(&long, "metodo", 60_000),
    ] {
        let jar = mod_jar(&class.method("a").text(HOST).build());
        let report = scan_with(
            &jar,
            ScanLimits {
                max_work: 8 * 1024 * 1024,
                ..ScanLimits::default()
            },
        );
        assert_eq!(issues(&report), []);
        assert!(rule_ids(&report).contains(&ADDRESS));
    }
}

#[test]
fn muitos_vetores_custam_so_o_que_foi_preenchido() {
    // Uma posição lá no fim, e um vetor novo em seguida, dez mil vezes.
    let mut class = ClassGen::new(MOD_CLASS);
    for method in 0..5 {
        class = class.method(&format!("m{method}"));
        for _ in 0..6_000 {
            class = class.int(16_383).int(65).raw(&[0x54, 0xBC, 8]);
        }
    }
    let class = class.method("fim").hidden_text(HOST).build();
    sees_address(&mod_jar(&class));
}

#[test]
fn leitura_que_falha_e_entradas_sobrepostas_descontam_do_limite() {
    // Vinte arquivos com o mesmo conteúdo de 10 MB que não é um zip, com o CRC errado.
    let zeros = vec![0u8; 10 * 1024 * 1024];
    let one = zipgen::wrong_crc(jar(&[("00000x.class", &zeros)]), "00000x.class");
    let many = zipgen::repeated(&one, "00000x.class", 20);
    let limits = ScanLimits {
        max_unpacked_bytes: 35 * 1024 * 1024,
        ..ScanLimits::default()
    };
    let kinds: Vec<IssueKind> = issues(&scan_with(&many, limits))
        .into_iter()
        .map(|(kind, _)| kind)
        .collect();
    assert_eq!(
        kinds,
        [
            IssueKind::UnreadableClass,
            IssueKind::UnreadableClass,
            IssueKind::UnreadableClass,
            // Do quarto saíram 5 MB, e o que saiu é olhado.
            IssueKind::UnreadableClass,
            IssueKind::SizeLimit,
        ]
    );
}

// Terceira revisão, achado 2: 8 MB assim ocupavam o Warden por três minutos e meio.
#[test]
fn campo_extra_de_cada_cabecalho_descontam_do_limite() {
    // Mil cabeçalhos seguidos, todos com um campo extra de 64 KB, que é o resto do jar.
    let header = Member {
        extra_size: Some(u16::MAX),
        ..Member::default()
    };
    let inner = [header.local().repeat(1_000), vec![0; 70_000]].concat();
    let limits = ScanLimits {
        max_work: 32 * 1024 * 1024,
        ..ScanLimits::default()
    };
    let report = scan_with(&jar(&[("dentro.jar", &inner)]), limits);
    let kinds: Vec<IssueKind> = issues(&report).into_iter().map(|(kind, _)| kind).collect();
    assert_eq!(kinds, [IssueKind::UnreadableJar, IssueKind::WorkLimit]);
}

#[test]
fn o_teto_de_trabalho_para_a_leitura_e_e_avisado() {
    let report = scan_with(
        &nested(&mod_jar(&stage0_class(HOST))),
        ScanLimits {
            max_work: 5_000,
            ..ScanLimits::default()
        },
    );
    let kinds: Vec<IssueKind> = issues(&report).into_iter().map(|(kind, _)| kind).collect();
    assert_eq!(kinds, [IssueKind::WorkLimit]);
}

// Achado 9: o conteúdo diz o que é, não o nome.
#[test]
fn jar_e_classe_com_nome_de_recurso_sao_lidos() {
    let class = stage0_class(HOST);
    let inner = mod_jar(&class);
    for name in ["assets/x.png", "dados/x.json", "LICENSE", "x.class"] {
        let report = scan(&jar(&[(name, &inner), ("Limpa.class", &clean_class())]));
        assert!(rule_ids(&report).contains(&SEQUENCE), "{name}");
        assert_eq!(issues(&report), [], "{name}");
    }
    for name in ["assets/x.png", "x.ogg"] {
        assert!(rule_ids(&scan(&jar(&[(name, &class)]))).contains(&SEQUENCE));
    }
}

/// O jar mostra uma coisa a um leitor e outra a outro: o Warden vê as duas e avisa.
#[track_caller]
fn sees_address_and_warns(jar: &[u8], warnings: &[(IssueKind, &str)]) {
    let report = scan(jar);
    assert!(rule_ids(&report).contains(&ADDRESS), "{report:?}");
    let expected: Vec<_> = warnings
        .iter()
        .map(|(kind, file)| (*kind, (*file).to_owned()))
        .collect();
    assert_eq!(issues(&report), expected);
}

// Segunda revisão, achado 1: o `ZipFile` e o `zipfs` escolhem fins diferentes.
#[test]
fn jar_com_dois_diretorios_e_lido_pelos_dois() {
    let hidden = mod_jar(&address_class().build());
    let clean = mod_jar(&clean_class());
    let ambiguous = [(IssueKind::AmbiguousArchive, "")];
    for jar in [
        zipgen::two_ends(&hidden, &clean),
        zipgen::two_ends(&clean, &hidden),
    ] {
        sees_address_and_warns(&jar, &ambiguous);
        sees_address_and_warns(&nested(&jar), &ambiguous);
    }
    // Sem nada da lista, também não é um jar limpo.
    let report = scan(&zipgen::two_ends(&clean, &clean));
    assert_eq!(report.outcome(Origin::Official), Outcome::NotFullyRead);
}

/// O `zipfs` do Java 21 abre este arquivo, e o `ZipFile`, não.
#[test]
fn arquivo_sem_a_marca_e_lido_e_avisado() {
    let jar = zipgen::unmarked(mod_jar(&address_class().build()), CLASS_FILE);
    sees_address_and_warns(&jar, &[(IssueKind::UnreadableFile, CLASS_FILE)]);
}

// Achado 4: o Java abre um zip com qualquer coisa antes dele.
#[test]
fn zip_dentro_de_um_recurso_e_lido_mesmo_com_outra_coisa_antes() {
    let inner = mod_jar(&address_class().build());
    // Um zip vazio, um script, a marca de zip dividido, um recurso grande e uma classe.
    let empty = [&b"PK\x05\x06"[..], &[0; 18]].concat();
    let large = vec![b'x'; 200_000];
    let class = clean_class();
    for before in [&empty[..], b"#!/bin/sh\n", b"PK\x07\x08", &large, &class] {
        let content = [before, &inner].concat();
        for name in ["META-INF/jars/dentro.bin", "dados/x.png"] {
            sees_address(&jar(&[(name, &content)]));
            sees_address(&common::stored_jar(&[(name, &content)]));
        }
    }
    // A classe também continua sendo lida, com um zip limpo num atributo que a JVM ignora.
    let class = address_class().attribute("Outro", &mod_jar(&clean_class()));
    sees_address(&mod_jar(&class.build()));
    // A marca do fim de um zip não faz de um recurso um jar.
    let text = b"um texto com PK\x05\x06 no meio, e nada mais";
    let report = scan(&jar(&[("leia.txt", text)]));
    assert_eq!(report.outcome(Origin::Official), Outcome::NothingFound);
}

// Segunda revisão, achado 2: o Fabric lê os jars embutidos em sequência.
#[test]
fn arquivo_fora_do_diretorio_e_lido_e_avisado() {
    const HIDDEN: &str = "META-INF/jars/dentro.jar";
    let mal = mod_jar(&address_class().build());
    let unlisted = zipgen::unlisted(nested(&mal), HIDDEN);
    let warning = [(IssueKind::AmbiguousArchive, HIDDEN)];
    sees_address_and_warns(&unlisted, &warning);
    sees_address_and_warns(&nested(&unlisted), &warning);
    // Também depois de um prefixo, e uma classe comprimida.
    sees_address_and_warns(&[b"#!".as_slice(), &unlisted].concat(), &warning);
    let class = zipgen::unlisted(mal.clone(), CLASS_FILE);
    sees_address_and_warns(&class, &[(IssueKind::AmbiguousArchive, CLASS_FILE)]);

    // Sem diretório nenhum, o jar de dentro não abre, mas os que ele leva são lidos.
    let padding = vec![b'x'; 70_000];
    let headless = common::stored_jar(&[(HIDDEN, &mal), ("fim.txt", &padding)]);
    let headless = zipgen::without_directory(&headless);
    sees_address_and_warns(&nested(&headless), &[(IssueKind::UnreadableJar, HIDDEN)]);
}

/// Um nome de arquivo pode ter qualquer byte, e o do aviso vai para a tela.
#[test]
fn nome_no_aviso_nao_tem_caracteres_de_controle() {
    let class = address_class().build();
    let hidden = Member::new("a\0b\x1b[31m\u{202E}\n.jar", &class);
    let inner = [hidden.local(), mod_jar(&clean_class())].concat();
    for jar in [inner.clone(), jar(&[("x\r\n\t.jar", &inner)])] {
        let report = scan(&jar);
        let named = |issue: &ScanIssue| issue.file.as_deref() == Some("a b [31m  .jar");
        assert!(report.reading.issues().iter().any(named), "{report:?}");
        let shown = serde_json::to_string(&report).expect("JSON");
        assert!(!shown.contains("\\u") && !shown.contains("\\n") && !shown.contains("\\r"));
    }
}

/// O nome de um arquivo fora do diretório também passa pelas regras de caminho.
#[test]
fn caminho_fora_do_diretorio_e_conferido() {
    const NAME: &str = "com/silentraven/A.class";
    let jar = jar(&[("a.txt", b"nada"), (NAME, &clean_class())]);
    let report = scan(&zipgen::unlisted(jar, NAME));
    assert!(rule_ids(&report).contains(&"ladroes-de-conta-classes"));
}

#[test]
fn arquivo_que_o_cabecalho_descreve_de_outro_jeito_e_lido_dos_dois() {
    let inner = mod_jar(&address_class().build());
    let outer = common::stored_jar(&[("dados.bin", &inner), ("b.txt", b"nada")]);
    let warning = [(IssueKind::AmbiguousArchive, "dados.bin")];
    // O diretório mostra só o começo, um texto que não é zip.
    let cut = common::stored_jar(&[("dados.bin", &[b"texto".as_slice(), &inner].concat())]);
    sees_address_and_warns(&zipgen::listed_size(cut, "dados.bin", 5), &warning);
    // O mesmo com uma classe comprimida: quem lê em sequência acha o fim dela sozinho.
    let class = mod_jar(&address_class().build());
    sees_address_and_warns(
        &zipgen::listed_size(class, CLASS_FILE, 9),
        &[
            (IssueKind::UnreadableFile, CLASS_FILE),
            (IssueKind::AmbiguousArchive, CLASS_FILE),
        ],
    );
    // O diretório dá outro nome a ele.
    let renamed = zipgen::listed_name(outer.clone(), "dados.bin", "outro.bin");
    sees_address_and_warns(&renamed, &warning);
    // O diretório o dá como comprimido.
    sees_address_and_warns(
        &zipgen::listed_method(outer, "dados.bin", 8),
        &[
            (IssueKind::UnreadableFile, "dados.bin"),
            (IssueKind::AmbiguousArchive, "dados.bin"),
        ],
    );
}

/// Um registro do diretório que cobre outro arquivo só o explica se o cabeçalho dele diz o mesmo.
#[test]
fn registro_errado_do_diretorio_nao_esconde_o_arquivo_seguinte() {
    let class = address_class().build();
    let zip = common::stored_jar(&[("a.txt", b"nada"), (CLASS_FILE, &class)]);
    let warning = [(IssueKind::AmbiguousArchive, CLASS_FILE)];
    // Os dois registros apontam para o primeiro arquivo, e só um deles acaba onde ele acaba.
    let same_place = zipgen::moved(zip.clone(), CLASS_FILE, 0);
    let unreadable = [(IssueKind::UnreadableClass, CLASS_FILE), warning[0]];
    sees_address_and_warns(&same_place, &unreadable);
    // Um registro só, que vai até o fim da classe.
    let alone = zipgen::unlisted(zip.clone(), CLASS_FILE);
    let size = 4 + 30 + CLASS_FILE.len() + class.len();
    let covering = zipgen::listed_size(alone, "a.txt", size);
    let warning = [(IssueKind::AmbiguousArchive, "a.txt")];
    sees_address_and_warns(&covering, &warning);
}

/// O conteúdo de um jar embutido tem marcas de arquivo, comprimido ou não. Não é nada fora do
/// diretório.
#[test]
fn jar_embutido_comum_nao_e_ambiguo() {
    let mut inner = mod_jar(&address_class().build());
    for name in ["META-INF/jars/a.jar", "META-INF/jars/a.bin"] {
        inner = common::jar_unreduced(&[(name, &inner), ("b.txt", b"nada")]);
        sees_address(&inner);
    }
}

// Achado 5: o que já tinha aparecido na classe em que o teto estourou não se perde.
#[test]
fn teto_no_meio_de_uma_classe_guarda_os_achados() {
    let padding = (0..20u32).map(|index| {
        let mut text = vec![b'a'; 60_000];
        text.extend(index.to_string().as_bytes());
        text
    });
    let in_texts = padding.fold(
        ClassGen::new(MOD_CLASS).method("a").text(HOST),
        |class, text| class.raw_text(&text),
    );
    let mut in_methods = ClassGen::new(MOD_CLASS).method("a").hidden_text(HOST);
    for method in 0..40 {
        let full = vec![0; 60_000];
        in_methods = in_methods.method(&format!("m{method}")).raw(&full);
    }
    let last_method = in_methods.method("z").text("fim").build();
    for (class, max_work) in [(in_texts.build(), 5_000_000), (last_method, 8_500_000)] {
        let limits = |max_work| ScanLimits {
            max_work,
            ..ScanLimits::default()
        };
        let report = scan_with(&mod_jar(&class), limits(max_work));
        assert!(rule_ids(&report).contains(&ADDRESS), "{report:?}");
        let limit = (IssueKind::WorkLimit, CLASS_FILE.to_owned());
        assert_eq!(issues(&report), [limit]);
        // Com mais trabalho, lê tudo: o teto estourou mesmo no meio da classe.
        assert_eq!(
            issues(&scan_with(&mod_jar(&class), limits(max_work * 4))),
            []
        );
    }
}
