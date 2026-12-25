//! O pacote para servidor.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "server_pack_analyze",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar a CurseForge",
            package: "pacote-de-servidor",
            failing: None,
        }]),
    ),
    (
        "server_pack_run",
        Rule::Phases(&[
            Phase::Pending {
                phase: "buscar o endereço do loader",
                package: "pacote-de-servidor",
                failing: Some(case!(server_pack::server_pack_run_loader)),
            },
            Phase::Pending {
                phase: "baixar o instalador do packwiz",
                package: "pacote-de-servidor",
                failing: None,
            },
            Phase::Pending {
                phase: "consultar a CurseForge",
                package: "pacote-de-servidor",
                failing: None,
            },
            Phase::Pending {
                phase: "baixar os jars",
                package: "pacote-de-servidor",
                failing: None,
            },
            Phase::Pending {
                phase: "esperar o download manual",
                package: "pacote-de-servidor",
                failing: None,
            },
            Phase::Pending {
                phase: "validar no servidor local, já sem a trava; falta o caso",
                package: "pacote-de-servidor",
                failing: None,
            },
        ]),
    ),
];
