//! As exportações para `.mrpack`, zip da CurseForge e Prism.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "export_format_analyze",
        Rule::Phases(&[
            Phase::Proven(case!(exports::export_format_analyze_modrinth)),
            Phase::Proven(case!(exports::export_format_analyze_curseforge)),
        ]),
    ),
    (
        "export_format_run",
        Rule::Phases(&[
            Phase::Proven(case!(exports::export_format_run_modrinth)),
            Phase::Proven(case!(exports::export_format_run_curseforge)),
            Phase::Proven(case!(exports::export_format_run_mrpack_jar)),
            Phase::Proven(case!(exports::export_format_run_zip_jar)),
            Phase::Proven(case!(exports::export_format_run_to_the_end)),
        ]),
    ),
    (
        "prism_analyze",
        Rule::Phases(&[
            Phase::Proven(case!(exports::prism_analyze_curseforge)),
            Phase::Proven(case!(exports::prism_analyze_modrinth)),
        ]),
    ),
    (
        "prism_run",
        Rule::Phases(&[
            Phase::Proven(case!(exports::prism_run_curseforge)),
            Phase::Proven(case!(exports::prism_run_modrinth)),
            Phase::Proven(case!(exports::prism_run_jar)),
            Phase::Proven(case!(exports::prism_run_to_the_end)),
        ]),
    ),
];
