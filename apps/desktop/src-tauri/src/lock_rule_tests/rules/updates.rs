//! Verificar, revisar e aplicar atualizações.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "updates_apply",
        Rule::Phases(&[
            Phase::Proven(case!(updates::apply_versions)),
            Phase::Proven(case!(updates::apply_to_the_end)),
        ]),
    ),
    (
        "updates_changelog",
        Rule::Phases(&[
            Phase::Proven(case!(updates::changelog_versions)),
            Phase::Proven(case!(updates::changelog_notes)),
            Phase::Proven(case!(updates::changelog_curseforge)),
        ]),
    ),
    (
        "updates_check",
        Rule::Phases(&[
            Phase::Proven(case!(updates::check_modrinth)),
            Phase::Proven(case!(updates::check_curseforge)),
        ]),
    ),
    (
        "updates_plan",
        Rule::Phases(&[
            Phase::Proven(case!(updates::plan_versions)),
            Phase::Proven(case!(updates::plan_names)),
        ]),
    ),
];
