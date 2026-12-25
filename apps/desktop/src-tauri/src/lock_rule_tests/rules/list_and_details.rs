//! A lista de Mods, os detalhes de um item e o plano de remover.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "inventory_list",
        Rule::Phases(&[Phase::Pending {
            phase: "completar os itens no Modrinth",
            package: "lista-e-detalhes",
            failing: None,
        }]),
    ),
    (
        "item_details",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar o projeto no Modrinth",
                package: "lista-e-detalhes",
                failing: None,
            },
            Phase::Pending {
                phase: "consultar o projeto na CurseForge",
                package: "lista-e-detalhes",
                failing: None,
            },
        ]),
    ),
    (
        "items_remove_plan",
        Rule::Phases(&[
            Phase::Pending {
                phase: "completar os itens no Modrinth",
                package: "lista-e-detalhes",
                failing: Some(case!(list_and_details::remove_plan_inventory)),
            },
            Phase::Pending {
                phase: "consultar as dependências no Modrinth",
                package: "lista-e-detalhes",
                failing: Some(case!(list_and_details::remove_plan_dependencies)),
            },
        ]),
    ),
    (
        "proposal:remove_mod",
        Rule::Phases(&[Phase::Pending {
            phase: "montar o plano de remover",
            package: "lista-e-detalhes",
            failing: Some(case!(list_and_details::proposal_remove_mod)),
        }]),
    ),
];
