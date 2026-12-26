//! Testes do raio-x de mixins no app (D-10): o aviso `W_MIXIN_OVERLAP` na seção Problemas pelo
//! mesmo "Verificar agora" da D-03 (CA-T14-09), o relatório de um mod nos detalhes e o elevador
//! "o último travamento citou a config", com o packwiz real e jars sintéticos de verdade (classes
//! escritas pelo mesmo gerador dos testes da `warden-mixin`).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use warden_core::PackId;
use warden_diagnostics::{Evidence, ItemRef, Severity};
use warden_launcher::outcome::{CrashArtifacts, Outcome};
use warden_launcher::session::{SessionDir, SessionRecord};
use warden_launcher::{GameSpec, LoaderSpec};
use warden_mixin::overlap::{Elevator, Risk};
use warden_packwiz_cli::Packwiz;
use warden_project::registry::PackRecord;
use warden_project::transaction::PackTransaction;

use super::*;
use crate::commands::diagnostics::input::CheckTarget;
use crate::commands::diagnostics::report::CheckPass;
use crate::commands::diagnostics::{check, check_test};
use crate::commands::inventory::tests::{packwiz_binary, test_packwiz};
use crate::error::ErrorCode;
use crate::state::tests::test_state;
use crate::test_session::TestMode;

#[allow(dead_code, unreachable_pub, clippy::expect_used, clippy::panic)]
mod classgen {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../crates/warden-mixin/tests/common/classgen.rs"
    ));
}

use classgen::{JarBuilder, MixinClass, at, fabric_mod_json, injector, mixin_config};

const TARGET: &str = "net/minecraft/class_1";
const CALL: &str = "Lnet/minecraft/class_2;method_3()V";

/// Um mod Fabric com uma classe de mixin que faz `@Redirect` (ou `@Inject` no começo) no mesmo
/// método do jogo.
pub(crate) fn mixin_jar(id: &str, redirect: bool) -> Vec<u8> {
    let annotation = if redirect {
        injector("Redirect", "method_9", at("INVOKE", CALL))
    } else {
        injector("Inject", "method_9", at("HEAD", ""))
    };
    let class = MixinClass::new(&format!("x/{id}/mixin/M"), TARGET).method("m", "()V", annotation);
    JarBuilder::new()
        .file(
            "fabric.mod.json",
            fabric_mod_json(id, "1.0", &[&format!("{id}.mixins.json")], &[], &[]),
        )
        .file(
            &format!("{id}.mixins.json"),
            mixin_config(&format!("x.{id}.mixin"), &["M"], None),
        )
        .class(&class)
        .build()
}

