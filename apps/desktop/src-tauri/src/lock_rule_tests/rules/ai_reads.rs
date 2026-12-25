//! As conversas da IA com pack e as ferramentas de leitura dela. As ferramentas `propose_*` estão
//! nas linhas `proposal:`.

use crate::lock_rule_tests::{Phase, Row, Rule};

pub(super) const ROWS: &[Row] = &[
    (
        "ai_conversation_delete",
        Rule::NoLock("apaga só a conversa, nos dados do Warden"),
    ),
    (
        "ai_conversation_get",
        Rule::NoLock("lê a conversa e o retrato do pack sem a trava (ADR-0078, item 6)"),
    ),
    (
        "ai_conversation_preview",
        Rule::Phases(&[
            Phase::Pending {
                phase: "completar os itens no Modrinth, sem a trava; falta ler o pack com ela",
                package: "leituras-da-ia",
                failing: None,
            },
            Phase::Pending {
                phase: "chamar o provedor de IA, sem a trava; falta o caso",
                package: "leituras-da-ia",
                failing: None,
            },
        ]),
    ),
    (
        "ai_conversation_run",
        Rule::Phases(&[
            Phase::Pending {
                phase: "completar os itens no Modrinth, sem a trava; falta ler o pack com ela",
                package: "leituras-da-ia",
                failing: None,
            },
            Phase::Pending {
                phase: "chamar o provedor de IA, sem a trava; falta o caso",
                package: "leituras-da-ia",
                failing: None,
            },
        ]),
    ),
    (
        "ai_conversation_send",
        Rule::NoLock("grava só a conversa, nos dados do Warden"),
    ),
    (
        "ai_conversation_start",
        Rule::NoLock("grava só a conversa, nos dados do Warden"),
    ),
    (
        "ai_conversations_list",
        Rule::NoLock("lê só as conversas, nos dados do Warden"),
    ),
    (
        "tool:diff_versions",
        Rule::Phases(&[Phase::Pending {
            phase: "buscar os nomes no Modrinth, já sem a trava; falta o caso",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:get_bisect_result",
        Rule::NoLock("lê só a busca guardada, nos dados do Warden"),
    ),
    (
        "tool:get_crash_report",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "tool:get_dependents",
        Rule::Phases(&[
            Phase::Pending {
                phase: "completar os itens no Modrinth, sem a trava; falta ler o pack com ela",
                package: "leituras-da-ia",
                failing: None,
            },
            Phase::Pending {
                phase: "consultar as dependências no Modrinth, já sem a trava; falta o caso",
                package: "leituras-da-ia",
                failing: None,
            },
        ]),
    ),
    (
        "tool:get_findings",
        Rule::NoLock("lê só o último relatório, nos dados do Warden"),
    ),
    (
        "tool:get_history",
        Rule::NoLock("lê as versões salvas do git sem a trava (ADR-0078, item 6)"),
    ),
    (
        "tool:get_mixin_report",
        Rule::Phases(&[Phase::Pending {
            phase: "completar os itens no Modrinth, sem a trava; falta ler o pack com ela",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:get_mod_details",
        Rule::Phases(&[Phase::Pending {
            phase: "completar os itens no Modrinth, sem a trava; falta ler o pack com ela",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:get_pack_overview",
        Rule::Phases(&[Phase::Pending {
            phase: "completar os itens no Modrinth, sem a trava; falta ler o pack com ela",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:get_performance_profile",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco; falta conferir",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:get_session",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco; falta conferir",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:get_test_performance",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco; falta conferir",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:list_mods",
        Rule::Phases(&[Phase::Pending {
            phase: "completar os itens no Modrinth, sem a trava; falta ler o pack com ela",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:list_sessions",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "tool:read_config",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco; falta conferir",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:read_log",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "tool:search_configs",
        Rule::Phases(&[Phase::Pending {
            phase: "nenhuma: só disco; falta conferir",
            package: "leituras-da-ia",
            failing: None,
        }]),
    ),
    (
        "tool:search_log",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "tool:search_mod_issues",
        Rule::Phases(&[
            Phase::Pending {
                phase: "completar os itens no Modrinth, sem a trava; falta ler o pack com ela",
                package: "leituras-da-ia",
                failing: None,
            },
            Phase::Pending {
                phase: "ler a página do mod e buscar no GitHub, sem a trava; falta o caso",
                package: "leituras-da-ia",
                failing: None,
            },
        ]),
    ),
    (
        "tool:why_in_pack",
        Rule::Phases(&[
            Phase::Pending {
                phase: "completar os itens no Modrinth, sem a trava; falta ler o pack com ela",
                package: "leituras-da-ia",
                failing: None,
            },
            Phase::Pending {
                phase: "consultar as dependências no Modrinth, já sem a trava; falta o caso",
                package: "leituras-da-ia",
                failing: None,
            },
        ]),
    ),
];
