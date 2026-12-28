//! Jars em que os leitores do Java não concordam, montados campo a campo (tabela da ADR-0301).
//!
//! Cada jar foi aberto de verdade, com uma classe que só imprime um texto, no Java que o teste diz: ali
//! ela carrega. O diretório, lido do jeito comum, só mostra `x`.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

mod common;

use common::classgen::ClassGen;
use common::zipraw::{Member, SEE_64, crc32, end, end_64, extra, long, zip, zip64};
use common::{MOD_CLASS, clean_class, issues, mod_jar, nested, rule_ids, scan};
use warden_security::{IssueKind, Origin, Outcome};

const ADDRESS: &str = "fractureiser-enderecos";
const MAIN: &str = "Main.class";
/// O que vem antes do conteúdo de um arquivo chamado `x`.
const X_HEADER: usize = 31;

fn bad() -> Vec<u8> {
    let class = ClassGen::new(MOD_CLASS).method("a").text("85.217.144.130");
    class.build()
}

/// O endereço aparece, e a leitura avisa que os leitores discordam, uma vez só.
#[track_caller]
fn disagrees(jar: &[u8], file: &str) {
    for jar in [jar.to_vec(), nested(jar)] {
        let report = scan(&jar);
        assert!(rule_ids(&report).contains(&ADDRESS), "{report:?}");
        let warning = (IssueKind::AmbiguousArchive, file.to_owned());
        let warnings = issues(&report);
        let times = warnings.iter().filter(|found| **found == warning).count();
        assert_eq!(times, 1, "{warnings:?}");
    }
}

/// `x`, com `before` bytes e depois o cabeçalho e o conteúdo de `Main.class`.
fn hiding(before: usize, class: &[u8]) -> Vec<u8> {
    [vec![b'p'; before], Member::new(MAIN, class).local()].concat()
}

/// Em sequência (`ZipInputStream` do Java 8, 17, 21 e 25, e o Fabric 0.16.10): com um dos dois tamanhos
/// mandando ver o zip64, valem os dois de lá, e os do último campo.
#[test]
fn zip64_no_cabecalho_do_arquivo() {
    let class = bad();
    let content = hiding(1, &class);
    let whole = zip64(&[content.len(), content.len()]);
    let short = zip64(&[1, 1]);
    let listed = Member::new("x", &content).listed(0);
    for (packed, size, extra) in [
        (Some(SEE_64), None, short.clone()),
        (None, Some(SEE_64), short.clone()),
        (Some(SEE_64), None, [whole.clone(), short.clone()].concat()),
        // Um campo curto demais não conta, e o que vem depois de um campo quebrado também não.
        (
            Some(SEE_64),
            None,
            [short.clone(), zip64(&[content.len()])].concat(),
        ),
        (
            Some(SEE_64),
            None,
            [short.clone(), extra(9, 99, &[]), whole.clone()].concat(),
        ),
        // Um tamanho negativo é um arquivo vazio: o cabeçalho seguinte está logo ali.
        (Some(SEE_64), None, extra(1, 16, &[u64::MAX, u64::MAX])),
    ] {
        let before = usize::from(extra.last() != Some(&0xFF));
        let content = hiding(before, &class);
        let x = Member {
            packed,
            size,
            extra,
            crc: Some(crc32(&content[..before])),
            ..Member::new("x", &content)
        };
        let listed = if before == 0 {
            Member::new("x", &content).listed(0)
        } else {
            listed.clone()
        };
        let local = x.local();
        disagrees(&zip(&local, &[listed], local.len()), "x");
    }
    // Sem nenhum dos dois mandando, o campo não vale nada, e todos leem o arquivo inteiro.
    let x = Member {
        extra: short,
        ..Member::new("x", &content)
    };
    let local = x.local();
    let report = scan(&zip(&local, &[listed], local.len()));
    assert_eq!(report.outcome(Origin::Official), Outcome::NothingFound);
}

/// `x` com a classe escondida a tantos bytes do começo do jar quantos a classe tem, e um `Main.class`
/// de mentira depois.
fn two_mains() -> (Vec<u8>, Vec<u8>, usize) {
    let class = bad();
    let x = Member::new("x", &hiding(class.len() - X_HEADER, &class)).local();
    let fake = vec![0; class.len()];
    let files = [x.clone(), Member::new(MAIN, &fake).local()].concat();
    (files, x, class.len())
}

/// `x` e `Main.class`, com o segundo registro do diretório como `main` o quer.
fn listing(files: &[u8], x: &[u8], main: &Member<'_>, offset: u32) -> Vec<u8> {
    let listed = [
        Member::new("x", &x[X_HEADER..]).listed(0),
        main.listed(offset),
    ];
    zip(files, &listed, files.len())
}