/// Pack Fabric 1.20.1 com os arquivos dados; o packwiz real grava o índice.
async fn fabric_pack(
    state: &AppState,
    dir: &Path,
    cli: &Packwiz,
    files: &[(&str, &[u8])],
) -> (PackId, PathBuf) {
    let root = dir.join("pack");
    fs::create_dir_all(&root).unwrap();
    let mut manifest = warden_packwiz::PackManifest::new("Raio-x", "1.20.1");
    manifest
        .versions
        .get_or_insert_with(BTreeMap::new)
        .insert("fabric".into(), "0.16.10".into());
    fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
    fs::write(
        root.join("index.toml"),
        warden_packwiz::PackIndex::default().to_toml_string(),
    )
    .unwrap();
    for (path, bytes) in files {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    PackTransaction::new(root.clone())
        .commit(cli, &warden_core::CancellationToken::new())
        .await
        .unwrap();
    let record = PackRecord {
        id: PackId::new(),
        name: "Raio-x".into(),
        path: root.clone(),
        last_test: None,
        extra: BTreeMap::new(),
    };
    let id = record.id;
    state.packs.insert(record).unwrap();
    (id, root)
}

fn setup() -> Option<(tempfile::TempDir, AppState, Packwiz)> {
    let binary = packwiz_binary()?;
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let cli = test_packwiz(&state, binary);
    Some((dir, state, cli))
}

/// O `mods/bbb.pw.toml`: opcional, desligado por padrão.
fn optional_bbb() -> String {
    format!(
        "name = \"bbb\"\nfilename = \"bbb.jar\"\nside = \"client\"\n\n\
         [download]\nurl = \"https://example.com/bbb.jar\"\nhash-format = \"sha512\"\n\
         hash = \"{}\"\n\n[option]\noptional = true\n",
        "ab".repeat(64)
    )
}

/// Uma sessão do Testar que travou, com o `output.log` dado.
fn crashed_session(state: &AppState, pack: PackId, log: &str) {
    let sessions = InstanceDirs::for_pack(&state.paths, pack)
        .state_dir
        .join("sessions");
    let dir = SessionDir::create(&sessions, std::time::SystemTime::now()).unwrap();
    fs::write(dir.output_log(), log).unwrap();
    dir.write_record(&SessionRecord {
        schema: 1,
        started_at: "2026-10-13T10:00:00Z".into(),
        ended_at: "2026-10-13T10:01:00Z".into(),
        duration_ms: 60_000,
        outcome: Outcome::Crashed,
        exit_code: Some(1),
        pack_version: None,
        game: GameSpec::new(
            "1.20.1",
            LoaderSpec::Fabric {
                version: "0.16.10".into(),
            },
        )
        .unwrap(),
        java_major: 17,
        artifacts: CrashArtifacts::default(),
        extra: serde_json::Map::new(),
    })
    .unwrap();
}

fn mixin_findings(report: &crate::commands::diagnostics::report::DiagnosticsReport) -> Vec<&crate::commands::diagnostics::report::ReportFinding> {
    report
        .findings
        .iter()
        .filter(|entry| entry.finding.rule().as_str() == "W_MIXIN_OVERLAP")
        .collect()
}

/// CA-T14-09: dois mods com `@Redirect` no mesmo ponto geram o aviso "alteram o mesmo ponto do
/// jogo" na passagem completa, com a config de mixin e o ponto de cada um; o aviso nunca
/// bloqueia o teste.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dois_redirect_no_mesmo_ponto_viram_aviso_que_nao_bloqueia() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let (a, b) = (mixin_jar("aaa", true), mixin_jar("bbb", true));
    let (pack, _root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[("mods/aaa.jar", &a), ("mods/bbb.jar", &b)],
    )
    .await;

    let quick = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert!(mixin_findings(&quick).is_empty(), "a rápida não lê jars");

    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    let found = mixin_findings(&report);
    assert_eq!(found.len(), 1, "{report:#?}");
    let warning = found[0];
    assert_eq!(warning.finding.severity(), Severity::Warning);
    assert_eq!(report.blocking_errors(), 0, "nunca bloqueia o Testar");
    let paths: Vec<_> = warning.items.iter().filter_map(|i| i.path.clone()).collect();
    assert_eq!(paths, vec!["mods/aaa.jar", "mods/bbb.jar"]);
    assert_eq!(warning.finding.param("risco"), Some("alto"));
    assert_eq!(warning.finding.param("ponto"), Some("class_1.method_9"));
    for config in ["aaa.mixins.json", "bbb.mixins.json"] {
        assert!(
            warning.finding.evidence().iter().any(|e| matches!(e,
                Evidence::JarMetadata { file_in_jar, excerpt, .. }
                    if file_in_jar == config && excerpt.starts_with("@Redirect em class_1.method_9 (INVOKE"))),
            "{config}: {:?}",
            warning.finding.evidence()
        );
    }
    // O cache do raio-x fica num arquivo só, pelo id do pack.
    assert!(
        state
            .paths
            .cache_dir()
            .join("xray")
            .join(format!("{pack}.bin"))
            .is_file()
    );
}

/// Um opcional desligado não vai ao teste: a cópia dele que sobrou na instância não entra no
/// aviso. Ligado de novo, entra.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opcional_desligado_com_copia_na_instancia_nao_vira_aviso() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let (a, b) = (mixin_jar("aaa", true), mixin_jar("bbb", true));
    let path = "mods/bbb.pw.toml";
    let (pack, _root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[("mods/aaa.jar", &a), (path, optional_bbb().as_bytes())],
    )
    .await;
    let dirs = InstanceDirs::for_pack(&state.paths, pack);
    fs::create_dir_all(dirs.game_dir.join("mods")).unwrap();
    fs::write(dirs.game_dir.join("mods/bbb.jar"), &b).unwrap();

    let off = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_eq!(off.pass, CheckPass::Complete);
    assert!(mixin_findings(&off).is_empty(), "{off:#?}");

    let mut choices = warden_instance::OptionalChoices::default();
    choices.set(path, true);
    choices.save(&dirs.state_dir).unwrap();
    let on = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_eq!(mixin_findings(&on).len(), 1, "{on:#?}");
}

