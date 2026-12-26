//! Testes da regra "a rede nunca segura a trava do pack" (ADR-0078; ARCHITECTURE §15).
//!
//! Medem a trava, e não o detector: a rede de um comando fica presa num servidor local
//! ([`gate::NetGate`]) e o pack tem de continuar livre para outra escrita e outra leitura.
//!
//! - [`gate`]: o servidor que prende, responde e conta os pedidos;
//! - [`templates`]: os três moldes de caso (usa rede, não usa rede, vai até o fim);
//! - [`support`]: o estado do app apontado para o portão e os packs dos casos;
//! - [`cases`]: um arquivo de casos por assunto;
//! - [`rules`]: a tabela, um arquivo por assunto. Todo comando do app, ferramenta da IA, tipo de
//!   proposta, modo do Testar e objetivo da busca do culpado diz nela como prova que cumpre.
//!
//! Cada caso usa um `AppState` novo, com os caches vazios: com cache vencido o Modrinth devolve
//! o guardado em até 1 s (ADR-0130), a trava sai sozinha e o caso passaria mesmo com o defeito.
//! Nenhum caso pula: sem o packwiz ou sem o Java, falha dizendo como preparar.
//!
//! # Criou ou apagou um comando?
//!
//! O teste `toda_operacao_tem_uma_regra` reprova até a tabela acompanhar. Acrescente ou tire a
//! linha, na ordem alfabética do nome, e rode
//! `cargo nextest run -p warden-app --lib -E 'test(/lock_rule_tests/)'`:
//!
//! - nunca pede a trava do pack: `rules/no_network.rs`, com [`Rule::NoLock`] e o motivo;
//! - pede a trava e não usa rede: `rules/no_network.rs`, com [`Rule::NoNetwork`] e a prova (um
//!   caso, ou o caminho lido quando não dá para chamar o comando);
//! - pede a trava e usa rede: o arquivo do assunto dele, com [`Rule::Phases`] e um caso por fase
//!   de rede, em `cases/<assunto>.rs`.

mod cases;
pub(crate) mod gate;
mod rules;
pub(crate) mod support;
mod templates;

use std::pin::Pin;

use templates::Failure;