/// `ZipFile` do Java 8 (8u202 e 8u514), o do Forge 1.7.10 a 1.16.5: não lê o tamanho comprimido do que
/// não tem compressão, então o primeiro valor do zip64 vira a posição.
#[test]
fn java_8_tira_outro_valor_do_zip64() {
    let (files, x, size) = two_mains();
    let main = Member {
        packed: Some(SEE_64),
        size: Some(long(size)),
        extra: zip64(&[size, x.len()]),
        ..Member::new(MAIN, &[])
    };
    disagrees(&listing(&files, &x, &main, SEE_64), MAIN);
    // O campo pode dizer que passa do fim.
    let mut past = main.clone();
    past.extra[2] = 99;
    disagrees(&listing(&files, &x, &past, SEE_64), MAIN);
}

/// Também no `ZipFile` do Java 8: o tamanho de um arquivo sem compressão é o outro.
#[test]
fn java_8_le_o_outro_tamanho_do_que_nao_tem_compressao() {
    let class = bad();
    let good = clean_class();
    let clean = Member::new(MAIN, &good);
    let clean = zip(&clean.local(), &[clean.listed(0)], clean.local().len());
    let hidden = Member::new(MAIN, &class);
    let hidden = zip(&hidden.local(), &[hidden.listed(0)], hidden.local().len());
    // `n.jar`, para o Java 8, vai até o fim de `x`, onde acaba o outro jar.
    let inner = Member::new("n.jar", &clean);
    let x = Member::new("x", &hidden);
    let size = clean.len() + x.local().len();
    let listed = Member {
        size: Some(long(size)),
        ..inner.clone()
    };
    let files = [inner.local(), x.local()].concat();
    let listed = [listed.listed(0), x.listed(long(inner.local().len()))];
    disagrees(&zip(&files, &listed, files.len()), "n.jar");
}

/// `zipfs` (Java 8 a 25, conforme o caso): segue pelos campos seguintes do zip64.
#[test]
fn zipfs_junta_os_campos_do_zip64() {
    let (files, x, size) = two_mains();
    let wide = |value| extra(1, 8, &[value]);
    // Um campo vazio, e o valor no seguinte. Quando é o tamanho, lê o `zipfs` do 8; quando é o tamanho
    // comprimido, o `ZipFile` do 8.
    let empty = Member {
        packed: Some(SEE_64),
        size: Some(long(size)),
        extra: [zip64(&[]), zip64(&[size])].concat(),
        ..Member::new(MAIN, &[])
    };
    disagrees(&listing(&files, &x, &empty, long(size)), MAIN);
    let empty = Member {
        packed: Some(long(size)),
        size: Some(SEE_64),
        ..empty
    };
    disagrees(&listing(&files, &x, &empty, long(size)), MAIN);
    // Um campo que manda olhar de novo: do 8 ao 25.
    let again = Member {
        packed: Some(SEE_64),
        size: Some(long(size)),
        extra: [wide(SEE_64.into()), zip64(&[size])].concat(),
        ..empty
    };
    disagrees(&listing(&files, &x, &again, long(size)), MAIN);
}

/// `zipfs` do Java 8, o do Forge 1.13 a 1.16.5: com algo antes do zip, lê os tamanhos do cabeçalho no
/// lugar errado, e o conteúdo começa noutro.
#[test]
fn java_8_le_noutro_lugar_o_zip_com_algo_antes() {
    let class = bad();
    let fake = vec![0; class.len()];
    let main = Member::new(MAIN, &fake);
    let content = [b"1234567", class.as_slice()].concat();
    let x = Member::new("x", &content);
    let files = [main.local(), x.local()].concat();
    let listed = [main.listed(0), x.listed(long(main.local().len()))];
    // No lugar dos tamanhos do nome e do campo extra, a distância até a classe.
    let mut before = [b'#'; 60];
    let distance = MAIN.len() + fake.len() + X_HEADER + 7;
    before[26..30].copy_from_slice(&long(distance).to_le_bytes());
    let jar = zip(&[&before, files.as_slice()].concat(), &listed, files.len());
    disagrees(&jar, MAIN);

    // Com outra coisa antes, um jar comum continua comum.
    let class = mod_jar(&clean_class());
    for before in [&b"#!/bin/sh\nexit\n"[..], &[0; 60], &[b'#'; 60]] {
        let report = scan(&[before, &class].concat());
        assert_eq!(report.outcome(Origin::Official), Outcome::NothingFound);
    }
}

