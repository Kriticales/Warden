//! O Testar e a busca do culpado. As linhas dos modos têm a cópia do pack; as dos comandos, o que é
//! comum a todos os modos.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "bisect_continue_without",
        Rule::Phases(&[
            Phase::Pending {
                phase: "preparar o Java, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::ReadOnly(
                "bisect_session.rs, Runner::run: BisectGame::prepare (rede do motor do jogo) vem depois das guardas de materialize_base e graph_input",
            ),
        ]),
    ),
    (
        "bisect_goal:menu",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar a CurseForge ao copiar o pack",
                package: "testar-sem-segurar-o-pack",
                failing: Some(case!(test_session::bisect_base)),
            },
            Phase::Pending {
                phase: "baixar os jars que faltam",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "esperar o download manual, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
        ]),
    ),
    (
        "bisect_goal:server",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar a CurseForge ao copiar o pack",
                package: "testar-sem-segurar-o-pack",
                failing: Some(case!(test_session::bisect_base)),
            },
            Phase::Pending {
                phase: "baixar os jars que faltam",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "esperar o download manual, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "instalar o servidor local, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
        ]),
    ),
    (
        "bisect_goal:world",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar a CurseForge ao copiar o pack",
                package: "testar-sem-segurar-o-pack",
                failing: Some(case!(test_session::bisect_base)),
            },
            Phase::Pending {
                phase: "baixar os jars que faltam",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "esperar o download manual, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "gerar o mundo de teste com o servidor, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
        ]),
    ),
    (
        "bisect_resume",
        Rule::Phases(&[
            Phase::Pending {
                phase: "preparar o Java, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::ReadOnly(
                "bisect_session.rs, Runner::run: BisectGame::prepare (rede do motor do jogo) vem depois das guardas de materialize_base e graph_input",
            ),
        ]),
    ),
    (
        "bisect_start",
        Rule::Phases(&[
            Phase::Pending {
                phase: "preparar o Java, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::ReadOnly(
                "bisect_session.rs, Runner::run: BisectGame::prepare (rede do motor do jogo) vem depois das guardas de materialize_base e graph_input",
            ),
        ]),
    ),
    (
        "instance_delete_worlds",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco; passa a pedir a trava",
            package: "testar-sem-segurar-o-pack",
            failing: None,
        }]),
    ),
    (
        "test_mode:normal",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar a CurseForge ao copiar o pack",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "baixar os jars que faltam",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "esperar o download manual, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
        ]),
    ),
    (
        "test_mode:performance",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar a CurseForge ao copiar o pack",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "baixar os jars que faltam",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "esperar o download manual, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
        ]),
    ),
    (
        "test_mode:server",
        Rule::Phases(&[
            Phase::Pending {
                phase: "instalar o servidor local, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "consultar a CurseForge ao copiar o pack",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "baixar os jars que faltam",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::Pending {
                phase: "esperar o download manual, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
        ]),
    ),
    (
        "test_start",
        Rule::Phases(&[
            Phase::Pending {
                phase: "preparar o Java, já sem a trava; falta o caso",
                package: "testar-sem-segurar-o-pack",
                failing: None,
            },
            Phase::ReadOnly(
                "test_session.rs, prepare: install_game (rede do motor do jogo) vem antes de sync_instance, a primeira a pedir a trava",
            ),
        ]),
    ),
];