/// Como uma linha da tabela prova a regra.
enum Rule {
    /// Nunca pede a trava do pack, com ou sem rede: não tem como violar a regra. O motivo.
    NoLock(&'static str),
    /// Pede a trava e nunca usa a rede.
    NoNetwork { reason: &'static str, proof: Proof },
    /// Pede a trava e usa a rede: uma entrada por fase de rede.
    Phases(&'static [Phase]),
}

enum Proof {
    Case(Case),
    /// O caminho lido no código, quando não dá para chamar o comando num teste.
    Reading(&'static str),
}

enum Phase {
    Proven(Case),
    /// Fase que não dá para apontar para o portão (a rede do motor do jogo). O que foi lido para
    /// saber que a trava está solta.
    ReadOnly(&'static str),
}

type CaseFuture = Pin<Box<dyn Future<Output = Result<(), Failure>> + Send>>;

/// Uma função de [`cases`], pelo caminho dela (`graph::xray_mod`). Quem a roda é o teste dela.
#[derive(Clone, Copy)]
struct Case(&'static str);

/// `case!(graph::xray_mod)`: o [`Case`] da função `cases::graph::xray_mod`. Não compila se ela
/// não existe ou não é um caso.
macro_rules! case {
    ($file:ident :: $function:ident) => {{
        const _: fn() -> $crate::lock_rule_tests::CaseFuture =
            || Box::pin($crate::lock_rule_tests::cases::$file::$function());
        $crate::lock_rule_tests::Case(concat!(stringify!($file), "::", stringify!($function)))
    }};
}
use case;

/// Uma linha: o nome e a regra. O nome é o do comando no registro gerado ou, para o que não é
/// comando, `tool:`, `proposal:`, `test_mode:` ou `bisect_goal:` e o nome.
type Row = (&'static str, Rule);

/// Os casos citados por uma regra.
fn cases_of(rule: &Rule) -> Vec<Case> {
    match rule {
        Rule::NoLock(_) => Vec::new(),
        Rule::NoNetwork { proof, .. } => match proof {
            Proof::Case(case) => vec![*case],
            Proof::Reading(_) => Vec::new(),
        },
        Rule::Phases(phases) => phases
            .iter()
            .filter_map(|phase| match phase {
                Phase::Proven(case) => Some(*case),
                Phase::ReadOnly(_) => None,
            })
            .collect(),
    }
}

mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    use warden_ai::proposals::{ProposalKind, is_proposal};
    use warden_bisect::Goal;

    use super::*;
    use crate::test_session::TestMode;

    /// Os nomes de linha das variantes de um tipo. O `match` não tem `_`: uma variante nova não
    /// compila até entrar aqui, e aí a tabela passa a exigir a linha dela.
    macro_rules! rows_of {
        ($type:ty { $($variant:pat => $row:literal),+ $(,)? }) => {{
            const _: fn(&$type) -> &'static str = |value| match value {
                $($variant => $row),+
            };
            [$($row),+]
        }};
    }

    /// Tudo o que precisa de uma linha.
    fn operations() -> Vec<String> {
        let tools = crate::ai_tools::registry();
        // As ferramentas `propose_*` estão na tabela pelos tipos de proposta.
        let tools = tools.names().filter(|name| !is_proposal(name));
        let proposals = rows_of!(ProposalKind {
            ProposalKind::AddMod { .. } => "proposal:add_mod",
            ProposalKind::RemoveMod { .. } => "proposal:remove_mod",
            ProposalKind::UpdateMod { .. } => "proposal:update_mod",
            ProposalKind::ChangeVersion { .. } => "proposal:change_version",
            ProposalKind::SetSide { .. } => "proposal:set_side",
            ProposalKind::EditConfig { .. } => "proposal:edit_config",
            ProposalKind::TestSettings { .. } => "proposal:test_settings",
            ProposalKind::RunTest => "proposal:run_test",
            ProposalKind::StartBisect => "proposal:start_bisect",
        });
        let modes = rows_of!(TestMode {
            TestMode::Normal => "test_mode:normal",
            TestMode::AsPlayer => "test_mode:as_player",
            TestMode::Performance => "test_mode:performance",
            TestMode::Server => "test_mode:server",
        });
        let goals = rows_of!(Goal {
            Goal::World => "bisect_goal:world",
            Goal::Menu => "bisect_goal:menu",
            Goal::Server => "bisect_goal:server",
        });
        let variants = proposals.into_iter().chain(modes).chain(goals);
        let commands = crate::commands::COMMAND_NAMES.iter().copied();
        commands
            .chain(variants)
            .map(str::to_owned)
            .chain(tools.map(|name| format!("tool:{name}")))
            .collect()
    }

    /// O que está errado na tabela, uma frase por problema. As fases de uma operação podem estar
    /// em mais de um arquivo; as outras regras são exclusivas.
    fn problems(operations: &[String], files: &[(&str, &[Row])]) -> Vec<String> {
        let mut problems = Vec::new();
        let mut rows: BTreeMap<&str, Vec<(&str, &Rule)>> = BTreeMap::new();
        for (file, table) in files {
            for pair in table.windows(2) {
                if pair[0].0 >= pair[1].0 {
                    let (first, second) = (pair[0].0, pair[1].0);
                    problems.push(format!(
                        "rules/{file}.rs: {second} repetido ou fora da ordem alfabética, depois \
                         de {first}"
                    ));
                }
            }
            for (name, rule) in *table {
                rows.entry(name).or_default().push((file, rule));
                if let Some(problem) = incomplete(rule) {
                    problems.push(format!("rules/{file}.rs: {name}: {problem}"));
                }
            }
        }
        for name in operations {
            if !rows.contains_key(name.as_str()) {
                problems.push(format!("{name}: sem linha na tabela"));
            }
        }
        for (name, rules) in rows {
            if !operations.iter().any(|operation| operation == name) {
                problems.push(format!("{name}: linha de uma operação que não existe"));
            }
            let exclusive = |(_, rule): &(&str, &Rule)| !matches!(rule, Rule::Phases(_));
            if rules.len() > 1 && rules.iter().any(exclusive) {
                let files: Vec<&str> = rules.iter().map(|(file, _)| *file).collect();
                problems.push(format!(
                    "{name}: regras que se contradizem em {}",
                    files.join(", ")
                ));
            }
        }
        problems
    }

    fn incomplete(rule: &Rule) -> Option<String> {
        let blank = |text: &str, what: &str| text.trim().is_empty().then(|| format!("sem {what}"));
        match rule {
            Rule::NoLock(reason) => blank(reason, "motivo"),
            Rule::NoNetwork { reason, proof } => blank(reason, "motivo").or_else(|| match proof {
                Proof::Case(_) => None,
                Proof::Reading(path) => blank(path, "o caminho lido"),
            }),
            Rule::Phases([]) => Some("sem fases".into()),
            Rule::Phases(phases) => phases.iter().find_map(|phase| match phase {
                Phase::Proven(_) => None,
                Phase::ReadOnly(path) => blank(path, "o caminho lido"),
            }),
        }
    }

    /// Os casos da tabela, sem repetir.
    fn table_cases() -> BTreeSet<&'static str> {
        rules::FILES
            .iter()
            .flat_map(|(_, table)| *table)
            .flat_map(|(_, rule)| cases_of(rule))
            .map(|case| case.0)
            .collect()
    }

    /// O arquivo de casos tem um teste que roda esta função e exige que ela passe: a chamada é a
    /// primeira linha de uma função com `#[tokio::test]`, sem outro atributo que a desligue.
    fn has_test(source: &str, function: &str) -> bool {
        let call = format!("super::{function}().await.unwrap();");
        let lines: Vec<&str> = source.lines().map(str::trim).collect();
        lines.windows(2).enumerate().any(|(at, pair)| {
            let attributes: Vec<&str> = lines[..at]
                .iter()
                .rev()
                .take_while(|line| line.starts_with("#[") || line.starts_with("///"))
                .filter(|line| line.starts_with("#["))
                .copied()
                .collect();
            pair[0].starts_with("async fn ")
                && pair[1] == call
                && matches!(attributes[..], [only] if only.starts_with("#[tokio::test"))
        })
    }

    #[test]
    fn toda_operacao_tem_uma_regra() {
        let problems = problems(&operations(), rules::FILES);
        assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    }

    /// Um caso citado como prova só vale se um teste exige que ele passe.
    #[test]
    fn todo_caso_que_prova_tem_o_seu_teste() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lock_rule_tests/cases");
        let without_test: BTreeSet<&str> = table_cases()
            .into_iter()
            .filter(|name| {
                let (file, function) = name.split_once("::").unwrap();
                let source = std::fs::read_to_string(dir.join(format!("{file}.rs"))).unwrap();
                !has_test(&source, function)
            })
            .collect();
        assert!(without_test.is_empty(), "sem teste: {without_test:?}");
    }

    /// Teste desligado, comentado ou que não é teste não prova nada.
    #[test]
    fn so_um_teste_que_roda_conta_como_prova() {
        let source = |attributes: &str, call: &str| {
            format!("{attributes}\n    async fn caso() {{\n        {call}\n    }}\n")
        };
        let call = "super::caso().await.unwrap();";
        assert!(has_test(&source("    #[tokio::test]", call), "caso"));
        let threads = "    /// Doc.\n    #[tokio::test(flavor = \"multi_thread\")]";
        assert!(has_test(&source(threads, call), "caso"));

        assert!(!has_test(&source("    #[tokio::test]", call), "outro"));
        assert!(!has_test(&source("", call), "caso"), "sem o atributo");
        let comment = format!("// {call}");
        assert!(!has_test(&source("    #[tokio::test]", &comment), "caso"));
        for off in ["#[ignore]", "#[ignore = \"lento\"]", "#[cfg(windows)]"] {
            let attributes = format!("    #[tokio::test]\n    {off}");
            assert!(!has_test(&source(&attributes, call), "caso"), "{off}");
        }
        let commented = "    // #[tokio::test]";
        assert!(!has_test(&source(commented, call), "caso"));
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    const PHASES: Rule = Rule::Phases(&[Phase::ReadOnly("a trava já foi solta")]);

    #[test]
    fn a_tabela_confere_os_dois_sentidos() {
        let table: &[Row] = &[("a", PHASES), ("inventado", PHASES)];
        assert_eq!(
            problems(&names(&["a", "b"]), &[("um", table)]),
            [
                "b: sem linha na tabela",
                "inventado: linha de uma operação que não existe"
            ]
        );
    }

    #[test]
    fn so_as_fases_se_dividem_entre_arquivos() {
        let phases: &[Row] = &[("a", PHASES)];
        let no_lock: &[Row] = &[("a", Rule::NoLock("não recebe pack"))];
        assert!(problems(&names(&["a"]), &[("um", phases), ("dois", phases)]).is_empty());
        assert_eq!(
            problems(&names(&["a"]), &[("um", phases), ("dois", no_lock)]),
            ["a: regras que se contradizem em um, dois"]
        );
        let twice: &[Row] = &[("a", PHASES), ("a", PHASES)];
        assert_eq!(
            problems(&names(&["a"]), &[("um", twice)]),
            ["rules/um.rs: a repetido ou fora da ordem alfabética, depois de a"]
        );
    }

    #[test]
    fn regra_incompleta_reprova() {
        let unread = Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(" "),
        };
        assert_eq!(incomplete(&unread).unwrap(), "sem o caminho lido");
        assert_eq!(incomplete(&Rule::NoLock("")).unwrap(), "sem motivo");
        assert_eq!(incomplete(&Rule::Phases(&[])).unwrap(), "sem fases");
        let unread = Rule::Phases(&[Phase::ReadOnly("")]);
        assert_eq!(incomplete(&unread).unwrap(), "sem o caminho lido");
    }
}
