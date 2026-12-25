//! Grafo de dependências, raio-x, a entrada do grafo na busca do culpado e a proposta de mudar o
//! lado.

use crate::lock_rule_tests::{Phase, Proof, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "bisect_continue_without",
        Rule::Phases(&[Phase::Proven(case!(graph::bisect_plan))]),
    ),
    (
        "bisect_plan",
        Rule::NoNetwork {
            reason: "o inventário e os jars vêm do disco",
            proof: Proof::Case(case!(graph::bisect_plan)),
        },
    ),
    (
        "bisect_resume",
        Rule::Phases(&[Phase::Proven(case!(graph::bisect_plan))]),
    ),
    (
        "bisect_start",
        Rule::Phases(&[Phase::Proven(case!(graph::bisect_plan))]),
    ),
    (
        "graph_dependents",
        Rule::Phases(&[Phase::Proven(case!(graph::graph_dependents))]),
    ),
    (
        "graph_focus",
        Rule::Phases(&[Phase::Proven(case!(graph::graph_focus))]),
    ),
    (
        "graph_orphans",
        Rule::Phases(&[Phase::Proven(case!(graph::graph_orphans))]),
    ),
    (
        "graph_why_in_pack",
        Rule::Phases(&[Phase::Proven(case!(graph::graph_why_in_pack))]),
    ),
    (
        "proposal:set_side",
        Rule::NoNetwork {
            reason: "o inventário vem do disco",
            proof: Proof::Case(case!(graph::proposal_set_side)),
        },
    ),
    (
        "xray_mod",
        Rule::NoNetwork {
            reason: "o inventário e os jars vêm do disco",
            proof: Proof::Case(case!(graph::xray_mod)),
        },
    ),
];
