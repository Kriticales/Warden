//! Comandos que já soltam a trava antes da rede e ainda não têm o caso que os prende a isso.

use crate::lock_rule_tests::{Phase, Row, Rule};

pub(super) const ROWS: &[Row] = &[
    (
        "add_local_inspect",
        Rule::Phases(&[Phase::Pending {
            phase: "identificar os arquivos nas lojas, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "capture_identify",
        Rule::Phases(&[Phase::Pending {
            phase: "identificar os arquivos nas lojas, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "diagnostics_run",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar as lojas, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "discover_home",
        Rule::Phases(&[Phase::Pending {
            phase: "buscar nas lojas, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "export_run",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco e o packwiz refresh; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "history_get",
        Rule::Phases(&[Phase::Pending {
            phase: "buscar os nomes no Modrinth, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "modpack_contents",
        Rule::Phases(&[Phase::Pending {
            phase: "ler o modpack na loja, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "problem_report_open",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: abre o navegador; falta conferir",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "problem_report_preview",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "project_versions",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar as versões, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "scripts_ids",
        Rule::Phases(&[Phase::Pending {
            phase: "perguntar os ids ao KubeJS neste computador, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "search_projects",
        Rule::Phases(&[Phase::Pending {
            phase: "buscar nas lojas, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "test_mode:as_player",
        Rule::Phases(&[
            Phase::Pending {
                phase: "preparar o jogo e o instalador, já sem a trava; falta o caso",
                package: "casos-do-que-ja-cumpre",
                failing: None,
            },
            Phase::Pending {
                phase: "baixar os mods com o packwiz-installer, já sem a trava; falta o caso",
                package: "casos-do-que-ja-cumpre",
                failing: None,
            },
            Phase::Pending {
                phase: "esperar o download manual, já sem a trava; falta o caso",
                package: "casos-do-que-ja-cumpre",
                failing: None,
            },
        ]),
    ),
    (
        "test_start",
        Rule::Phases(&[Phase::Pending {
            phase: "conferir o pack antes de abrir o jogo, como diagnostics_run, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "version_changes",
        Rule::Phases(&[Phase::Pending {
            phase: "buscar os nomes no Modrinth, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "version_dependencies",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar a versão e as dependências, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "version_save",
        Rule::Phases(&[Phase::Pending {
            phase: "buscar os nomes no Modrinth, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
    (
        "version_save_preview",
        Rule::Phases(&[Phase::Pending {
            phase: "buscar os nomes no Modrinth, já sem a trava; falta o caso",
            package: "casos-do-que-ja-cumpre",
            failing: None,
        }]),
    ),
];
