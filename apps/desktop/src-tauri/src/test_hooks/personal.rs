//! Configs pessoais no Testar (ADR-0067; SPEC T12 e T15): o `options.txt` e parentes ficam nos
//! dados do Warden e voltam para a instância em todo teste.
//!
//! - `before_prepare` (só na instância de teste do pack): deixa a instância e as cópias guardadas
//!   iguais, valendo a mais nova, para o Quick Play encontrar o `options.txt` inteiro quando
//!   gravar nele.
//! - `before_launch`: de novo, com a instância pronta e antes da linha de base da captura (por
//!   isso este gancho vem antes dela em [`super::registered`]): a cópia devolvida não aparece
//!   como mudança do teste.
//! - `after_exit`: guarda o que o jogo deixou nesses arquivos (a pessoa mudou o vídeo ou as
//!   teclas durante o teste). Erro aqui vira aviso do teste.
//!
//! O teste como servidor não tem preferências de quem joga: nenhum momento faz nada.

use serde_json::{Map, Value, json};

use super::{ExitContext, HookContext, TestHooks};
use crate::commands::configs_places::personal_of;
use crate::error::AppError;
use crate::test_session::TestMode;

/// Os ganchos das configs pessoais.
pub(crate) struct PersonalHooks;

/// Roda trabalho de disco fora do executor.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| AppError::internal(format!("configs pessoais: {error}")))?
}

/// Deixa a instância do teste e as cópias guardadas iguais.
async fn sync(context: &HookContext<'_>) -> Result<(), AppError> {
    let personal = personal_of(context.state, context.pack_id)?;
    let dirs = context.dirs.clone();
    let report = blocking(move || {
        personal
            .sync(&dirs)
            .map_err(|error| AppError::from_domain(&error))
    })
    .await?;
    if !report.restored.is_empty() || !report.saved.is_empty() {
        tracing::info!(
            devolvidas = report.restored.len(),
            guardadas = report.saved.len(),
            "configs pessoais sincronizadas com a instância do teste"
        );
    }
    Ok(())
}

