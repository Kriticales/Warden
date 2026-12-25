//! A publicação no GitHub e o que divide a trava de publicação com ela.

use crate::lock_rule_tests::{Phase, Proof, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "github_setup",
        Rule::Phases(&[
            Phase::Proven(case!(publish::setup_user)),
            Phase::Proven(case!(publish::setup_to_the_end)),
        ]),
    ),
    (
        "pack_trash",
        Rule::NoNetwork {
            reason: "pack.toml, registro local e a Lixeira do sistema",
            proof: Proof::Case(case!(publish::trash)),
        },
    ),
    (
        "publish_plan",
        Rule::Phases(&[
            Phase::Proven(case!(publish::plan_modrinth)),
            Phase::Proven(case!(publish::plan_curseforge)),
            Phase::Proven(case!(publish::plan_refs)),
            Phase::Proven(case!(publish::plan_names)),
        ]),
    ),
    (
        "publish_retry_release",
        Rule::Phases(&[
            Phase::Proven(case!(publish::retry_release)),
            Phase::Proven(case!(publish::retry_to_the_end)),
        ]),
    ),
    (
        "publish_run",
        Rule::Phases(&[
            Phase::Proven(case!(publish::run_names)),
            Phase::Proven(case!(publish::run_user)),
            Phase::Proven(case!(publish::run_refs)),
            Phase::Proven(case!(publish::run_push)),
            Phase::Proven(case!(publish::run_release)),
            Phase::Proven(case!(publish::run_to_the_end)),
        ]),
    ),
    (
        "version_set_final",
        Rule::NoNetwork {
            reason: "só o histórico (git)",
            proof: Proof::Case(case!(publish::set_final)),
        },
    ),
];
