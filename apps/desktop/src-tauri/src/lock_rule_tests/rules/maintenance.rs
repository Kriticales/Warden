//! Manutenção dos mods (T29).

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[(
    "maintenance_check",
    Rule::Phases(&[
        Phase::Proven(case!(maintenance::modrinth_hashes)),
        Phase::Proven(case!(maintenance::curseforge_files)),
        Phase::Proven(case!(maintenance::minecraft_catalog)),
    ]),
)];
