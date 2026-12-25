//! O pacote para servidor.

use crate::lock_rule_tests::{Phase, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "server_pack_analyze",
        Rule::Phases(&[Phase::Proven(case!(
            server_pack::server_pack_analyze_curseforge
        ))]),
    ),
    (
        "server_pack_run",
        Rule::Phases(&[
            Phase::Proven(case!(server_pack::server_pack_run_loader)),
            Phase::Proven(case!(server_pack::server_pack_run_installer)),
            Phase::Proven(case!(server_pack::server_pack_run_curseforge)),
            Phase::Proven(case!(server_pack::server_pack_run_jar)),
            Phase::Proven(case!(server_pack::server_pack_run_manual_download)),
            Phase::Proven(case!(server_pack::server_pack_run_validation)),
            Phase::Proven(case!(server_pack::server_pack_run_to_the_end)),
        ]),
    ),
];
