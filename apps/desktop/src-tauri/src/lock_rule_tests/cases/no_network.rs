//! Comandos sem rede: casos do pacote `conferir-comandos-sem-rede`.
//!
//! Cada caso roda o comando até o fim com a rede presa e confere o que ele fez: um comando que
//! desistisse antes do trabalho não provaria nada. O pack tem mods do Modrinth sem jar, os caches
//! estão vazios e há uma chave da CurseForge: quem quisesse consultar teria o que consultar.

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use secrecy::SecretString;
use tempfile::TempDir;
use warden_ai::proposals::ProposalKind;
use warden_core::{CancellationToken, PackId};
use warden_diagnostics::pretest::asks_for_original_fabric_api;
use warden_instance::{
    CaptureApplyRequest, CaptureDecision, CaptureResolution, CaptureStatus, InstanceDirs,
    capture_after_exit_with, load_capture, take_baseline,
};
use warden_launcher::outcome::{CrashArtifacts, Outcome};
use warden_launcher::process::GameExit;
use warden_launcher::session::{SessionDir, SessionRecord};
use warden_launcher::{GameSpec, LoaderSpec};
use warden_project::configs::ConfigOrigin;
use warden_project::meta::MetaUpdate;
use warden_project::optional::OptionSettings;
use warden_project::side::SideChoice;
use warden_project::transaction::PackTransaction;
use warden_secrets::SecretKind;
use warden_versioning::{
    Identity, InitialPoint, Moment, PackRepo, RestoreTarget, SafetyReason, SaveVersion,
};

use super::{CONVERSATION, PROPOSAL, save_proposal, setup};
use crate::ai_tools::proposals::{apply, review};
use crate::bisect_session::tests::{fabric_jar, sha256};
use crate::commands::diagnostics::crash::{SESSION_FIELD, crash_of_session};
use crate::commands::inventory::pack_root;
use crate::commands::{
    capture, configs, configs_form, configs_places, duplicates, github, inventory, item_options,
    pack_meta, versioning,
};
use crate::error::AppError;
use crate::lock_rule_tests::gate::NetGate;
use crate::lock_rule_tests::support::{packwiz, save_curseforge_key};
use crate::lock_rule_tests::templates::{Failure, no_network};
use crate::state::AppState;

type Setup = (TempDir, NetGate, Arc<AppState>, PackId);

const MOD: &str = "mods/mod-0.pw.toml";
const CONFIG: &str = "config/vale-server.toml";
const SAVED: &str = "a = 1\n";
const CHANGED: &str = "a = 2\n";

/// Um pack com `mods` mods do Modrinth, a config [`CONFIG`] e a versão 1.0.0 salva.
async fn pack_with_history(mods: usize) -> Setup {
    let setup = setup(mods).await;
    let (_, _, state, pack) = &setup;
    save_curseforge_key(state);
    let root = root(state, *pack);
    let identity = Identity::for_pack("Autor", None);
    let when = Moment::now_utc();
    let repo = PackRepo::init(&root, InitialPoint::Created, &identity, when).unwrap();
    let mut transaction = PackTransaction::new(root);
    transaction.write(CONFIG, SAVED.into()).unwrap();
    transaction
        .commit(&packwiz(state), &CancellationToken::new())
        .await
        .unwrap();
    repo.save_version(&SaveVersion {
        version: "1.0.0",
        tag_message: "## 1.0.0\n",
        identity: &identity,
        when,
        mark_final: false,
    })
    .unwrap();
    setup
}

fn root(state: &AppState, pack: PackId) -> PathBuf {
    pack_root(state, pack).unwrap()
}

fn read(state: &AppState, pack: PackId, path: &str) -> String {
    std::fs::read_to_string(root(state, pack).join(path)).unwrap()
}

/// Molde B no comando que `command` monta com o estado e o pack. Devolve o que ele devolveu.
async fn without_network<T: Debug + Send + 'static, F>(
    (_, gate, state, pack): &Setup,
    command: impl FnOnce(Arc<AppState>, PackId) -> F,
) -> Result<T, Failure>
where
    F: Future<Output = Result<T, AppError>> + Send + 'static,
{
    let command = command(Arc::clone(state), *pack);
    Ok(no_network(gate, *pack, command).await?.unwrap())
}

// Itens.

pub(crate) async fn set_side() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let changed = without_network(&setup, |state, pack| async move {
        let cli = packwiz(&state);
        inventory::set_side_impl(&state, &cli, pack, &[MOD.into()], SideChoice::Client).await
    })
    .await?;
    assert_eq!(changed, [MOD]);
    assert!(read(&setup.2, setup.3, MOD).contains("side = \"client\""));
    Ok(())
}

