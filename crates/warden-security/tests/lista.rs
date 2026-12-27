//! O formato da lista de sinais: o que é aceito e o que é recusado, com o motivo.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

use warden_security::rules::Pattern;
use warden_security::{Error, Level, SignatureList};

const HEAD: &str = "formato = 1\ndata = \"2026-01-31\"\n";

fn rule(id: &str, body: &str) -> String {
    format!(
        "[[regra]]\nid = \"{id}\"\nnivel = \"atencao\"\ndescricao = \"Algo\"\n\
         fonte = \"https://exemplo.invalid/caso\"\n{body}\n"
    )
}

fn refused(text: &str) -> String {
    match SignatureList::parse(text) {
        Err(Error::InvalidList(why)) => why,
        other => panic!("esperava recusa: {other:?}"),
    }
}

#[test]
fn lista_embutida() {
    let list = SignatureList::builtin().expect("lista");
    assert!(list.version().starts_with(list.date()));
    let rule = list.rule("fractureiser-estagio0-sequencia").expect("regra");
    assert_eq!(rule.level, Level::KnownSignal);
    assert_eq!(list.rule("nao-existe").map(|r| &r.id), None);
    assert!(list.rules().iter().all(|r| !r.description.ends_with('.')));
}

#[test]
fn qualquer_mudanca_na_lista_muda_a_versao() {
    let one = format!("{HEAD}{}", rule("a", "textos = [[\"texto\"]]"));
    let two = one.replace("Algo", "Outra coisa");
    let version = |text: &str| {
        SignatureList::parse(text)
            .expect("lista")
            .version()
            .to_owned()
    };
    assert_ne!(version(&one), version(&two));
    assert_eq!(version(&one), version(&one));
}

#[test]
fn os_tres_jeitos_de_reconhecer_um_texto() {
    let body = "textos = [['parte', { exato = 'inteiro' }, { regex = '^a+$', exemplo = 'aaaa' }]]";
    let list = SignatureList::parse(&format!("{HEAD}{}", rule("a", body))).expect("lista");
    let texts = &list.rules()[0].texts[0];
    assert_eq!(texts[0], Pattern::Contains("parte".into()));
    let examples: Vec<_> = texts.iter().map(Pattern::example).collect();
    assert_eq!(examples, ["parte", "inteiro", "aaaa"]);
}

#[test]
fn recusas_dizem_o_motivo() {
    let ok = "textos = [['texto']]";
    let with = |body: &str| format!("{HEAD}{}", rule("a", body));
    let hash = "a".repeat(64);
    let cases = [
        ("isto não é TOML".to_owned(), "TOML"),
        (HEAD.replace("= 1", "= 9"), "formato 9"),
        (HEAD.replace("2026-01-31", "31/01/2026"), "AAAA-MM-DD"),
        (
            format!("{HEAD}{}{}", rule("a", ok), rule("a", ok)),
            "ID repetido",
        ),
        (format!("{HEAD}{}", rule("Nome Ruim", ok)), "kebab-case"),
        (with(ok).replace("Algo", " "), "sem descrição"),
        (with(ok).replace("https", "http"), "https"),
        (with(ok).replace("atencao", "grave"), "grave"),
        (with(&format!("{ok}\ncor = 'azul'")), "cor"),
        (with(""), "um tipo de padrão"),
        (
            with(&format!("{ok}\narquivos_sha256 = ['{hash}']")),
            "um tipo de padrão",
        ),
        (with("textos = [[]]"), "lista vazia"),
        (with("chamadas = [[]]"), "lista vazia"),
        (with("textos = [['abc']]"), "curto demais"),
        (with("chamadas = [['semDono']]"), "semDono"),
        (with("sequencia = ['com.pontos.Classe.metodo']"), "pontos"),
        (
            with("textos = [[{ regex = '(', exemplo = 'aaaa' }]]"),
            "regex",
        ),
        (
            with("textos = [[{ regex = '^b', exemplo = 'aaaa' }]]"),
            "não casa",
        ),
        (
            with("textos = [[{ regex = 'a', exemplo = 'aaaa', exceto = 'aa' }]]"),
            "não casa",
        ),
        (with("arquivos_sha256 = ['abc']"), "inválido"),
        (
            with(&format!("arquivos_sha1 = ['{}']", "A".repeat(40))),
            "inválido",
        ),
    ];
    for (text, why) in cases {
        let message = refused(&text);
        assert!(message.contains(why), "{why:?} não está em {message:?}");
    }
}
