//! Trocar de versão (mod e loader), as propostas de atualizar e de trocar, e as notas das versões
//! para a IA.

use crate::lock_rule_tests::{Phase, Proof, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "ai_proposal_apply",
        Rule::Phases(&[
            Phase::Proven(case!(change_version::apply_change_version)),
            Phase::Proven(case!(change_version::apply_change_version_to_the_end)),
        ]),
    ),
    (
        "ai_proposal_review",
        Rule::Phases(&[Phase::Proven(case!(change_version::review_change_version))]),
    ),
    (
        "item_version_change",
        Rule::Phases(&[
            Phase::Proven(case!(change_version::item_version_change)),
            Phase::Proven(case!(change_version::item_version_change_versions)),
            Phase::Proven(case!(change_version::item_version_change_to_the_end)),
        ]),
    ),
    (
        "item_version_options",
        Rule::Phases(&[Phase::Proven(case!(change_version::item_version_options))]),
    ),
    (
        "item_version_plan",
        Rule::Phases(&[Phase::Proven(case!(change_version::item_version_plan))]),
    ),
    (
        "loader_version_check",
        Rule::NoNetwork {
            reason: "o inventário e os jars vêm do disco",
            proof: Proof::Case(case!(change_version::loader_version_check)),
        },
    ),
    (
        "loader_version_set",
        Rule::NoNetwork {
            reason: "o inventário e os jars vêm do disco",
            proof: Proof::Case(case!(change_version::loader_version_set)),
        },
    ),
    (
        "proposal:change_version",
        Rule::Phases(&[Phase::Proven(case!(
            change_version::proposal_change_version
        ))]),
    ),
    (
        "proposal:update_mod",
        Rule::Phases(&[Phase::Proven(case!(change_version::proposal_update_mod))]),
    ),
    (
        "tool:get_mod_changelog",
        Rule::Phases(&[
            Phase::Proven(case!(change_version::tool_get_mod_changelog)),
            Phase::Proven(case!(change_version::tool_get_mod_changelog_notes)),
        ]),
    ),
];
