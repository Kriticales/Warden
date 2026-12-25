//! A publicação no GitHub e o que divide a trava de publicação com ela.

use crate::lock_rule_tests::{Phase, Row, Rule};

pub(super) const ROWS: &[Row] = &[
    (
        "github_setup",
        Rule::NoLock("setup_impl usa o GitHub e grava só o registro local, sem pedir a trava"),
    ),
    (
        "pack_trash",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco e a Lixeira; passa a pedir a trava de publicação",
            package: "publicacao",
            failing: None,
        }]),
    ),
    (
        "publish_plan",
        Rule::Phases(&[
            Phase::Pending {
                phase: "conferir os mods nas lojas, já sem a trava; falta o caso",
                package: "publicacao",
                failing: None,
            },
            Phase::Pending {
                phase: "buscar os nomes no Modrinth, já sem a trava; falta o caso",
                package: "publicacao",
                failing: None,
            },
            Phase::Pending {
                phase: "consultar o GitHub, já sem a trava; falta o caso",
                package: "publicacao",
                failing: None,
            },
        ]),
    ),
    (
        "publish_retry_release",
        Rule::Phases(&[Phase::Pending {
            phase: "criar a Release",
            package: "publicacao",
            failing: None,
        }]),
    ),
    (
        "publish_run",
        Rule::Phases(&[
            Phase::Pending {
                phase: "buscar os nomes no Modrinth para as notas",
                package: "publicacao",
                failing: None,
            },
            Phase::Pending {
                phase: "conferir a conta no GitHub",
                package: "publicacao",
                failing: None,
            },
            Phase::Pending {
                phase: "ler as referências do repositório",
                package: "publicacao",
                failing: None,
            },
            Phase::Pending {
                phase: "enviar a versão",
                package: "publicacao",
                failing: None,
            },
            Phase::Pending {
                phase: "criar a Release",
                package: "publicacao",
                failing: None,
            },
        ]),
    ),
    (
        "version_set_final",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco e git; passa a pedir a trava de publicação",
            package: "publicacao",
            failing: None,
        }]),
    ),
];