/// Java 8 até a 8u202 (a do launcher oficial é a 8u51): o fim de 64 bits vale mesmo contradizendo o
/// comum, se este mandar olhá-lo; e só se mandar.
#[test]
fn fim_de_64_bits_que_contradiz_o_comum() {
    let class = bad();
    let hidden = Member::new(MAIN, &class);
    // Uma letra antes, para `x` não parecer um zip.
    let from = X_HEADER + 1;
    let directory = hidden.listed(long(from));
    for (count, wide_count) in [([0xFF; 2], 1), ([1, 0], 1)] {
        // Dentro de `x`, a classe, o diretório dela e o fim de 64 bits; o localizador fica no campo
        // extra do único registro do diretório à vista.
        let files = [hidden.local(), directory.clone()].concat();
        let at = from + files.len();
        let start = from + hidden.local().len();
        let [record, locator] = end_64(wide_count, directory.len(), start, at);
        let content = [b"z".to_vec(), files, record].concat();
        let x = Member::new("x", &content);
        let listed = Member {
            extra: [extra(9, 20, &[]), locator].concat(),
            ..x.clone()
        };
        let listed = listed.listed(0);
        let end = end(count, long(listed.len()), long(x.local().len()));
        let jar = [x.local(), listed, end].concat();
        if count == [0xFF; 2] {
            disagrees(&jar, "");
        } else {
            let report = scan(&jar);
            assert_eq!(report.outcome(Origin::Official), Outcome::NothingFound);
        }
    }
}

/// Uma posição negativa aponta para antes do zip; o Java soma, e chega a um arquivo de verdade.
#[test]
fn posicao_negativa_soma_com_o_que_vem_antes() {
    let class = bad();
    let main = Member::new(MAIN, &class);
    let listed = Member {
        extra: extra(1, 8, &[(-60_i64).cast_unsigned()]),
        ..main.clone()
    };
    // O diretório diz que o zip começa no byte 60, onde não há nada.
    let files = [main.local(), vec![0; 60]].concat();
    let jar = zip(&files, &[listed.listed(SEE_64)], files.len() - 60);
    let report = scan(&jar);
    assert!(rule_ids(&report).contains(&ADDRESS), "{report:?}");
    assert_eq!(issues(&report), []);
}

/// O nome em outra codificação (o Java 21 recusa o jar) e o campo extra com outro nome (nenhum leitor do
/// Java o olha) não tiram a classe da vista.
#[test]
fn nome_estranho_nao_esconde_a_classe() {
    let class = bad();
    for name in [
        &b"M\xE1in.class"[..],
        b"M\xC0\xA1in.class",
        b"/Main.class",
        b"Main.class/",
        b"./Main.class",
        b"..\\Main.class",
        b"",
        b"\0",
    ] {
        for flags in [0, 0x800] {
            let main = Member {
                name,
                flags,
                ..Member::new("", &class)
            };
            let report = scan(&zip(&main.local(), &[main.listed(0)], main.local().len()));
            assert!(rule_ids(&report).contains(&ADDRESS), "{report:?}");
        }
    }
    let mut unicode = extra(0x7075, 15, &[]);
    unicode.push(1);
    unicode.extend(crc32(b"x").to_le_bytes());
    unicode.extend(MAIN.as_bytes());
    let named = Member {
        extra: unicode,
        ..Member::new("x", &class)
    };
    let report = scan(&zip(
        &named.local(),
        &[named.listed(0)],
        named.local().len(),
    ));
    assert!(rule_ids(&report).contains(&ADDRESS));
    assert_eq!(issues(&report), []);
}

/// O nome ou o campo extra do cabeçalho dizem passar do fim do jar: o conteúdo não existe.
#[test]
fn nome_ou_campo_extra_que_passa_do_fim_e_avisado() {
    let class = bad();
    let main = Member::new(MAIN, &class);
    for (name_size, extra_size) in [(Some(u16::MAX), None), (None, Some(u16::MAX))] {
        let local = Member {
            name_size,
            extra_size,
            ..main.clone()
        };
        let jar = zip(&local.local(), &[main.listed(0)], local.local().len());
        let report = scan(&jar);
        assert_eq!(report.outcome(Origin::Official), Outcome::NotFullyRead);
    }
}

/// As regras por nome valem para o nome que o carregador vê.
#[test]
fn nome_que_um_leitor_arruma_passa_pelas_regras_de_caminho() {
    let class = clean_class();
    for name in [
        "com/silentraven/A.class",
        "/com/silentraven/A.class",
        "com//silentraven///A.class",
        "META-INF/versions/9/com/silentraven/A.class",
        "/META-INF//versions/21/com/silentraven/A.class",
    ] {
        let main = Member::new(name, &class);
        let report = scan(&zip(&main.local(), &[main.listed(0)], main.local().len()));
        let rules = rule_ids(&report);
        assert!(rules.contains(&"ladroes-de-conta-classes"), "{name}");
    }
}