/// No "Testar como o jogador recebe", o aviso lê a instância limpa, que tem o opcional desligado
/// no teste normal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn como_o_jogador_le_os_mixins_da_instancia_limpa() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let (a, b) = (mixin_jar("aaa", true), mixin_jar("bbb", true));
    let (pack, _root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[
            ("mods/aaa.jar", &a),
            ("mods/bbb.pw.toml", optional_bbb().as_bytes()),
        ],
    )
    .await;
    let clean = warden_instance::CleanInstance::create(&state.paths.tmp_dir(), "01").unwrap();
    let mods = clean.dirs().game_dir.join("mods");
    fs::create_dir_all(&mods).unwrap();
    fs::write(mods.join("aaa.jar"), &a).unwrap();
    fs::write(mods.join("bbb.jar"), &b).unwrap();
    let profile = crate::test_profiles::resolve(&state, pack, None).unwrap();
    let target = CheckTarget::of_test(clean.dirs(), TestMode::AsPlayer, &profile);

    let report = check_test(&state, pack, &target, CheckPass::Complete, None)
        .await
        .unwrap();
    assert_eq!(report.pass, CheckPass::Complete);
    assert_eq!(mixin_findings(&report).len(), 1, "{report:#?}");
}

/// CA-T14-09 (fim): um travamento cuja pilha cita a config de um deles sobe o risco para alto e
/// cita a linha do log; o relatório do mod nos detalhes mostra o mesmo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn travamento_que_cita_a_config_sobe_para_alto_com_a_linha() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let (a, b) = (mixin_jar("aaa", false), mixin_jar("bbb", false));
    let (pack, _root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[("mods/aaa.jar", &a), ("mods/bbb.jar", &b)],
    )
    .await;
    let before = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert!(mixin_findings(&before).is_empty(), "só @Inject: baixo, sem aviso");

    crashed_session(
        &state,
        pack,
        "[10:00:01] [main/INFO]: Loading\n[10:00:02] [main/ERROR]: Mixin apply failed bbb.mixins.json:M -> net.minecraft.class_1\n",
    );
    let after = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    let found = mixin_findings(&after);
    assert_eq!(found.len(), 1, "{after:#?}");
    assert_eq!(found[0].finding.param("risco"), Some("alto"));
    assert_eq!(found[0].finding.param("travamento"), Some("sim"));
    assert!(found[0].finding.evidence().iter().any(|e| matches!(e,
        Evidence::Log { file, line: 2, excerpt } if file == "output.log" && excerpt.contains("bbb.mixins.json"))));

    let view = xray_mod_impl(&state, pack, "mods/aaa.jar").await.unwrap();
    assert_eq!(view.state, XrayState::Ready);
    let report = view.report.unwrap();
    assert_eq!(report.overlaps.len(), 1);
    assert_eq!(report.overlaps[0].risk, Risk::High);
    assert!(matches!(&report.overlaps[0].elevators[..], [Elevator::Crash(c)] if c.line == 2));
    assert_eq!(view.names.get("mods/bbb.jar").map(String::as_str), Some("bbb.jar"));
}

/// O relatório de um mod: resumo, sobreposições e partes alteradas; item que não está no pack ou
/// sem jar.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relatorio_do_mod_nos_detalhes() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let (a, b) = (mixin_jar("aaa", true), mixin_jar("bbb", true));
    let plain = JarBuilder::new()
        .file("fabric.mod.json", fabric_mod_json("simples", "1", &[], &[], &[]))
        .build();
    let (pack, _root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[
            ("mods/aaa.jar", &a),
            ("mods/bbb.jar", &b),
            ("mods/simples.jar", &plain),
        ],
    )
    .await;

    let view = xray_mod_impl(&state, pack, "mods/aaa.jar").await.unwrap();
    assert_eq!(view.state, XrayState::Ready);
    assert!(!view.native_loader);
    let report = view.report.unwrap();
    assert_eq!(report.configs, vec!["aaa.mixins.json"]);
    assert_eq!((report.change_count, report.point_count, report.shared_point_count), (1, 1, 1));
    assert_eq!(report.overlaps[0].risk, Risk::High);
    assert_eq!(report.points[0].others, vec!["mods/bbb.jar"]);

    let simple = xray_mod_impl(&state, pack, "mods/simples.jar").await.unwrap();
    assert_eq!(simple.report.unwrap().change_count, 0);

    let error = xray_mod_impl(&state, pack, "mods/nao-existe.jar").await.unwrap_err();
    assert_eq!(
        error.code,
        ErrorCode::Project(ProjectErrorCode::ItemNotFound)
    );
}

