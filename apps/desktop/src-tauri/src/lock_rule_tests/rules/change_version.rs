//! Trocar de versão (mod e loader), as propostas de atualizar e de trocar, e as notas das versões
//! para a IA.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "ai_proposal_apply",
        Rule::Phases(&[
            Phase::Pending {
                phase: "conferir a proposta de trocar a versão de novo",
                package: "trocar-versao-e-ia",
                failing: Some(case!(change_version::apply_change_version)),
            },
            Phase::Pending {
                phase: "gravar a proposta de trocar a versão",
                package: "trocar-versao-e-ia",
                failing: Some(case!(change_version::item_version_change)),
            },
        ]),
    ),
    (
        "ai_proposal_review",
        Rule::Phases(&[Phase::Pending {
            phase: "conferir a proposta de trocar a versão",
            package: "trocar-versao-e-ia",
            failing: Some(case!(change_version::review_change_version)),
        }]),
    ),
    (
        "item_version_change",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar a versão escolhida",
            package: "trocar-versao-e-ia",
            failing: Some(case!(change_version::item_version_change)),
        }]),
    ),
    (
        "item_version_options",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar as versões compatíveis",
            package: "trocar-versao-e-ia",
            failing: None,
        }]),
    ),
    (
        "item_version_plan",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar a versão escolhida e as dependências",
            package: "trocar-versao-e-ia",
            failing: None,
        }]),
    ),
    (
        "loader_version_check",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: usa só o inventário do disco; falta o caso",
            package: "trocar-versao-e-ia",
            failing: None,
        }]),
    ),
    (
        "loader_version_set",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: usa só o inventário do disco; falta o caso",
            package: "trocar-versao-e-ia",
            failing: None,
        }]),
    ),
    (
        "proposal:change_version",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar as versões da proposta",
            package: "trocar-versao-e-ia",
            failing: Some(case!(change_version::proposal_change_version)),
        }]),
    ),
    (
        "proposal:update_mod",
        Rule::Phases(&[Phase::Pending {
            phase: "consultar as versões da proposta",
            package: "trocar-versao-e-ia",
            failing: Some(case!(change_version::proposal_update_mod)),
        }]),
    ),
    (
        "tool:get_mod_changelog",
        Rule::Phases(&[
            Phase::Pending {
                phase: "consultar as versões compatíveis",
                package: "trocar-versao-e-ia",
                failing: Some(case!(change_version::tool_get_mod_changelog)),
            },
            Phase::Pending {
                phase: "buscar as notas das versões, já sem a trava; falta o caso",
                package: "trocar-versao-e-ia",
                failing: None,
            },
        ]),
    ),
];
