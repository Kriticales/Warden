//! Os mods iniciais e o link colado da CurseForge.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "curseforge_link_import",
        Rule::Phases(&[Phase::Proven(case!(initial_mods_and_link::import_link))]),
    ),
    (
        "curseforge_link_resolve",
        Rule::Phases(&[
            Phase::Proven(case!(initial_mods_and_link::resolve_file_link)),
            Phase::Proven(case!(initial_mods_and_link::resolve_project_link)),
        ]),
    ),
    (
        "initial_mods_apply",
        Rule::Phases(&[
            Phase::Proven(case!(initial_mods_and_link::plan)),
            Phase::Proven(case!(initial_mods_and_link::versions_to_write)),
            Phase::Proven(case!(initial_mods_and_link::apply_to_the_end)),
        ]),
    ),
];
