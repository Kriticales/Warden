//! As conversas da IA com pack e as ferramentas de leitura dela. As ferramentas `propose_*` estão
//! nas linhas `proposal:`.

use crate::lock_rule_tests::{Phase, Proof, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "ai_conversation_delete",
        Rule::NoLock("apaga só a conversa, nos dados do Warden"),
    ),
    (
        "ai_conversation_get",
        Rule::NoLock(
            "lê a conversa e o retrato do pack sem a trava (ADR-0078, item 6); pode regravar a \
             conversa, nos dados do Warden",
        ),
    ),
    (
        "ai_conversation_preview",
        Rule::Phases(&[
            Phase::Proven(case!(ai_reads::conversation_preview_models)),
            Phase::Proven(case!(ai_reads::conversation_preview_tokens)),
        ]),
    ),
    (
        "ai_conversation_run",
        Rule::Phases(&[
            Phase::Proven(case!(ai_reads::conversation_run_tokens)),
            Phase::Proven(case!(ai_reads::conversation_run_reply)),
            Phase::Proven(case!(ai_reads::conversation_run_cited_mods)),
        ]),
    ),
    (
        "ai_conversation_send",
        Rule::NoLock(
            "grava só a conversa, nos dados do Warden; do pack, só lê o pack.toml, para a redação",
        ),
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
        Rule::Phases(&[Phase::Proven(case!(ai_reads::diff_versions))]),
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
            Phase::Proven(case!(ai_reads::get_dependents)),
            Phase::Proven(case!(graph::graph_dependents)),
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
        Rule::Phases(&[Phase::Proven(case!(ai_reads::get_mixin_report))]),
    ),
    (
        "tool:get_mod_details",
        Rule::Phases(&[Phase::Proven(case!(ai_reads::get_mod_details))]),
    ),
    (
        "tool:get_pack_overview",
        Rule::NoNetwork {
            reason: "conta os itens pelo inventário do disco",
            proof: Proof::Case(case!(ai_reads::get_pack_overview)),
        },
    ),
    (
        "tool:get_performance_profile",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "tool:get_session",
        Rule::NoNetwork {
            reason: "a análise do travamento lê o pack e a sessão do disco",
            proof: Proof::Case(case!(ai_reads::get_session)),
        },
    ),
    (
        "tool:get_test_performance",
        Rule::NoLock("lê as versões salvas do git sem a trava (ADR-0078, item 6)"),
    ),
    (
        "tool:list_mods",
        Rule::Phases(&[
            Phase::Proven(case!(ai_reads::list_mods)),
            Phase::Proven(case!(ai_reads::list_mods_versions)),
        ]),
    ),
    (
        "tool:list_sessions",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "tool:read_config",
        Rule::NoNetwork {
            reason: "lê a config do disco",
            proof: Proof::Case(case!(ai_reads::read_config)),
        },
    ),
    (
        "tool:read_log",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "tool:search_configs",
        Rule::NoNetwork {
            reason: "lê as configs do disco",
            proof: Proof::Case(case!(ai_reads::search_configs)),
        },
    ),
    (
        "tool:search_log",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "tool:search_mod_issues",
        Rule::Phases(&[
            Phase::Proven(case!(ai_reads::search_mod_issues)),
            Phase::Proven(case!(ai_reads::search_mod_issues_page)),
            Phase::Proven(case!(ai_reads::search_mod_issues_github)),
        ]),
    ),
    (
        "tool:why_in_pack",
        Rule::Phases(&[
            Phase::Proven(case!(ai_reads::why_in_pack)),
            Phase::Proven(case!(graph::graph_why_in_pack)),
        ]),
    ),
];