pub(crate) async fn set_pinned() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let changed = without_network(&setup, |state, pack| async move {
        let cli = packwiz(&state);
        item_options::set_pinned_impl(&state, &cli, pack, &[MOD.into()], true).await
    })
    .await?;
    assert_eq!(changed, [MOD]);
    assert!(read(&setup.2, setup.3, MOD).contains("pin = true"));
    Ok(())
}

pub(crate) async fn set_optional() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let changed = without_network(&setup, |state, pack| async move {
        let cli = packwiz(&state);
        let settings = OptionSettings {
            description: "Só se quiser".into(),
            default: false,
        };
        item_options::set_optional_impl(&state, &cli, pack, MOD, Some(&settings)).await
    })
    .await?;
    assert_eq!(changed, [MOD]);
    assert!(read(&setup.2, setup.3, MOD).contains("optional = true"));
    Ok(())
}

/// Dois mods: a remoção cria também o ponto de segurança. Estão na versão salva, então nenhum
/// vai para a Lixeira do sistema.
pub(crate) async fn remove_items() -> Result<(), Failure> {
    let setup = pack_with_history(2).await;
    let mods = [MOD.to_owned(), "mods/mod-1.pw.toml".to_owned()];
    let wanted = mods.clone();
    let removed = without_network(&setup, |state, pack| async move {
        inventory::remove_impl(&state, &packwiz(&state), pack, &wanted).await
    })
    .await?;
    assert_eq!(removed, mods);
    let root = root(&setup.2, setup.3);
    assert!(mods.iter().all(|path| !root.join(path).exists()));
    let points = PackRepo::open(&root).unwrap().safety_points().unwrap();
    assert_eq!(points.len(), 1);
    Ok(())
}

// Configs e a captura do teste.

/// No pack e na instância de teste.
pub(crate) async fn write_config() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let in_test = InstanceDirs::for_pack(&setup.2.paths, setup.3)
        .game_dir
        .join(CONFIG);
    std::fs::create_dir_all(in_test.parent().unwrap()).unwrap();
    std::fs::write(&in_test, SAVED).unwrap();
    without_network(&setup, |state, pack| async move {
        let cli = packwiz(&state);
        let hash = sha256(SAVED.as_bytes());
        for (cli, origin) in [
            (Some(&cli), ConfigOrigin::Pack),
            (None, ConfigOrigin::Instance),
        ] {
            configs::write_impl(&state, cli, pack, origin, CONFIG, CHANGED, &hash).await?;
        }
        Ok(())
    })
    .await?;
    assert_eq!(read(&setup.2, setup.3, CONFIG), CHANGED);
    assert_eq!(std::fs::read_to_string(in_test).unwrap(), CHANGED);
    Ok(())
}

pub(crate) async fn set_preserve() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let changed = without_network(&setup, |state, pack| async move {
        configs_form::preserve_impl(&state, &packwiz(&state), pack, CONFIG, true).await
    })
    .await?;
    assert!(changed);
    assert!(read(&setup.2, setup.3, "index.toml").contains("preserve = true"));
    Ok(())
}

pub(crate) async fn copy_to_defaultconfigs() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    without_network(&setup, |state, pack| async move {
        configs_form::copy_impl(&state, &packwiz(&state), pack, CONFIG, false).await
    })
    .await?;
    let copy = read(&setup.2, setup.3, "defaultconfigs/vale-server.toml");
    assert_eq!(copy, SAVED);
    Ok(())
}

/// "Tirar do pack" e "Trazer para o pack" em lote (ADR-0172): a config salva numa versão sai do
/// pack para o teste e volta.
pub(crate) async fn bring_and_take_out_configs() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let (kept, removed, brought) = without_network(&setup, |state, pack| async move {
        let cli = packwiz(&state);
        let paths = || vec![CONFIG.to_owned()];
        let kept = configs_places::kept_in_versions_impl(&state, pack, paths()).await?;
        let removed = configs_places::take_out_impl(&state, &cli, pack, paths(), false).await?;
        let brought = configs_places::bring_many_impl(&state, &cli, pack, paths()).await?;
        Ok((kept, removed, brought))
    })
    .await?;
    assert_eq!(
        (kept.as_slice(), removed, brought),
        ([CONFIG.to_owned()].as_slice(), 1, 1)
    );
    assert_eq!(read(&setup.2, setup.3, CONFIG), SAVED);
    Ok(())
}

