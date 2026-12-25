//! Adicionar mods, pela tela e pela proposta da IA.
//!
//! `proposal:add_mod` é a conferência da proposta (`prepare`), a mesma na conversa, ao revisar e ao
//! aplicar.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "add_apply",
        Rule::Phases(&[Phase::Pending {
            phase: "buscar os projetos e as versões escolhidas",
            package: "adicionar-mods",
            failing: Some(case!(add_mods::add_apply)),
        }]),
    ),
    (
        "add_plan",
        Rule::Phases(&[Phase::Pending {
            phase: "montar o plano nas lojas",
            package: "adicionar-mods",
            failing: None,
        }]),
    ),
    (
        "ai_proposal_apply",
        Rule::Phases(&[
            Phase::Pending {
                phase: "conferir a proposta de adicionar de novo",
                package: "adicionar-mods",
                failing: Some(case!(add_mods::apply_add_mod)),
            },
            Phase::Pending {
                phase: "gravar a proposta de adicionar",
                package: "adicionar-mods",
                failing: Some(case!(add_mods::add_apply)),
            },
        ]),
    ),
    (
        "ai_proposal_review",
        Rule::Phases(&[Phase::Pending {
            phase: "conferir a proposta de adicionar",
            package: "adicionar-mods",
            failing: Some(case!(add_mods::review_add_mod)),
        }]),
    ),
    (
        "proposal:add_mod",
        Rule::Phases(&[Phase::Pending {
            phase: "montar o plano da proposta",
            package: "adicionar-mods",
            failing: Some(case!(add_mods::proposal_add_mod)),
        }]),
    ),
];