#[async_trait::async_trait]
impl TestHooks for PersonalHooks {
    fn name(&self) -> &'static str {
        "personal"
    }

    async fn before_prepare(&self, context: &HookContext<'_>) -> Result<(), AppError> {
        // Na instância limpa do "como o jogador recebe", o instalador ainda vai escrever.
        let own = matches!(context.mode, TestMode::Normal | TestMode::Performance);
        // Antes do primeiro teste não há instância: quem a cria é a cópia do pack.
        if own && context.dirs.game_dir.is_dir() {
            sync(context).await?;
        }
        Ok(())
    }

    async fn before_launch(&self, context: &HookContext<'_>) -> Result<(), AppError> {
        if context.mode == TestMode::Server {
            return Ok(());
        }
        sync(context).await
    }

    async fn after_exit(
        &self,
        context: &HookContext<'_>,
        _exit: &ExitContext<'_>,
    ) -> Result<Map<String, Value>, AppError> {
        let mut fields = Map::new();
        if context.mode == TestMode::Server {
            return Ok(fields);
        }
        let personal = personal_of(context.state, context.pack_id)?;
        let dirs = context.dirs.clone();
        let saved = blocking(move || {
            personal
                .save_from(&dirs)
                .map_err(|error| AppError::from_domain(&error))
        })
        .await?;
        if !saved.is_empty() {
            fields.insert("personalSaved".into(), json!(saved));
        }
        Ok(fields)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::SystemTime;

    use warden_core::PackId;
    use warden_instance::InstanceDirs;
    use warden_launcher::outcome::{CrashArtifacts, Outcome};
    use warden_launcher::process::GameExit;
    use warden_launcher::quick_play::disable_accessibility_onboarding;
    use warden_launcher::session::SessionRecord;
    use warden_launcher::{GameSpec, LoaderSpec};

    use super::*;
    use crate::operations::OperationKind;
    use crate::state::AppState;
    use crate::state::tests::test_state;

    const SAVED: &str = "version:3955\nlang:pt_br\nkey_key.jump:key.keyboard.space\n";
    const NEWER: &str = "version:3955\nlang:pt_br\nkey_key.jump:key.keyboard.j\n";

    /// Os momentos do teste em que o gancho age.
    #[derive(Clone, Copy)]
    enum Step {
        Prepare,
        Launch,
        Exit,
    }

    /// Um pack registrado e as pastas da instância dele.
    fn pack(state: &AppState, root: &Path) -> (PackId, InstanceDirs) {
        fs::create_dir_all(root).unwrap();
        let record = warden_project::registry::PackRecord {
            id: PackId::new(),
            name: "Vale".into(),
            path: root.to_path_buf(),
            last_test: None,
            extra: std::collections::BTreeMap::new(),
        };
        let id = record.id;
        state.packs.insert(record).unwrap();
        let dirs = InstanceDirs::for_pack(&state.paths, id);
        fs::create_dir_all(&dirs.game_dir).unwrap();
        (id, dirs)
    }

    /// Roda o gancho nos momentos pedidos, como o Testar.
    async fn run(
        state: &AppState,
        id: PackId,
        dirs: &InstanceDirs,
        mode: TestMode,
        steps: &[Step],
    ) {
        let operation = state
            .operations
            .start(OperationKind::new("test.start"), Some(id), true);
        let profile = crate::test_profiles::resolve(state, id, None).unwrap();
        let context = HookContext {
            state,
            paths: &state.paths,
            pack_id: id,
            pack_root: &dirs.game_dir,
            dirs,
            mode,
            profile: &profile,
            operation: &operation,
            ignore_pack_errors: false,
            perf_profile: false,
        };
        for step in steps {
            match step {
                Step::Prepare => PersonalHooks.before_prepare(&context).await.unwrap(),
                Step::Launch => PersonalHooks.before_launch(&context).await.unwrap(),
                Step::Exit => {
                    let exit = GameExit {
                        outcome: Outcome::ClosedNormally,
                        exit_code: Some(0),
                        stop_requested: false,
                        duration_ms: 1_000,
                        artifacts: CrashArtifacts::default(),
                    };
                    let spec = GameSpec::new("1.21.1", LoaderSpec::Vanilla).unwrap();
                    let record = SessionRecord::from_exit(
                        SystemTime::now(),
                        &exit,
                        &spec,
                        21,
                        None,
                        &dirs.game_dir,
                    );
                    let exit = ExitContext {
                        exit: &exit,
                        session_dir: &dirs.state_dir,
                        record: &record,
                    };
                    PersonalHooks.after_exit(&context, &exit).await.unwrap();
                }
            }
        }
        operation.finish::<()>(Ok(())).unwrap();
    }

    fn write_options(dirs: &InstanceDirs, text: &str) {
        fs::write(dirs.game_dir.join("options.txt"), text).unwrap();
    }

    fn options(dirs: &InstanceDirs) -> String {
        fs::read_to_string(dirs.game_dir.join("options.txt")).unwrap()
    }

    fn stored(state: &AppState, id: PackId) -> String {
        let bytes = personal_of(state, id).unwrap().stored("options.txt");
        String::from_utf8(bytes.unwrap().unwrap()).unwrap()
    }

    /// `instance-4`: o Warden caiu com o jogo aberto (sem `after_exit`), ou a pessoa colou o
    /// arquivo dela na pasta de teste. Nos dois casos o próximo teste fica com o mais novo.
    #[tokio::test]
    async fn teclas_mais_novas_da_instancia_ficam_no_proximo_teste() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let (id, dirs) = pack(&state, &dir.path().join("pack"));
        write_options(&dirs, SAVED);
        for mode in [TestMode::Normal, TestMode::Performance] {
            write_options(&dirs, SAVED);
            run(
                &state,
                id,
                &dirs,
                mode,
                &[Step::Prepare, Step::Launch, Step::Exit],
            )
            .await;
            run(&state, id, &dirs, mode, &[Step::Prepare, Step::Launch]).await;
            write_options(&dirs, NEWER);
            run(&state, id, &dirs, mode, &[Step::Prepare, Step::Launch]).await;
            assert_eq!(options(&dirs), NEWER);
            assert_eq!(stored(&state, id), NEWER);
        }
    }

    /// O Quick Play grava no `options.txt` entre os dois momentos. Com o arquivo apagado e o
    /// teste cancelado no meio, a linha dele não pode passar por preferência mais nova; com o
    /// teste até o fim, ela fica (sem ela, a tela de boas-vindas segura a entrada no mundo).
    #[tokio::test]
    async fn linha_do_quick_play_nao_apaga_as_preferencias() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let (id, dirs) = pack(&state, &dir.path().join("pack"));
        write_options(&dirs, SAVED);
        run(&state, id, &dirs, TestMode::Normal, &[Step::Exit]).await;

        fs::remove_file(dirs.game_dir.join("options.txt")).unwrap();
        run(&state, id, &dirs, TestMode::Normal, &[Step::Prepare]).await;
        disable_accessibility_onboarding(&dirs.game_dir).unwrap();
        // Cancelado aqui. O teste seguinte:
        run(&state, id, &dirs, TestMode::Normal, &[Step::Prepare]).await;
        disable_accessibility_onboarding(&dirs.game_dir).unwrap();
        run(&state, id, &dirs, TestMode::Normal, &[Step::Launch]).await;
        let expected = format!("{SAVED}onboardAccessibility:false\n");
        assert_eq!(options(&dirs), expected);
        assert_eq!(stored(&state, id), expected);
    }

    /// "Testar como o jogador recebe": a instância limpa só recebe a cópia depois do instalador,
    /// e o que ela guardou no fim chega à instância normal.
    #[tokio::test]
    async fn copia_do_teste_como_o_jogador_chega_a_instancia_normal() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let (id, dirs) = pack(&state, &dir.path().join("pack"));
        write_options(&dirs, SAVED);
        run(&state, id, &dirs, TestMode::Normal, &[Step::Exit]).await;

        let clean = InstanceDirs {
            game_dir: dir.path().join("limpa/minecraft"),
            state_dir: dir.path().join("limpa/state"),
        };
        fs::create_dir_all(&clean.game_dir).unwrap();
        run(&state, id, &clean, TestMode::AsPlayer, &[Step::Prepare]).await;
        assert!(!clean.game_dir.join("options.txt").exists());
        // O instalador trouxe o do pack: valem as preferências de quem testa.
        write_options(&clean, "lang:en_us\n");
        run(&state, id, &clean, TestMode::AsPlayer, &[Step::Launch]).await;
        assert_eq!(options(&clean), SAVED);
        write_options(&clean, NEWER);
        run(&state, id, &clean, TestMode::AsPlayer, &[Step::Exit]).await;

        run(
            &state,
            id,
            &dirs,
            TestMode::Normal,
            &[Step::Prepare, Step::Launch],
        )
        .await;
        assert_eq!(options(&dirs), NEWER);
        assert_eq!(stored(&state, id), NEWER);
    }

    #[tokio::test]
    async fn teste_como_servidor_nao_mexe_nas_preferencias() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let (id, dirs) = pack(&state, &dir.path().join("pack"));
        write_options(&dirs, SAVED);
        run(&state, id, &dirs, TestMode::Normal, &[Step::Exit]).await;
        write_options(&dirs, NEWER);
        run(
            &state,
            id,
            &dirs,
            TestMode::Server,
            &[Step::Prepare, Step::Launch, Step::Exit],
        )
        .await;
        assert_eq!(options(&dirs), NEWER);
        assert_eq!(stored(&state, id), SAVED);
    }

    /// Sem a pasta do jogo (antes do primeiro teste), nada é criado: a cópia do pack a cria.
    #[tokio::test]
    async fn sem_instancia_o_preparo_nao_cria_nada() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let (id, dirs) = pack(&state, &dir.path().join("pack"));
        let personal = personal_of(&state, id).unwrap();
        personal.store("options.txt", SAVED.as_bytes()).unwrap();
        fs::remove_dir(&dirs.game_dir).unwrap();
        run(&state, id, &dirs, TestMode::Normal, &[Step::Prepare]).await;
        assert!(!dirs.game_dir.exists());
    }
}
