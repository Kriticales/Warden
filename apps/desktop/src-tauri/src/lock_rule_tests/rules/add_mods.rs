//! Adicionar mods, pela tela e pela proposta da IA.
//!
//! `proposal:add_mod` é a conferência da proposta (`prepare`), a mesma na conversa, ao revisar e ao
//! aplicar.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "add_apply",
        Rule::Phases(&[
            Phase::Proven(case!(add_mods::add_apply)),
            Phase::Proven(case!(add_mods::add_apply_versions)),
            Phase::Proven(case!(add_mods::add_apply_to_the_end)),
        ]),
    ),
    (
        "add_plan",
        Rule::Phases(&[Phase::Proven(case!(add_mods::add_plan))]),
    ),
    (
        "ai_proposal_apply",
        Rule::Phases(&[
            Phase::Proven(case!(add_mods::apply_add_mod)),
            Phase::Proven(case!(add_mods::apply_add_mod_to_the_end)),
        ]),
    ),
    (
        "ai_proposal_review",
        Rule::Phases(&[Phase::Proven(case!(add_mods::review_add_mod))]),
    ),
    (
        "proposal:add_mod",
        Rule::Phases(&[Phase::Proven(case!(add_mods::proposal_add_mod))]),
    ),
];
