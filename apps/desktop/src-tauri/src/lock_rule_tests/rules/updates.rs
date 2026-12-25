//! Verificar, revisar e aplicar atualizações.

use crate::lock_rule_tests::{Phase, Row, Rule};

pub(super) const ROWS: &[Row] = &[
    (
        "updates_apply",
        Rule::Phases(&[Phase::Pending {
            phase: "buscar as versões novas",
            package: "atualizacoes",
            failing: None,
        }]),
    ),
    (
        "updates_check",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar o Modrinth",
                package: "atualizacoes",
                failing: None,
            },
            Phase::Pending {
                phase: "consultar a CurseForge",
                package: "atualizacoes",
                failing: None,
            },
        ]),
    ),
    (
        "updates_plan",
        Rule::Phases(&[
            Phase::Pending {
                phase: "buscar as versões novas",
                package: "atualizacoes",
                failing: None,
            },
            Phase::Pending {
                phase: "buscar os nomes e as notas",
                package: "atualizacoes",
                failing: None,
            },
        ]),
    ),
];
