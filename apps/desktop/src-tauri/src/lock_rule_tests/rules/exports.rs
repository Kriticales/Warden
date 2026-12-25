//! As exportações para `.mrpack`, zip da CurseForge e Prism.

use crate::lock_rule_tests::{Phase, Row, Rule};

pub(super) const ROWS: &[Row] = &[
    (
        "export_format_analyze",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar as lojas",
            package: "exportacoes-e-prism",
            failing: None,
        }]),
    ),
    (
        "export_format_run",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar as lojas",
                package: "exportacoes-e-prism",
                failing: None,
            },
            Phase::Pending {
                phase: "baixar os jars com o packwiz",
                package: "exportacoes-e-prism",
                failing: None,
            },
        ]),
    ),
    (
        "prism_analyze",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar as lojas",
            package: "exportacoes-e-prism",
            failing: None,
        }]),
    ),
    (
        "prism_run",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar as lojas",
                package: "exportacoes-e-prism",
                failing: None,
            },
            Phase::Pending {
                phase: "baixar os jars",
                package: "exportacoes-e-prism",
                failing: None,
            },
        ]),
    ),
];
