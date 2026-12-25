//! O Testar e a busca do culpado. As linhas dos modos têm a cópia do pack; as dos comandos, o que é
//! comum a todos os modos.

use crate::lock_rule_tests::{Phase, Proof, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "bisect_continue_without",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::bisect_java)),
            Phase::ReadOnly(
                "bisect_session.rs, Runner::run: BisectGame::prepare (rede do motor do jogo) vem depois de copy_base, que devolve o que leu do pack sem a guarda",
            ),
        ]),
    ),
    (
        "bisect_goal:menu",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::bisect_curseforge)),
            Phase::Proven(case!(test_session::bisect_jar)),
            Phase::Proven(case!(test_session::bisect_manual)),
        ]),
    ),
    (
        "bisect_goal:server",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::bisect_curseforge)),
            Phase::Proven(case!(test_session::bisect_jar)),
            Phase::Proven(case!(test_session::bisect_manual)),
            Phase::Proven(case!(test_session::bisect_server_jar)),
            Phase::Proven(case!(test_session::bisect_world)),
            Phase::Proven(case!(test_session::bisect_server_install)),
        ]),
    ),
    (
        "bisect_goal:world",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::bisect_curseforge)),
            Phase::Proven(case!(test_session::bisect_jar)),
            Phase::Proven(case!(test_session::bisect_manual)),
            Phase::Proven(case!(test_session::bisect_world)),
        ]),
    ),
    (
        "bisect_resume",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::bisect_java)),
            Phase::ReadOnly(
                "bisect_session.rs, Runner::run: BisectGame::prepare (rede do motor do jogo) vem depois de copy_base, que devolve o que leu do pack sem a guarda",
            ),
        ]),
    ),
    (
        "bisect_start",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::bisect_java)),
            Phase::ReadOnly(
                "bisect_session.rs, Runner::run: BisectGame::prepare (rede do motor do jogo) vem depois de copy_base, que devolve o que leu do pack sem a guarda",
            ),
        ]),
    ),
    (
        "instance_delete_worlds",
        Rule::NoNetwork {
            reason: "só disco: apaga os mundos da instância com a escrita na mão, para nenhum teste começar no meio",
            proof: Proof::Case(case!(test_session::delete_worlds)),
        },
    ),
    (
        "test_mode:normal",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::normal_curseforge)),
            Phase::Proven(case!(test_session::normal_jar)),
            Phase::Proven(case!(test_session::normal_manual)),
        ]),
    ),
    (
        "test_mode:performance",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::performance_curseforge)),
            Phase::Proven(case!(test_session::performance_jar)),
            Phase::Proven(case!(test_session::performance_manual)),
        ]),
    ),
    (
        "test_mode:server",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::server_curseforge)),
            Phase::Proven(case!(test_session::server_jar)),
            Phase::Proven(case!(test_session::server_manual)),
            Phase::Proven(case!(test_session::server_only_jar)),
            Phase::Proven(case!(test_session::server_only_manual)),
            Phase::Proven(case!(test_session::server_install)),
        ]),
    ),
    (
        "test_start",
        Rule::Phases(&[
            Phase::Proven(case!(test_session::test_java)),
            Phase::ReadOnly(
                "test_session.rs, prepare: install_game (rede do motor do jogo) roda depois da guarda de read_info e antes da de PackSync::copy, que solta a dela antes de pedir outra instalação. As leituras do pack nos ganchos before_prepare (commands/diagnostics/input.rs) já acabaram",
            ),
        ]),
    ),
];