/// O trecho do log vai sem dados pessoais (o nome do jogador vira marcador).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn citacao_do_travamento_vai_redigida() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    state
        .settings
        .update(crate::settings::SettingsPatch {
            player_name: Some("Steve_Teste".into()),
            ..Default::default()
        })
        .unwrap();
    let pack = PackId::new();
    crashed_session(
        &state,
        pack,
        "Steve_Teste caiu: Mixin apply failed a.mixins.json:X\n",
    );
    let citations = crash_citations_of(&state, pack);
    assert_eq!(citations.len(), 1);
    assert_eq!(citations[0].config, "a.mixins.json");
    assert!(!citations[0].excerpt.contains("Steve_Teste"), "{}", citations[0].excerpt);
    let _ = ItemRef::ModId { id: String::new() };
}

thread_local! {
    /// Arquivos de log lidos por esta thread.
    pub(super) static LOG_READS: Cell<u32> = const { Cell::new(0) };
    /// Vezes que esta thread leu o cofre do sistema para montar o redator.
    pub(super) static VAULT_READS: Cell<u32> = const { Cell::new(0) };
}

fn crash_citations_of(state: &AppState, pack: PackId) -> Vec<CrashCitation> {
    CrashSource::of(state, pack).citations()
}

/// app-diag-8: o log do travamento (até 32 MB) e o cofre são lidos fora da thread do runtime,
/// nos detalhes de um mod e em "Verificar agora".
#[tokio::test(flavor = "current_thread")]
async fn travamento_e_lido_fora_da_thread_do_runtime() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let (a, b) = (mixin_jar("aaa", false), mixin_jar("bbb", false));
    let (pack, _root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[("mods/aaa.jar", &a), ("mods/bbb.jar", &b)],
    )
    .await;
    crashed_session(&state, pack, "Mixin apply failed bbb.mixins.json:M\n");

    let view = xray_mod_impl(&state, pack, "mods/aaa.jar").await.unwrap();
    let report = view.report.unwrap();
    assert!(
        matches!(&report.overlaps[0].elevators[..], [Elevator::Crash(_)]),
        "o log foi lido: {report:#?}"
    );
    let details = (LOG_READS.take(), VAULT_READS.take());

    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_eq!(mixin_findings(&report).len(), 1, "o log foi lido: {report:#?}");
    let checked = (LOG_READS.take(), VAULT_READS.take());

    assert_eq!(
        (details, checked),
        ((0, 0), (0, 0)),
        "(logs, cofre) lidos na thread do runtime: detalhes e verificação"
    );
}

/// f-problemas-4: sem nenhuma config citada não há trecho a redigir, e o cofre não é lido.
#[test]
fn cofre_so_e_lido_quando_ha_citacao() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let pack = PackId::new();
    crashed_session(&state, pack, "java.lang.OutOfMemoryError\n");
    assert!(crash_citations_of(&state, pack).is_empty());
    assert_eq!((LOG_READS.take(), VAULT_READS.take()), (1, 0), "(logs, cofre)");

    let pack = PackId::new();
    crashed_session(&state, pack, "Mixin apply failed a.mixins.json:X\n");
    assert_eq!(crash_citations_of(&state, pack).len(), 1);
    assert_eq!((LOG_READS.take(), VAULT_READS.take()), (1, 1), "(logs, cofre)");
}

/// Mesma causa de app-sessao-teste-2: depois de "como o jogador recebe", o crash report citado é
/// o copiado na sessão, nunca o de mesmo nome na instância do pack. O `output.log` vem primeiro.
#[test]
fn crash_report_do_teste_do_jogador_vem_da_copia_na_sessao() {
    const REPORT: &str = "crash-reports/crash-client.txt";
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let pack = PackId::new();
    crashed_session(&state, pack, "Mixin apply failed log.mixins.json:X\n");
    let last = crate::test_session::sessions_of(&state.paths, pack).unwrap();
    let session = crate::test_session::session_dir(&state.paths, pack, &last[0].id).unwrap();
    let mut record = session.read_record().unwrap();
    let mode = serde_json::to_value(TestMode::AsPlayer).unwrap();
    record.extra.insert("mode".into(), mode);
    record.artifacts.crash_reports = vec![REPORT.into()];
    session.write_record(&record).unwrap();
    let kept = session.path().join(warden_instance::KEPT_DIR);
    let work = InstanceDirs::for_pack(&state.paths, pack).game_dir;
    for (game_dir, config) in [(kept, "jogador"), (work, "instancia")] {
        let file = game_dir.join(REPORT);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, format!("Mixin apply failed {config}.mixins.json:X\n")).unwrap();
    }

    let citations = crash_citations_of(&state, pack);
    let found: Vec<_> = citations.iter().map(|c| (c.config.as_str(), c.file.as_str())).collect();
    assert_eq!(
        found,
        [("log.mixins.json", "output.log"), ("jogador.mixins.json", REPORT)]
    );
}