/// A conferência da proposta e o Aplicar.
pub(crate) async fn edit_config_proposal() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let change = ProposalKind::EditConfig {
        path: CONFIG.into(),
        key: vec!["a".into()],
        value: "2".into(),
    };
    save_proposal(&setup.2, setup.3, change);
    without_network(&setup, |state, pack| {
        Box::pin(async move {
            let token = review(&state, pack, CONVERSATION, PROPOSAL).await?.token;
            apply(&state, pack, CONVERSATION, PROPOSAL, &token).await
        })
    })
    .await?;
    assert_eq!(read(&setup.2, setup.3, CONFIG), CHANGED);
    Ok(())
}

const NEW_CONFIG: &str = "config/criada-no-jogo.toml";
const SESSION: &str = "sessao";

/// Um teste já terminado em que o jogo criou uma config.
async fn finished_test() -> (Setup, InstanceDirs) {
    let setup = pack_with_history(1).await;
    let root = root(&setup.2, setup.3);
    let dirs = InstanceDirs::for_pack(&setup.2.paths, setup.3);
    std::fs::create_dir_all(dirs.game_dir.join("config")).unwrap();
    take_baseline(&dirs, &root).unwrap();
    std::fs::write(dirs.game_dir.join(NEW_CONFIG), CHANGED).unwrap();
    capture_after_exit_with(&dirs, &root, SESSION, &BTreeSet::new())
        .unwrap()
        .unwrap();
    (setup, dirs)
}

pub(crate) async fn apply_capture() -> Result<(), Failure> {
    let (setup, _) = finished_test().await;
    let request = CaptureApplyRequest {
        session_id: SESSION.into(),
        files: vec![CaptureDecision {
            path: NEW_CONFIG.into(),
            resolution: CaptureResolution::Take,
            expected_pack_sha256: None,
        }],
        option_keys: Vec::new(),
        expected_options_sha256: None,
    };
    let applied = without_network(&setup, |state, pack| async move {
        capture::apply_impl(&state, &packwiz(&state), pack, request).await
    })
    .await?;
    assert_eq!(applied.files, [NEW_CONFIG]);
    assert_eq!(read(&setup.2, setup.3, NEW_CONFIG), CHANGED);
    Ok(())
}

pub(crate) async fn discard_capture() -> Result<(), Failure> {
    let (setup, dirs) = finished_test().await;
    without_network(&setup, |state, pack| async move {
        capture::discard_impl(&state, pack, SESSION.into()).await
    })
    .await?;
    let status = load_capture(&dirs.state_dir).unwrap().unwrap().status;
    assert_eq!(status, CaptureStatus::Discarded);
    Ok(())
}

// Histórico, pack, instância e diagnóstico.

/// Volta o pack a `target` depois de mudar [`CONFIG`].
async fn restore(setup: Setup, target: RestoreTarget) -> Result<(), Failure> {
    std::fs::write(root(&setup.2, setup.3).join(CONFIG), CHANGED).unwrap();
    let report = without_network(&setup, |state, pack| async move {
        versioning::restore_core(&state, pack, target, Moment::now_utc()).await
    })
    .await?;
    assert_eq!(report.written, [CONFIG]);
    assert_eq!(read(&setup.2, setup.3, CONFIG), SAVED);
    Ok(())
}

pub(crate) async fn restore_version() -> Result<(), Failure> {
    let target = RestoreTarget::Version("1.0.0".into());
    restore(pack_with_history(1).await, target).await
}

pub(crate) async fn recover_safety_point() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let point = PackRepo::open(&root(&setup.2, setup.3))
        .unwrap()
        .create_safety_point(
            &SafetyReason::HygieneCleanup,
            &Identity::for_pack("Autor", None),
            Moment::now_utc(),
        )
        .unwrap();
    restore(setup, RestoreTarget::SafetyPoint(point.name)).await
}

pub(crate) async fn discard_unsaved() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    std::fs::write(root(&setup.2, setup.3).join(CONFIG), CHANGED).unwrap();
    without_network(&setup, |state, pack| async move {
        versioning::discard_core(&state, &packwiz(&state), pack, CONFIG).await
    })
    .await?;
    assert_eq!(read(&setup.2, setup.3, CONFIG), SAVED);
    Ok(())
}

