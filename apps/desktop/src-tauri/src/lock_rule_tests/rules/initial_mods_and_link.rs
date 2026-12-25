//! Os mods iniciais e o link colado da CurseForge.

use crate::lock_rule_tests::{Phase, Row, Rule};

pub(super) const ROWS: &[Row] = &[
    (
        "curseforge_link_import",
        Rule::Phases(&[Phase::Pending {
            phase: "importar o arquivo com o packwiz",
            package: "mods-iniciais-e-link",
            failing: None,
        }]),
    ),
    (
        "curseforge_link_resolve",
        Rule::Phases(&[
            Phase::Pending {
                phase: "importar o link de arquivo com o packwiz",
                package: "mods-iniciais-e-link",
                failing: None,
            },
            Phase::Pending {
                phase: "buscar o projeto do link, sem a trava; falta o caso",
                package: "mods-iniciais-e-link",
                failing: None,
            },
        ]),
    ),
    (
        "initial_mods_apply",
        Rule::Phases(&[
            Phase::Pending {
                phase: "montar o plano nas lojas",
                package: "mods-iniciais-e-link",
                failing: None,
            },
            Phase::Pending {
                phase: "buscar os projetos e as versões escolhidas",
                package: "mods-iniciais-e-link",
                failing: None,
            },
        ]),
    ),
];
