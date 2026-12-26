//! Comandos que já soltavam a trava antes da rede: os casos os prendem a isso.

use crate::lock_rule_tests::{Phase, Proof, Row, Rule, case};

pub(super) const ROWS: &[Row] = &[
    (
        "add_local_inspect",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::inspect_modrinth)),
            Phase::Proven(case!(already_compliant::inspect_curseforge)),
        ]),
    ),
    (
        "capture_identify",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::identify_modrinth)),
            Phase::Proven(case!(already_compliant::identify_curseforge)),
        ]),
    ),
    (
        "diagnostics_run",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::check_modrinth)),
            Phase::Proven(case!(already_compliant::check_curseforge)),
        ]),
    ),
    (
        "discover_home",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::home_modrinth)),
            Phase::Proven(case!(already_compliant::home_curseforge)),
        ]),
    ),
    (
        "export_run",
        Rule::NoNetwork {
            reason: "copia o pack e roda o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(already_compliant::export_pack)),
        },
    ),
    (
        "history_get",
        Rule::Phases(&[Phase::Proven(case!(already_compliant::history))]),
    ),
    (
        "modpack_contents",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::modpack_modrinth)),
            Phase::Proven(case!(already_compliant::modpack_file)),
            Phase::Proven(case!(already_compliant::modpack_curseforge)),
        ]),
    ),
    (
        "problem_report_open",
        Rule::NoLock("só abre o endereço no navegador; não recebe pack"),
    ),
    (
        "problem_report_preview",
        Rule::NoNetwork {
            reason: "só disco e o cofre do sistema",
            proof: Proof::Reading(
                "commands/report/mod.rs, problem_report_preview: a guarda acaba depois de pack_meta, que lê o pack.toml (o texto do pack e as versões para a redação); o registro do Warden e o cofre vêm depois, sem ela",
            ),
        },
    ),
    (
        "project_versions",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::versions_modrinth)),
            Phase::Proven(case!(already_compliant::versions_curseforge)),
        ]),
    ),
    (
        "scripts_ids",
        Rule::Phases(&[Phase::Proven(case!(already_compliant::script_ids))]),
    ),
    (
        "search_projects",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::search_modrinth)),
            Phase::Proven(case!(already_compliant::search_curseforge)),
        ]),
    ),
    (
        "test_mode:as_player",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::as_player_link)),
            Phase::Proven(case!(already_compliant::as_player_java)),
            Phase::Proven(case!(already_compliant::as_player_installer)),
            Phase::Proven(case!(already_compliant::as_player_install)),
            Phase::Proven(case!(already_compliant::as_player_manual)),
            Phase::ReadOnly(
                "test_session/as_player.rs, receive: install_game (rede do motor do jogo) vem depois da guarda de origin e antes da de export_now",
            ),
        ]),
    ),
    (
        "test_start",
        Rule::Phases(&[Phase::Proven(case!(already_compliant::test_check))]),
    ),
    (
        "version_changes",
        Rule::Phases(&[Phase::Proven(case!(already_compliant::version_changes))]),
    ),
    (
        "version_dependencies",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::dependencies_modrinth)),
            Phase::Proven(case!(already_compliant::dependencies_curseforge)),
        ]),
    ),
    (
        "version_save",
        Rule::Phases(&[
            Phase::Proven(case!(already_compliant::save_version)),
            Phase::Proven(case!(already_compliant::save_version_to_the_end)),
        ]),
    ),
    (
        "version_save_preview",
        Rule::Phases(&[Phase::Proven(case!(
            already_compliant::save_version_preview
        ))]),
    ),
];