pub(crate) async fn update_meta() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    without_network(&setup, |state, pack| async move {
        let update = MetaUpdate {
            name: "Vale Novo".into(),
            author: "Autor".into(),
            description: String::new(),
        };
        pack_meta::update_meta_impl(&state, pack, &update).await
    })
    .await?;
    assert!(read(&setup.2, setup.3, "pack.toml").contains("name = \"Vale Novo\""));
    assert_eq!(setup.2.packs.get(setup.3).unwrap().name, "Vale Novo");
    Ok(())
}

pub(crate) async fn recreate_instance() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let game = InstanceDirs::for_pack(&setup.2.paths, setup.3).game_dir;
    std::fs::create_dir_all(game.join("saves/Mundo")).unwrap();
    std::fs::create_dir_all(game.join("config")).unwrap();
    without_network(&setup, |state, pack| async move {
        pack_meta::recreate_impl(&state, pack, true).await
    })
    .await?;
    assert!(game.join("saves/Mundo").is_dir());
    assert!(!game.join("config").exists());
    Ok(())
}

/// Com o token guardado: a situação mostrada não vem do GitHub.
pub(crate) async fn github_status() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let token = SecretString::from("token-de-teste".to_owned());
    setup.2.secrets.set(SecretKind::Github, &token).unwrap();
    let status = without_network(&setup, |state, pack| async move {
        github::status_impl(&state, pack).await
    })
    .await?;
    assert!(status.token_configured);
    assert_eq!(status.minecraft.as_deref(), Some("1.20.1"));
    Ok(())
}

/// "Verificar agora" dos itens repetidos e a página depois dela, com um jar na instância e o
/// outro mod sem jar: quem quisesse baixar ou consultar teria o quê.
pub(crate) async fn repeated_items() -> Result<(), Failure> {
    let setup = setup(2).await;
    let dirs = InstanceDirs::for_pack(&setup.2.paths, setup.3);
    std::fs::create_dir_all(dirs.game_dir.join("mods")).unwrap();
    let jar = dirs.game_dir.join("mods/mod-0-1.0.0.jar");
    std::fs::write(jar, fabric_jar("alfa", &[])).unwrap();
    let (checked, page) = without_network(&setup, |state, pack| async move {
        let checked = duplicates::run_impl(&state, pack).await?;
        let page = duplicates::get_impl(&state, pack).await?;
        Ok((checked, page))
    })
    .await?;
    let view = checked.unwrap();
    assert_eq!((view.report.mods, view.unread), (1, 1));
    assert_eq!(page, Some(view));
    Ok(())
}

/// Uma sessão gravada sem a análise: ela é feita agora, com o pack e os jars da instância.
pub(crate) async fn diagnose_crash() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let dirs = InstanceDirs::for_pack(&setup.2.paths, setup.3);
    std::fs::create_dir_all(dirs.game_dir.join("mods")).unwrap();
    let jar = dirs.game_dir.join("mods/mod-0-1.0.0.jar");
    std::fs::write(jar, fabric_jar("alfa", &[])).unwrap();
    let started = SystemTime::now();
    let session = SessionDir::create(&dirs.state_dir.join("sessions"), started).unwrap();
    std::fs::write(
        session.output_log(),
        "[12:00:01] [main/ERROR] [minecraft/Main]: java.lang.OutOfMemoryError: Java heap space\n",
    )
    .unwrap();
    let exit = GameExit {
        outcome: Outcome::Crashed,
        exit_code: Some(1),
        stop_requested: false,
        duration_ms: 1_000,
        artifacts: CrashArtifacts::default(),
    };
    let game = GameSpec::new("1.20.1", LoaderSpec::Vanilla).unwrap();
    let record = SessionRecord::from_exit(started, &exit, &game, 17, None, &dirs.game_dir);
    session.write_record(&record).unwrap();
    let id = session.path().file_name().unwrap().to_string_lossy();
    let id = id.into_owned();
    let diagnosis = without_network(&setup, |state, pack| async move {
        crash_of_session(&state, pack, &id).await
    })
    .await?;
    assert!(diagnosis.found_cause, "{diagnosis:?}");
    stored_diagnosis_that_asks_for_fabric_api(&setup).await
}

