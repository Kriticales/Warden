//! A lista de Mods, os detalhes de um item e o plano de remover.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "inventory_list",
        Rule::Phases(&[Phase::Proven(case!(list_and_details::inventory_list))]),
    ),
    (
        "item_details",
        Rule::Phases(&[
            Phase::Proven(case!(list_and_details::item_details_modrinth)),
            Phase::Proven(case!(list_and_details::item_details_curseforge)),
        ]),
    ),
    (
        "items_remove_plan",
        Rule::Phases(&[Phase::Proven(case!(
            list_and_details::remove_plan_dependencies
        ))]),
    ),
    (
        "proposal:remove_mod",
        Rule::Phases(&[Phase::Proven(case!(list_and_details::proposal_remove_mod))]),
    ),
];