/// O resultado já gravado que cita a Fabric API original, numa sessão de `NeoForge`, também lê o
/// pack: com a trava de leitura, solta antes dos jars e sem rede.
async fn stored_diagnosis_that_asks_for_fabric_api(setup: &Setup) -> Result<(), Failure> {
    let log = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../crates/warden-diagnostics/tests/corpus/\
         spike-tentativa1-falhou-diferente-dependencia/output.log"
    ));
    let dirs = InstanceDirs::for_pack(&setup.2.paths, setup.3);
    let started = SystemTime::now() + Duration::from_secs(1);
    let session = SessionDir::create(&dirs.state_dir.join("sessions"), started).unwrap();
    std::fs::write(session.output_log(), log).unwrap();
    let exit = GameExit {
        outcome: Outcome::Crashed,
        exit_code: Some(1),
        stop_requested: false,
        duration_ms: 1_000,
        artifacts: CrashArtifacts::default(),
    };
    let loader = LoaderSpec::NeoForge {
        version: "21.1.93".into(),
    };
    let game = GameSpec::new("1.21.1", loader).unwrap();
    let mut record = SessionRecord::from_exit(started, &exit, &game, 21, None, &dirs.game_dir);
    session.write_record(&record).unwrap();
    let id = session.path().file_name().unwrap().to_string_lossy();
    let id = id.into_owned();
    let asked = id.clone();
    let fresh = without_network(setup, |state, pack| async move {
        crash_of_session(&state, pack, &asked).await
    })
    .await?;
    assert!(
        fresh
            .findings
            .iter()
            .any(|entry| asks_for_original_fabric_api(&entry.finding)),
        "{fresh:?}"
    );
    record.extra.insert(
        SESSION_FIELD.to_owned(),
        serde_json::to_value(&fresh).unwrap(),
    );
    session.write_record(&record).unwrap();
    let stored = without_network(setup, |state, pack| async move {
        crash_of_session(&state, pack, &id).await
    })
    .await?;
    assert_eq!(stored, fresh, "sem o Connector no pack, nada muda");
    Ok(())
}

mod tests {
    #[tokio::test]
    async fn mudar_o_lado_nao_usa_a_rede() {
        super::set_side().await.unwrap();
    }

    #[tokio::test]
    async fn fixar_a_versao_nao_usa_a_rede() {
        super::set_pinned().await.unwrap();
    }

    #[tokio::test]
    async fn marcar_como_opcional_nao_usa_a_rede() {
        super::set_optional().await.unwrap();
    }

    #[tokio::test]
    async fn remover_mods_nao_usa_a_rede() {
        super::remove_items().await.unwrap();
    }

    #[tokio::test]
    async fn gravar_uma_config_nao_usa_a_rede() {
        super::write_config().await.unwrap();
    }

    #[tokio::test]
    async fn ligar_o_preserve_nao_usa_a_rede() {
        super::set_preserve().await.unwrap();
    }

    #[tokio::test]
    async fn copiar_para_defaultconfigs_nao_usa_a_rede() {
        super::copy_to_defaultconfigs().await.unwrap();
    }

    #[tokio::test]
    async fn tirar_configs_do_pack_e_trazer_de_volta_nao_usa_a_rede() {
        super::bring_and_take_out_configs().await.unwrap();
    }

    #[tokio::test]
    async fn proposta_de_mudar_uma_config_nao_usa_a_rede() {
        super::edit_config_proposal().await.unwrap();
    }

    #[tokio::test]
    async fn trazer_mudancas_do_teste_nao_usa_a_rede() {
        super::apply_capture().await.unwrap();
    }

    #[tokio::test]
    async fn descartar_mudancas_do_teste_nao_usa_a_rede() {
        super::discard_capture().await.unwrap();
    }

    #[tokio::test]
    async fn voltar_para_uma_versao_nao_usa_a_rede() {
        super::restore_version().await.unwrap();
    }

    #[tokio::test]
    async fn recuperar_um_ponto_de_seguranca_nao_usa_a_rede() {
        super::recover_safety_point().await.unwrap();
    }

    #[tokio::test]
    async fn descartar_a_alteracao_de_uma_config_nao_usa_a_rede() {
        super::discard_unsaved().await.unwrap();
    }

    #[tokio::test]
    async fn mudar_as_informacoes_do_pack_nao_usa_a_rede() {
        super::update_meta().await.unwrap();
    }

    #[tokio::test]
    async fn recriar_a_instancia_nao_usa_a_rede() {
        super::recreate_instance().await.unwrap();
    }

    #[tokio::test]
    async fn situacao_da_publicacao_nao_usa_a_rede() {
        super::github_status().await.unwrap();
    }

    #[tokio::test]
    async fn itens_repetidos_nao_usam_a_rede() {
        super::repeated_items().await.unwrap();
    }

    #[tokio::test]
    async fn analisar_um_travamento_nao_usa_a_rede() {
        super::diagnose_crash().await.unwrap();
    }
}
