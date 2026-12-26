//! O Testar (SPEC T13; ROADMAP L-04): do clique em Testar ao jogo fechado.
//!
//! Etapas, cada uma com o progresso na operação `test.start` (painel Tarefas e canal do
//! comando):
//! 1. ganchos `before_prepare` ([`crate::test_hooks`]; "Verificar o pack", da D-03);
//! 2. **Preparar o Minecraft**: escolhe e, se faltar, baixa o Java (`warden-java`, ADR-0029)
//!    e instala o jogo e o loader com a versão exata do `pack.toml` (`warden-launcher`);
//! 3. **Copiar o pack para o teste** ([`crate::pack_sync`]): só o que mudou; remove o que saiu;
//!    nunca toca nos mundos. O pack fica livre durante os downloads, e o que roda e vai para a
//!    sessão é o estado dele na última cópia;
//! 4. ganchos `before_launch` ("Verificação final", da D-03; linha de base da C-03);
//! 5. **Abrir o jogo**: memória automática, argumentos do teste (com o G1 no perfil padrão),
//!    jogador offline; o processo é supervisionado pela `warden-launcher` e as linhas vão para
//!    o console em lotes de até 50 ms;
//! 6. o jogo fechou: ganchos `after_exit`, `session.json` com os campos do Testar
//!    ([`records`]), retenção das sessões e o "último teste" de Meus packs.
//!
//! Um jogo por vez no Warden inteiro: [`TestSessions`] guarda o teste ativo, avisa cada
//! mudança pelo evento `game-state` e recusa um segundo teste com `app.GAME_ALREADY_RUNNING`.
//!
//! O modo "como o jogador recebe" (L-07) troca os passos 2 e 3 pela instalação do zero pelo
//! link do pack numa instância limpa ([`as_player`]); o resto é o mesmo.

pub(crate) mod as_player;
mod console;
mod fake;
mod launch_plan;
pub(crate) mod records;
mod server_mode;
mod system;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use warden_core::{AppPaths, CancellationToken, PackId, ProgressSink as _};
use warden_instance::{
    DownloadCache, GameRequirement, InstallerCache, InstanceDirs, MaterializeOptions, ModifiedFile,
    OnModified, OptionalChoices, OptionalSelection, Sources,
};
use warden_java::{JavaChoiceRequest, LoaderKind, RuntimeLease};
use warden_launcher::outcome::Outcome;
use warden_launcher::process::{
    GameEvent, GameEvents, GameExit, GameHandle, GameProcess, SpawnOptions,
};
use warden_launcher::session::{
    KEEP_CLOSED_SESSIONS, SessionDir, SessionRecord, list_sessions, prune_closed,
};
use warden_launcher::{
    CatalogForgeResolver, EngineDirs, GameSpec, InstalledGame, JavaRuntime, LauncherEngine,
    LoaderSpec, OfflineProfile, PortableMcEngine,
};

pub(crate) use self::as_player::report_of as player_report_of;
pub(crate) use self::console::{ConsoleBuffer, read_output_log};
pub use self::console::{ConsoleLevel, ConsoleLine, ConsoleOrigin, ConsoleStream};
pub(crate) use self::launch_plan::{PlanInput, choose_memory, launch_options};
pub(crate) use self::records::{
    TestSessionSummary, last_test_value, pack_tree_hash, pack_tree_hash_of, parse_rfc3339_utc_ms,
};
pub(crate) use self::server_mode::{ServerSide, server_log_path, server_side};
pub(crate) use self::system::{available_memory_mb, total_memory_mb};

use self::fake::FakeGame;
use self::launch_plan::JAVA8_WARN_ABOVE_MB;
use self::records::{PackTree, ProfileSignature, SessionExtras};
use self::system::MachineFingerprint;
use crate::commands::configs_places::{personal_of, personal_paths};
use crate::error::{AppError, AppErrorCode};
use crate::events::{GamePhase, GameState, OperationEvent};
use crate::operations::{OperationHandle, OperationKind};
use crate::pack_sync::{CopyTarget, PackSync, Reading, SyncRules, Synced};
use crate::state::AppState;
use crate::test_hooks::{ExitContext, GameContext, HookContext, TestHooks};
use crate::test_profiles::{OnLaunch, TestProfile};

/// Tipo da operação do teste.
pub(crate) const TEST_START: OperationKind = OperationKind::new("test.start");

/// Etapa "Abrir o jogo" (as outras vêm da `warden-java`, da `warden-launcher` e da
/// `warden-instance`).
pub(crate) const STAGE_LAUNCH: &str = "test.launch";
/// Texto da etapa "Abrir o jogo".
const STAGE_LAUNCH_LABEL: &str = "teste:etapa.abrir";
/// Etapa "Escolhendo o Java".
pub(crate) const STAGE_JAVA: &str = "test.java";
/// Texto da etapa "Escolhendo o Java".
const STAGE_JAVA_LABEL: &str = "teste:etapa.java";
/// Etapa em que o jogo travou e uma janela que ele abriu continua aberta (ADR-0151). A
/// interface conhece este id (`LiveViews.tsx`).
const STAGE_WINDOW_OPEN: &str = "test.windowOpen";
/// Texto da etapa da janela que ficou aberta.
const STAGE_WINDOW_OPEN_LABEL: &str = "teste:etapa.janelaAberta";

/// Intervalo dos lotes de linhas do console (ARCHITECTURE §4.3).
const CONSOLE_BATCH: Duration = Duration::from_millis(50);

/// Quanto o "Fechar o Warden" espera o jogo fechar e a sessão ser gravada.
pub(crate) const QUIT_WAIT: Duration = Duration::from_secs(10);

/// Modo do teste (ARCHITECTURE §4.1): o normal, o "como o jogador recebe" (L-07), o perfil de
/// desempenho (L-12, com o gancho [`crate::test_hooks`] `perf_profile`) e o "como servidor"
/// (L-09, em [`server_mode`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TestMode {
    /// Teste normal.
    #[default]
    Normal,
    /// Testar como o jogador recebe (L-07).
    AsPlayer,
    /// Testar com perfil de desempenho (L-12).
    Performance,
    /// Testar como servidor (L-09).
    Server,
}

/// O pedido de teste.
#[allow(clippy::struct_excessive_bools)] // opções independentes do contrato do IPC
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct TestRequest {
    /// Modo.
    pub(crate) mode: TestMode,
    /// Perfil do teste (id; `None` = o perfil ativo do pack, escolhido no menu ▾; L-08).
    pub(crate) profile: Option<String>,
    /// Substituir pela versão do pack os arquivos que mudaram na instância durante o teste
    /// anterior (resposta ao `app.TEST_INSTANCE_CHANGED`).
    pub(crate) replace_instance_changes: bool,
    /// "Testar mesmo assim": testar apesar dos erros do pré-teste (resposta ao
    /// `app.TEST_PACK_HAS_ERRORS`, D-03).
    pub(crate) ignore_pack_errors: bool,
    /// Testar como servidor: "Só o servidor" (sem abrir o jogo; L-09). Fora desse modo, não
    /// vale.
    pub(crate) server_only: bool,
    /// Testar como servidor com o perfil de desempenho: o Warden liga o spark do servidor pelo
    /// console quando o jogo abre e desliga no fim (L-12). Só vale no modo servidor com o jogo
    /// (o modo [`TestMode::Performance`] já é o perfil de desempenho no jogo).
    pub(crate) performance: bool,
}

/// O teste ativo.
struct Active {
    state: GameState,
    cancel: Option<CancellationToken>,
    game: Option<GameHandle>,
    console: ConsoleBuffer,
    notify: Notify,
}

/// Quem recebe cada mudança do `game-state`.
pub(crate) type Notify = Arc<dyn Fn(&GameState) + Send + Sync>;

/// O jogo do Warden (um por vez) e o motor do launcher.
pub(crate) struct TestSessions {
    active: Mutex<Option<Active>>,
    busy: watch::Sender<bool>,
    engine: Arc<dyn LauncherEngine>,
    fake: Option<FakeGame>,
    /// "Como o jogador recebe" (L-07): de onde vêm os jars do instalador e, nos testes e no
    /// E2E, os ajustes do Java do instalador.
    player: as_player::PlayerConfig,
    /// O servidor simulado do E2E (com o jogo simulado; L-09).
    fake_server: Option<crate::server_session::FakeServer>,
    #[cfg(test)]
    launch_tweak: Option<LaunchTweak>,
    /// Endereço da CurseForge simulada (testes dos downloads manuais, L-06).
    #[cfg(test)]
    pub(crate) curseforge_base: Option<String>,
    /// Prazo curto do servidor do mundo de teste, só para o teste do tempo esgotado (D-12).
    #[cfg(test)]
    pub(crate) world_ready_limit: std::sync::OnceLock<Duration>,
}

/// Ajuste da abertura, só nos testes: o roteiro com o jogo real entra no mundo como a matriz
/// da L-05 (Quick Play ou servidor local, `fabric.noGui`, áudio nulo). No app, entrar direto
/// no mundo é do perfil do teste (L-08).
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct LaunchTweak {
    /// Muda as opções antes da linha de comando ser montada.
    pub(crate) options: Arc<dyn Fn(&mut warden_launcher::LaunchOptions) + Send + Sync>,
    /// Variáveis de ambiente acrescentadas ao jogo.
    pub(crate) env: Vec<(String, String)>,
    /// A linha de comando do jogo é recusada (um erro ao preparar a abertura).
    pub(crate) refuse_command: bool,
}

impl std::fmt::Debug for TestSessions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestSessions")
            .field("active", &self.current().map(|state| state.pack_id))
            .field("fake", &self.fake.is_some())
            .finish_non_exhaustive()
    }
}

impl TestSessions {
    /// O motor do portablemc nas pastas do app, com o catálogo para achar as versões do Forge.
    pub(crate) fn new(paths: &AppPaths, catalog: &warden_catalog::Catalog) -> Self {
        let engine = PortableMcEngine::new(
            EngineDirs::for_app(paths),
            Some(Arc::new(CatalogForgeResolver::new(Arc::new(
                catalog.clone(),
            )))),
        );
        Self::with_engine(Arc::new(engine), FakeGame::from_env())
    }

    fn with_engine(engine: Arc<dyn LauncherEngine>, fake: Option<FakeGame>) -> Self {
        if fake.is_some() {
            tracing::warn!("jogo simulado do E2E ligado: o Testar não abre o Minecraft");
        }
        let fake_server = fake
            .as_ref()
            .and_then(|_| crate::server_session::FakeServer::from_env());
        Self {
            active: Mutex::new(None),
            busy: watch::channel(false).0,
            engine,
            fake,
            player: as_player::PlayerConfig::from_env(),
            fake_server,
            #[cfg(test)]
            launch_tweak: None,
            #[cfg(test)]
            curseforge_base: None,
            #[cfg(test)]
            world_ready_limit: std::sync::OnceLock::new(),
        }
    }

    /// Com o jogo simulado (`WardenFakeGame` em `class_dir`) no lugar do motor: testes de
    /// outras partes do app que abrem o jogo (busca do culpado, D-12).
    #[cfg(test)]
    pub(crate) fn with_fake_game(
        engine_root: &Path,
        class_dir: PathBuf,
        java: PathBuf,
        major: u32,
    ) -> Self {
        let engine = PortableMcEngine::new(EngineDirs::under(engine_root), None);
        Self::with_engine(
            Arc::new(engine),
            Some(FakeGame::new(class_dir, java, major)),
        )
    }

    /// O mesmo, com a abertura ajustada (testes).
    #[cfg(test)]
    pub(crate) fn with_launch_tweak(mut self, tweak: LaunchTweak) -> Self {
        self.launch_tweak = Some(tweak);
        self
    }

    /// O mesmo, com a CurseForge simulada (testes).
    #[cfg(test)]
    pub(crate) fn with_curseforge_base(mut self, base: String) -> Self {
        self.curseforge_base = Some(base);
        self
    }

    /// O mesmo, com o bootstrap e o installer baixados de `<base>/<nome do arquivo>` (testes).
    #[cfg(test)]
    pub(crate) fn with_installer_base(mut self, base: warden_http::Url) -> Self {
        self.player.installer_base = Some(base);
        self
    }

    fn lock(&self) -> MutexGuard<'_, Option<Active>> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// O servidor simulado do E2E, quando ligado junto com o jogo simulado (L-09).
    pub(crate) fn fake_server(&self) -> Option<&crate::server_session::FakeServer> {
        self.fake_server.as_ref()
    }

    /// O Java do jogo simulado do E2E, quando ligado: a validação do pacote para servidor
    /// (E-03) abre o servidor simulado com ele.
    pub(crate) fn fake_java(&self) -> Option<JavaRuntime> {
        self.fake.as_ref().map(FakeGame::java)
    }

    /// O cache do bootstrap e do installer (`cache/installer`), com o endereço dos testes e do
    /// E2E: o "Testar como o jogador recebe" e o pacote para servidor (E-03) usam os mesmos jars.
    pub(crate) fn installer_cache(&self, paths: &AppPaths) -> InstallerCache {
        InstallerCache::new(paths.cache_dir().join("installer"))
            .with_base(self.player.installer_base.clone())
    }

    /// O mesmo, com o servidor simulado na pasta dada (testes).
    #[cfg(test)]
    pub(crate) fn with_fake_server(mut self, class_dir: PathBuf) -> Self {
        self.fake_server = Some(crate::server_session::FakeServer::new(class_dir));
        self
    }

    /// O jogo aberto (ou em preparação), se houver.
    pub(crate) fn current(&self) -> Option<GameState> {
        self.lock().as_ref().map(|active| active.state.clone())
    }

    /// Confere que nada usa a instância do pack: teste em preparação, jogo aberto (sozinho ou
    /// com o servidor local) ou busca do culpado, que também se registram aqui. A trava do pack
    /// não responde isso: o teste só a segura para ler e copiar (ARCHITECTURE §15). Erros:
    /// `app.GAME_ALREADY_RUNNING`.
    pub(crate) fn ensure_closed(&self, pack_id: PackId) -> Result<(), AppError> {
        match self.current().filter(|game| game.pack_id == pack_id) {
            Some(game) => Err(already_running(&game)),
            None => Ok(()),
        }
    }

    /// As linhas do console do teste ativo do pack (vazio sem teste ativo nesse pack).
    pub(crate) fn live_console(&self, pack_id: PackId) -> Vec<ConsoleLine> {
        self.lock()
            .as_ref()
            .filter(|active| active.state.pack_id == pack_id)
            .map(|active| active.console.snapshot())
            .unwrap_or_default()
    }

    /// O número da próxima linha do console do teste ativo do pack.
    pub(crate) fn console_position(&self, pack_id: PackId) -> u64 {
        self.lock()
            .as_ref()
            .filter(|active| active.state.pack_id == pack_id)
            .map_or(0, |active| active.console.next_seq())
    }

    /// As linhas do console do teste ativo do pack a partir do número `seq`.
    pub(crate) fn console_since(&self, pack_id: PackId, seq: u64) -> Vec<ConsoleLine> {
        self.lock()
            .as_ref()
            .filter(|active| active.state.pack_id == pack_id)
            .map(|active| active.console.since(seq))
            .unwrap_or_default()
    }

    /// Começa um teste (ou a busca do culpado, D-12, que conta como jogo). Erros:
    /// `app.GAME_ALREADY_RUNNING`, com o pack do jogo aberto.
    pub(crate) fn begin(
        &self,
        state: GameState,
        notify: Notify,
    ) -> Result<ActiveGuard<'_>, AppError> {
        let mut active = self.lock();
        if let Some(open) = active.as_ref() {
            return Err(already_running(&open.state));
        }
        notify(&state);
        *active = Some(Active {
            state,
            cancel: None,
            game: None,
            console: ConsoleBuffer::default(),
            notify,
        });
        drop(active);
        self.busy.send_replace(true);
        Ok(ActiveGuard { sessions: self })
    }

    /// O jogo aberto pela busca do culpado (D-12): "Parar jogo" e "Fechar o Warden" o
    /// encerram como o do teste.
    pub(crate) fn attach_game(&self, game: Option<GameHandle>, cancel: Option<CancellationToken>) {
        self.update(|active| {
            active.game = game;
            active.cancel = cancel;
        });
    }

    /// A alça do jogo do teste ativo, também depois que ele fechou.
    fn game(&self) -> Option<GameHandle> {
        self.lock().as_ref().and_then(|active| active.game.clone())
    }

    /// Se há um processo de jogo registrado (em "Só o servidor", não há).
    pub(crate) fn has_game(&self) -> bool {
        self.lock()
            .as_ref()
            .is_some_and(|active| active.game.is_some())
    }

    /// Muda o teste ativo e avisa.
    fn update(&self, change: impl FnOnce(&mut Active)) {
        let notice = {
            let mut guard = self.lock();
            let Some(active) = guard.as_mut() else {
                return;
            };
            let before = active.state.clone();
            change(active);
            (active.state != before).then(|| (active.state.clone(), Arc::clone(&active.notify)))
        };
        if let Some((state, notify)) = notice {
            notify(&state);
        }
    }

    /// Guarda e numera linhas do console; devolve as numeradas.
    fn push_console(&self, lines: Vec<ConsoleLine>) -> Vec<ConsoleLine> {
        self.lock()
            .as_mut()
            .map(|active| active.console.push(lines))
            .unwrap_or_default()
    }

    /// "Parar jogo" (ou cancelar a preparação) do teste do pack. Volta quando o jogo saiu.
    /// Erros: `app.NO_GAME_RUNNING`.
    pub(crate) async fn stop(&self, pack_id: PackId) -> Result<(), AppError> {
        let (game, cancel) = {
            let guard = self.lock();
            let active = guard
                .as_ref()
                .filter(|active| active.state.pack_id == pack_id)
                .ok_or_else(|| AppError::new(AppErrorCode::NoGameRunning))?;
            (active.game.clone(), active.cancel.clone())
        };
        match (game, cancel) {
            (Some(game), _) => game.stop().await,
            (None, Some(cancel)) => cancel.cancel(),
            (None, None) => {}
        }
        Ok(())
    }

    /// Fecha o que estiver aberto e espera o teste terminar (sessão gravada), por até `wait`.
    /// Devolve se terminou a tempo.
    pub(crate) async fn stop_all(&self, wait: Duration) -> bool {
        if let Some(state) = self.current() {
            let _ = self.stop(state.pack_id).await;
        }
        let mut busy = self.busy.subscribe();
        tokio::time::timeout(wait, busy.wait_for(|busy| !busy))
            .await
            .is_ok()
    }
}

/// Erro "já existe um jogo em execução".
fn already_running(state: &GameState) -> AppError {
    AppError::new(AppErrorCode::GameAlreadyRunning)
        .with_param("packId", state.pack_id.to_string())
        .with_param("packName", state.pack_name.clone())
}

/// Libera o "um jogo por vez" quando o teste termina, de qualquer jeito.
pub(crate) struct ActiveGuard<'a> {
    sessions: &'a TestSessions,
}

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        let finished = self.sessions.lock().take();
        if let Some(mut active) = finished {
            active.state.state = GamePhase::Exited;
            (active.notify)(&active.state);
        }
        self.sessions.busy.send_replace(false);
    }
}

/// Para onde vão os eventos do teste.
#[derive(Clone)]
pub(crate) struct TestSink {
    /// O canal do comando.
    pub(crate) events: Arc<dyn Fn(OperationEvent) + Send + Sync>,
    /// O evento `game-state`.
    pub(crate) game_state: Notify,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Testa o pack: prepara, abre o jogo e espera ele fechar. Devolve a sessão gravada.
pub(crate) async fn run_test(
    state: &AppState,
    pack_id: PackId,
    request: TestRequest,
    sink: TestSink,
) -> Result<TestSessionSummary, AppError> {
    let record = state
        .packs
        .get(pack_id)
        .map_err(|error| AppError::from_domain(&error))?;
    let profile = crate::test_profiles::resolve(state, pack_id, request.profile.as_deref())?;
    let initial = GameState {
        pack_id,
        pack_name: record.name.clone(),
        state: GamePhase::Preparing,
        session_id: None,
        operation_id: None,
        profile: (!profile.is_default()).then(|| profile.id.clone()),
        started_at_ms: now_ms(),
    };
    let tests = &state.tests;
    let _active = tests.begin(initial, Arc::clone(&sink.game_state))?;
    let events = Arc::clone(&sink.events);
    let handle = state
        .operations
        .start(TEST_START, Some(pack_id), true)
        .with_events(move |event| events(event));
    let token = handle.token().clone();
    tests.update(|active| {
        active.state.operation_id = Some(handle.id());
        active.cancel = Some(token);
    });
    let result = Runner {
        state,
        pack_id,
        request,
        profile,
        sink,
        handle: &handle,
    }
    .run()
    .await;
    handle.finish(result)
}

/// O erro dos arquivos que mudaram na instância e a cópia substituiria.
fn instance_changed(files: &[ModifiedFile]) -> AppError {
    let list: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    AppError::new(AppErrorCode::TestInstanceChanged)
        .with_param("count", files.len().to_string())
        .with_param(
            "files",
            list.iter().take(20).copied().collect::<Vec<_>>().join("\n"),
        )
        .with_detail(list.join("\n"))
}

/// O que a preparação descobriu.
struct Prepared {
    pack_root: PathBuf,
    dirs: InstanceDirs,
    /// Onde a sessão é gravada (a da instância de teste do pack, também no modo "como o
    /// jogador recebe", cuja instância é apagada no fim).
    sessions_dir: PathBuf,
    spec: GameSpec,
    pack_version: Option<String>,
    pack_tree: Option<PackTree>,
    mod_count: usize,
    game: InstalledGame,
    java: JavaRuntime,
    java_id: Option<String>,
    /// O mundo do Quick Play (perfil com "Entrar direto no mundo de teste"; L-08).
    quick_play_world: Option<String>,
    _lease: Option<RuntimeLease>,
}

/// Um teste em andamento.
struct Runner<'a> {
    state: &'a AppState,
    pack_id: PackId,
    request: TestRequest,
    /// O perfil do teste (L-08).
    profile: TestProfile,
    sink: TestSink,
    handle: &'a OperationHandle,
}

impl Runner<'_> {
    async fn run(self) -> Result<TestSessionSummary, AppError> {
        // Quem apaga arquivos da instância segura a escrita e confere antes se há um teste
        // registrado, como este já está: daqui em diante, ninguém mexe nela (ARCHITECTURE §15).
        drop(
            self.state
                .locks
                .read_cancellable(self.pack_id, self.handle)
                .await?,
        );
        if self.request.mode == TestMode::AsPlayer {
            // Em caixa: o estado deste caminho não pesa no futuro do teste normal.
            return Box::pin(self.run_as_player()).await;
        }
        let pack_root = crate::commands::inventory::pack_root(self.state, self.pack_id)?;
        let dirs = InstanceDirs::for_pack(&self.state.paths, self.pack_id);
        let hooks = crate::test_hooks::registered();
        self.run_hooks(&hooks, &pack_root, &dirs, Moment::BeforePrepare)
            .await?;
        if self.request.mode == TestMode::Server {
            return self.run_server(&hooks, dirs).await;
        }
        let prepared = self.prepare(dirs, None).await?;
        self.run_hooks(
            &hooks,
            &prepared.pack_root,
            &prepared.dirs,
            Moment::BeforeLaunch,
        )
        .await?;
        self.play(&hooks, prepared).await
    }

    async fn run_hooks(
        &self,
        hooks: &[Arc<dyn TestHooks>],
        pack_root: &Path,
        dirs: &InstanceDirs,
        moment: Moment,
    ) -> Result<(), AppError> {
        let context = self.hook_context(pack_root, dirs);
        for hook in hooks {
            self.handle.ensure_not_cancelled()?;
            let result = match moment {
                Moment::BeforePrepare => hook.before_prepare(&context).await,
                Moment::BeforeLaunch => hook.before_launch(&context).await,
            };
            result.inspect_err(|error| {
                tracing::info!(hook = hook.name(), code = %error.code, "gancho interrompeu o teste");
            })?;
        }
        Ok(())
    }

    fn hook_context<'b>(&'b self, pack_root: &'b Path, dirs: &'b InstanceDirs) -> HookContext<'b> {
        HookContext {
            state: self.state,
            paths: &self.state.paths,
            pack_id: self.pack_id,
            pack_root,
            dirs,
            mode: self.request.mode,
            profile: &self.profile,
            operation: self.handle,
            ignore_pack_errors: self.request.ignore_pack_errors,
            perf_profile: self.request.mode == TestMode::Performance
                || (self.request.mode == TestMode::Server
                    && self.request.performance
                    && !self.request.server_only),
        }
    }

    /// Passos 2 e 3: Java, Minecraft e a cópia do pack, também para a pasta do servidor local
    /// (`server`), se houver. Se o Minecraft ou o loader do pack mudar até a cópia, o Java e o
    /// jogo são preparados de novo: o jogo nunca abre com o loader de antes.
    async fn prepare(
        &self,
        dirs: InstanceDirs,
        server: Option<&InstanceDirs>,
    ) -> Result<Prepared, AppError> {
        let mut sync = self.pack_sync()?;
        let mut info = self.read_info().await?;
        let (info, spec, (java, java_id, lease), game) = loop {
            let spec = game_spec(&info.requirement)?;
            let java = self.choose_java(&info.requirement, &spec).await?;
            let game = self.install_game(&spec, &java.0, &info.root).await?;
            let targets = || {
                let game = self.game_target(&dirs);
                let server = server.map(|dirs| self.server_target(dirs));
                std::iter::once(game).chain(server).collect()
            };
            match self
                .copy_pack(&mut sync, &info.requirement, targets)
                .await?
            {
                Synced::Copied(copied) => break (copied, spec, java, game),
                Synced::Stopped(changed) => info = changed,
            }
        };
        let quick_play_world = self.prepare_quick_play(&spec, &dirs).await?;
        Ok(Prepared {
            sessions_dir: dirs.state_dir.join("sessions"),
            pack_root: info.root,
            dirs,
            spec,
            pack_version: info.version,
            pack_tree: info.tree,
            mod_count: info.mod_count,
            game,
            java,
            java_id,
            quick_play_world,
            _lease: lease,
        })
    }

    /// O pack como está agora, para escolher o Java e o jogo. O que a sessão guarda é o da
    /// cópia ([`Runner::copy_pack`]).
    async fn read_info(&self) -> Result<PackInfo, AppError> {
        let _lock = self
            .state
            .locks
            .read_cancellable(self.pack_id, self.handle)
            .await?;
        let root = crate::commands::inventory::pack_root(self.state, self.pack_id)?;
        blocking(move || read_pack_info(&root)).await
    }

    /// Escolhe e, se faltar, baixa o Java do jogo (`warden-java`, ADR-0029), respeitando o
    /// Java do perfil do teste. Com o jogo simulado do E2E, o Java dele.
    async fn choose_java(
        &self,
        requirement: &GameRequirement,
        spec: &GameSpec,
    ) -> Result<(JavaRuntime, Option<String>, Option<RuntimeLease>), AppError> {
        if let Some(fake) = &self.state.tests.fake {
            return Ok((fake.java(), None, None));
        }
        self.handle.stage(STAGE_JAVA, STAGE_JAVA_LABEL);
        let request = JavaChoiceRequest {
            user_choice: self.profile.fields.java.clone(),
            ..JavaChoiceRequest::automatic(
                &requirement.minecraft,
                loader_kind(&spec.loader),
                spec.loader.version(),
            )
        };
        let java_service = self.state.java.clone();
        let choice = blocking(move || Ok(java_service.choose(&request)?)).await?;
        let runtime = self
            .handle
            .run_cancellable(async {
                Ok(self
                    .state
                    .java
                    .ensure_choice(&choice, self.handle, self.handle.token())
                    .await?)
            })
            .await?;
        let lease = self.state.java.lease(&runtime.id);
        Ok((
            JavaRuntime::from_installed(&runtime),
            Some(runtime.id.to_string()),
            Some(lease),
        ))
    }

    /// Instala o jogo e o loader com a versão exata (`warden-launcher`); com o jogo simulado
    /// do E2E, o programa simulado.
    async fn install_game(
        &self,
        spec: &GameSpec,
        java: &JavaRuntime,
        pack_root: &Path,
    ) -> Result<InstalledGame, AppError> {
        if let Some(fake) = &self.state.tests.fake {
            return Ok(fake.installed(spec, pack_root));
        }
        self.handle
            .run_cancellable(async {
                self.state
                    .tests
                    .engine
                    .install(spec, java, self.handle, self.handle.token())
                    .await
                    .map_err(|error| install_error(&error))
            })
            .await
    }

    /// "Entrar direto no mundo de teste" (L-08): o mundo do Quick Play, ou `None` (menu
    /// principal) com um aviso quando a versão não aceita ou não há mundo. Na 1.21+, grava
    /// `onboardAccessibility:false` no `options.txt` antes da linha de base da captura (os
    /// ganchos `before_launch` vêm depois), porque a tela de boas-vindas de acessibilidade
    /// segura o Quick Play (S-R5-3 §4.1).
    async fn prepare_quick_play(
        &self,
        spec: &GameSpec,
        dirs: &InstanceDirs,
    ) -> Result<Option<String>, AppError> {
        let OnLaunch::World { world } = &self.profile.fields.on_launch else {
            return Ok(None);
        };
        let minecraft = spec.minecraft.as_str().to_owned();
        if !warden_launcher::quick_play::quick_play_support(&minecraft).is_supported() {
            self.handle.warn(
                AppError::new(AppErrorCode::TestQuickPlayUnsupported)
                    .with_param("minecraft", &minecraft),
            );
            return Ok(None);
        }
        let game_dir = dirs.game_dir.clone();
        let wanted = world.clone();
        blocking(move || {
            let Some(world) = crate::test_profiles::quick_play_world(&game_dir, wanted.as_deref())
            else {
                return Ok(None);
            };
            if warden_launcher::quick_play::needs_accessibility_onboarding_off(&minecraft) {
                warden_launcher::quick_play::disable_accessibility_onboarding(&game_dir).map_err(
                    |error| {
                        AppError::internal(format!("gravar o options.txt da instância: {error}"))
                    },
                )?;
            }
            Ok(Some(world))
        })
        .await
        .inspect(|world| {
            if world.is_none() {
                self.handle
                    .warn(AppError::new(AppErrorCode::TestQuickPlayNoWorld));
            }
        })
    }

    /// A cópia do teste: arquivo alterado na instância pede a decisão da pessoa.
    fn pack_sync(&self) -> Result<PackSync<'_>, AppError> {
        let rules = SyncRules {
            failures_first: true,
            needs_review: instance_changed,
        };
        PackSync::new(self.state, self.pack_id, self.handle, rules)
    }

    /// Passo 3: copia o pack para as pastas de `targets`, montadas a cada volta porque as
    /// configs pessoais e os opcionais podem mudar durante os downloads. Para antes de copiar se
    /// o pack não pede mais o jogo instalado (`installed`).
    async fn copy_pack(
        &self,
        sync: &mut PackSync<'_>,
        installed: &GameRequirement,
        targets: impl Fn() -> Vec<CopyTarget>,
    ) -> Result<Synced<PackInfo>, AppError> {
        let targets = &targets;
        sync.copy(|root| async move {
            let info = blocking(move || read_pack_info(&root)).await?;
            Ok(if info.requirement == *installed {
                Reading::Copy {
                    read: info,
                    targets: targets(),
                }
            } else {
                Reading::Stop(info)
            })
        })
        .await
    }

    /// A instância de teste.
    fn game_target(&self, dirs: &InstanceDirs) -> CopyTarget {
        let options = MaterializeOptions {
            on_modified: if self.request.replace_instance_changes {
                OnModified::Overwrite
            } else {
                OnModified::Pause
            },
            optionals: self.optionals(),
            // Configs pessoais (ADR-0067): a cópia do pack não toca nelas.
            personal: personal_paths(self.state, self.pack_id),
            // Ilegíveis: a linha de cima já avisou, e a conferência fica para o próximo teste.
            unmarked: personal_of(self.state, self.pack_id).ok(),
            ..MaterializeOptions::default()
        };
        CopyTarget {
            dirs: dirs.clone(),
            options,
        }
    }

    /// Os opcionais do perfil com escolhas próprias (L-08); sem elas, os da instância.
    fn optionals(&self) -> OptionalSelection {
        self.profile
            .fields
            .optionals
            .clone()
            .map_or(OptionalSelection::Saved, |choices| {
                OptionalSelection::Explicit(OptionalChoices { choices })
            })
    }

    /// Passo 5: a linha de comando com a memória, os argumentos e o jogador do teste.
    fn plan_launch(&self, prepared: &Prepared) -> Result<Launch, AppError> {
        self.plan_launch_with(prepared, &LaunchExtra::default())
    }

    /// [`Runner::plan_launch`] com o que a busca do culpado (D-12) ou o servidor local (L-09)
    /// acrescentam. Com o servidor local (`extra.server_port`), o jogo entra nele pelo Quick
    /// Play.
    fn plan_launch_with(
        &self,
        prepared: &Prepared,
        extra: &LaunchExtra,
    ) -> Result<Launch, AppError> {
        let global = self.state.settings.get();
        let settings = &self.profile.fields;
        let machine = MachineFingerprint::current();
        let memory = choose_memory(
            settings.memory,
            global.test_memory,
            prepared.mod_count,
            machine.memory_mb,
        );
        if prepared.java.major <= 8 && memory.mb > JAVA8_WARN_ABOVE_MB {
            self.handle.warn(
                AppError::new(AppErrorCode::TestMemoryHighJava8)
                    .with_param("memoryMb", memory.mb.to_string()),
            );
        }
        if !memory.auto && crate::test_profiles::memory_above_ram(memory.mb, machine.memory_mb) {
            self.handle.warn(
                AppError::new(AppErrorCode::TestMemoryAboveRam)
                    .with_param("memoryMb", memory.mb.to_string())
                    .with_param("totalMb", machine.memory_mb.unwrap_or_default().to_string()),
            );
        }
        let player = OfflineProfile::from_name(&global.player_name)
            .map_err(|error| AppError::from_domain(&error))?;
        let mut options = launch_options(PlanInput {
            game_dir: prepared.dirs.game_dir.clone(),
            state_dir: prepared.dirs.state_dir.clone(),
            java: prepared.java.clone(),
            memory_mb: memory.mb,
            user_jvm_args: settings.jvm_args.clone(),
            player,
        });
        crate::test_profiles::apply_quick_play(&mut options, prepared.quick_play_world.as_deref());
        if self.request.mode == TestMode::Performance {
            // L-12: o registro detalhado do Forge moderno e do NeoForge só neste teste.
            options
                .extra_jvm_args
                .extend(crate::test_hooks::perf_profile_jvm_args(&prepared.spec));
        }
        options
            .system_props
            .extend(extra.system_props.iter().cloned());
        if extra.quick_play_path.is_some() {
            options.quick_play_path.clone_from(&extra.quick_play_path);
        }
        if let Some(port) = extra.server_port {
            server_mode::join_server(&mut options, port);
        }
        let perf_flags = crate::test_profiles::perf_flags(&options.extra_jvm_args);
        if !perf_flags.is_empty() {
            self.handle.warn(
                AppError::new(AppErrorCode::TestPerfFlags).with_param("args", perf_flags.join(" ")),
            );
        }
        let signature = ProfileSignature::new(
            memory,
            settings
                .java
                .as_ref()
                .map_or_else(|| "auto".to_owned(), ToString::to_string),
            prepared.java.major,
            options.extra_jvm_args.clone(),
            settings.window.signature(),
            settings.on_launch.signature(),
        );
        #[cfg(test)]
        if let Some(tweak) = &self.state.tests.launch_tweak {
            (tweak.options)(&mut options);
            if tweak.refuse_command {
                return Err(AppError::internal(
                    "linha de comando do jogo recusada (teste)",
                ));
            }
        }
        let mut command = self
            .state
            .tests
            .engine
            .command(&prepared.game, &options)
            .map_err(|error| AppError::from_domain(&error))?;
        crate::test_profiles::append_window(&mut command, settings.window);
        #[cfg(test)]
        if let Some(tweak) = &self.state.tests.launch_tweak {
            command.env.extend(tweak.env.iter().cloned());
        }
        Ok(Launch {
            command,
            memory,
            signature,
            machine,
            jvm_args: options.extra_jvm_args,
            mod_count: prepared.mod_count,
        })
    }

    /// Passos 5 e 6: abre o jogo, acompanha e grava a sessão.
    async fn play(
        &self,
        hooks: &[Arc<dyn TestHooks>],
        prepared: Prepared,
    ) -> Result<TestSessionSummary, AppError> {
        self.handle.ensure_not_cancelled()?;
        self.handle.stage(STAGE_LAUNCH, STAGE_LAUNCH_LABEL);
        let launch = self.plan_launch(&prepared)?;
        let opened = OpenedSession::create(prepared.sessions_dir.clone())?;
        self.play_in(hooks, prepared, launch, opened, None).await
    }

    /// Passos 5 e 6 numa sessão já criada: abre o jogo, acompanha e grava a sessão. Com o
    /// servidor local aberto (L-09), ele é parado quando o jogo fecha e entra no registro.
    async fn play_in(
        &self,
        hooks: &[Arc<dyn TestHooks>],
        prepared: Prepared,
        launch: Launch,
        opened: OpenedSession,
        server: Option<server_mode::ServerLink<'_>>,
    ) -> Result<TestSessionSummary, AppError> {
        let OpenedSession {
            sessions_dir,
            first_launch,
            session,
            session_id,
        } = opened;
        let (process, events) = GameProcess::spawn(
            &launch.command,
            SpawnOptions {
                output_log: Some(session.output_log()),
                // A janela do Crash Assistant aparece como para o jogador (D16, ADR-0151).
                keep_open_on_crash: self.request.mode == TestMode::AsPlayer,
                ..SpawnOptions::default()
            },
        )
        .await
        .map_err(|error| AppError::from_domain(&error))?;
        let started_at = process.started_at();
        let started_ms = started_at.duration_since(UNIX_EPOCH).map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        });
        tracing::info!(pid = process.pid(), %session_id, game = %prepared.spec, "jogo aberto");

        let game = process.handle();
        self.state.tests.update(|active| {
            active.state.state = GamePhase::Running;
            active.state.session_id = Some(session_id.clone());
            active.game = Some(game.clone());
        });
        self.game_started(hooks, &prepared, &launch, &process, &game, &session)
            .await;
        self.console(vec![ConsoleLine::warden(
            "console.abrindo",
            ConsoleLevel::Info,
            started_ms,
            [
                ("jogo", prepared.spec.to_string()),
                ("java", prepared.java.major.to_string()),
                ("memoriaMb", launch.memory.mb.to_string()),
            ],
        )]);

        // Cancelar a operação (painel Tarefas) com o jogo aberto é o mesmo que "Parar jogo".
        let stop_on_cancel = {
            let token = self.handle.token().clone();
            tokio::spawn(async move {
                token.cancelled().await;
                game.stop().await;
            })
        };
        let exit = self.supervise(hooks, events, started_ms).await;
        stop_on_cancel.abort();
        let exit = match exit {
            Some(exit) => exit,
            None => process
                .wait()
                .await
                .map_err(|error| AppError::from_domain(&error))?,
        };
        self.console(vec![exit_line(&exit, now_ms())]);

        let extras = SessionExtras {
            session_id: session_id.clone(),
            pack_id: self.pack_id,
            started_at_ms: started_ms,
            mode: self.request.mode,
            profile: self.profile.id.clone(),
            pack_tree: prepared.pack_tree.clone(),
            memory: launch.memory,
            java_runtime: prepared.java_id.clone(),
            mod_count: prepared.mod_count,
            profile_signature: launch.signature,
            machine: launch.machine,
            first_launch,
        };
        let mut record = SessionRecord::from_exit(
            started_at,
            &exit,
            &prepared.spec,
            prepared.java.major,
            prepared.pack_version.clone(),
            &prepared.dirs.game_dir,
        );
        extras.apply(&mut record);
        let hook_fields = self
            .after_exit(hooks, &prepared, &exit, &session, &record)
            .await;
        record.extra.extend(hook_fields);
        let mut outcome = exit.outcome;
        if let Some(server) = server {
            outcome = server_mode::worst(outcome, server.finish(self, &mut record).await);
        }
        let summary = TestSessionSummary::from_record(&session_id, &record);
        self.finish_session(&session, &record, &sessions_dir, outcome)?;
        Ok(summary)
    }

    /// O jogo travou e a janela que ele abriu (a do Crash Assistant) continua na tela: avisa e
    /// espera a pessoa fechá-la, clicar em "Parar jogo" ou cancelar a operação. A sessão já está
    /// gravada.
    async fn wait_open_window(&self) {
        let Some(game) = self.state.tests.game().filter(GameHandle::is_open) else {
            return;
        };
        self.handle
            .stage(STAGE_WINDOW_OPEN, STAGE_WINDOW_OPEN_LABEL);
        self.console(vec![ConsoleLine::warden(
            "console.janelaAberta",
            ConsoleLevel::Warn,
            now_ms(),
            [],
        )]);
        tokio::select! {
            () = game.closed() => {}
            () = self.handle.token().cancelled() => {
                game.stop().await;
                game.closed().await;
            }
        }
    }

    /// Passo 5: ganchos `on_game_started`, logo depois de abrir o jogo.
    async fn game_started(
        &self,
        hooks: &[Arc<dyn TestHooks>],
        prepared: &Prepared,
        launch: &Launch,
        process: &GameProcess,
        game: &GameHandle,
        session: &SessionDir,
    ) {
        let context = self.hook_context(&prepared.pack_root, &prepared.dirs);
        let game_context = GameContext {
            pid: process.pid(),
            started_at: process.started_at(),
            game,
            spec: &prepared.spec,
            pack_version: prepared.pack_version.as_deref(),
            session_dir: session.path(),
            events: &self.sink.events,
            memory_mb: launch.memory.mb,
            pack_suggestion_mb: launch.pack_suggestion_mb(),
            jvm_args: &launch.jvm_args,
            game_env: &launch.command.env,
        };
        for hook in hooks {
            hook.on_game_started(&context, &game_context).await;
        }
    }

    /// Passo 6: ganchos `after_exit`. Um erro vira aviso; a sessão é gravada do mesmo jeito.
    async fn after_exit(
        &self,
        hooks: &[Arc<dyn TestHooks>],
        prepared: &Prepared,
        exit: &GameExit,
        session: &SessionDir,
        record: &SessionRecord,
    ) -> serde_json::Map<String, serde_json::Value> {
        let context = self.hook_context(&prepared.pack_root, &prepared.dirs);
        let mut fields = serde_json::Map::new();
        for hook in hooks {
            let exit_context = ExitContext {
                exit,
                session_dir: session.path(),
                record,
            };
            match hook.after_exit(&context, &exit_context).await {
                Ok(more) => fields.extend(more),
                Err(error) => self.handle.warn(error),
            }
        }
        fields
    }

    /// Lê os eventos do jogo até ele sair, mandando as linhas em lotes (e cada uma aos
    /// ganchos).
    async fn supervise(
        &self,
        hooks: &[Arc<dyn TestHooks>],
        mut events: GameEvents,
        started_ms: u64,
    ) -> Option<GameExit> {
        let mut pending: Vec<ConsoleLine> = Vec::new();
        let mut ticker = tokio::time::interval(CONSOLE_BATCH);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(GameEvent::Line(line)) => {
                        for hook in hooks {
                            hook.on_game_line(&line);
                        }
                        pending.push(ConsoleLine::from_game(line, Some(started_ms)));
                    }
                    Some(GameEvent::Exited(exit)) => {
                        self.console(std::mem::take(&mut pending));
                        return Some(exit);
                    }
                    None => {
                        self.console(std::mem::take(&mut pending));
                        return None;
                    }
                },
                _ = ticker.tick() => {
                    if !pending.is_empty() {
                        self.console(std::mem::take(&mut pending));
                    }
                }
            }
        }
    }

    /// Guarda as linhas no console e manda pelo canal.
    fn console(&self, lines: Vec<ConsoleLine>) {
        if lines.is_empty() {
            return;
        }
        let numbered = self.state.tests.push_console(lines);
        (self.sink.events)(OperationEvent::Console { lines: numbered });
    }

    /// Grava o `session.json`, aplica a retenção e o "último teste" de Meus packs.
    fn finish_session(
        &self,
        session: &SessionDir,
        record: &SessionRecord,
        sessions_dir: &Path,
        outcome: Outcome,
    ) -> Result<(), AppError> {
        session
            .write_record(record)
            .map_err(|error| AppError::from_domain(&error))?;
        match prune_closed(sessions_dir, KEEP_CLOSED_SESSIONS) {
            Ok(removed) if !removed.is_empty() => {
                tracing::info!(removed = removed.len(), "sessões antigas apagadas");
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "retenção das sessões não terminou"),
        }
        if let Err(error) = self
            .state
            .packs
            .set_last_test(self.pack_id, Some(last_test_value(outcome)))
        {
            tracing::warn!(%error, "último teste não gravado em packs.json");
        }
        // A nota de saúde de Meus packs com o teste que acabou (D-08).
        crate::commands::health::refresh_logged(self.state, self.pack_id);
        Ok(())
    }
}

/// O que a busca do culpado (D-12) e o servidor local (L-09) acrescentam à abertura:
/// propriedades de sistema (`fabric.noGui`, `fml.queryResult`), o arquivo do
/// `--quickPlayPath` e a porta do servidor em que o jogo entra.
#[derive(Debug, Clone, Default)]
pub(crate) struct LaunchExtra {
    /// Propriedades de sistema.
    pub(crate) system_props: Vec<(String, String)>,
    /// `--quickPlayPath` (relativo ao `gameDir`).
    pub(crate) quick_play_path: Option<String>,
    /// A porta do servidor local em que o jogo entra (Quick Play ou `--server`/`--port`).
    pub(crate) server_port: Option<u16>,
}

/// O jogo do pack instalado para outra pasta (a instância de cada rodada da busca do culpado,
/// D-12): o Java e o jogo escolhidos e instalados como no Testar, com o perfil ativo do pack,
/// sem copiar o pack para a instância de teste.
pub(crate) struct BisectGame {
    prepared: Prepared,
    profile: TestProfile,
}

impl std::fmt::Debug for BisectGame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BisectGame")
            .field("spec", &self.prepared.spec.to_string())
            .finish_non_exhaustive()
    }
}

/// Um canal que não vai para lugar nenhum (a busca tem o dela).
fn silent_sink() -> TestSink {
    TestSink {
        events: Arc::new(|_| {}),
        game_state: Arc::new(|_| {}),
    }
}

impl BisectGame {
    /// Escolhe o Java e instala o jogo do pack (com o jogo simulado do E2E, o programa
    /// simulado). `info` é o pack copiado para a base da busca; `dirs`, as pastas da instância
    /// da rodada.
    pub(crate) async fn prepare(
        state: &AppState,
        pack_id: PackId,
        info: PackInfo,
        dirs: InstanceDirs,
        handle: &OperationHandle,
    ) -> Result<Self, AppError> {
        let profile = crate::test_profiles::resolve(state, pack_id, None)?;
        let runner = Runner {
            state,
            pack_id,
            request: TestRequest::default(),
            profile: profile.clone(),
            sink: silent_sink(),
            handle,
        };
        let spec = game_spec(&info.requirement)?;
        let (java, java_id, lease) = runner.choose_java(&info.requirement, &spec).await?;
        let game = runner.install_game(&spec, &java, &info.root).await?;
        Ok(Self {
            prepared: Prepared {
                sessions_dir: dirs.state_dir.join("sessions"),
                pack_root: info.root,
                dirs,
                spec,
                pack_version: info.version,
                pack_tree: info.tree,
                mod_count: info.mod_count,
                game,
                java,
                java_id,
                quick_play_world: None,
                _lease: lease,
            },
            profile,
        })
    }

    /// O jogo e o loader instalados.
    pub(crate) fn spec(&self) -> &GameSpec {
        &self.prepared.spec
    }

    /// O Java escolhido (o servidor local da busca usa o mesmo; D-13).
    pub(crate) fn java(&self) -> &JavaRuntime {
        &self.prepared.java
    }

    /// A linha de comando de uma rodada: memória, Java e argumentos do perfil ativo, o mundo
    /// do Quick Play e o que a busca acrescenta.
    pub(crate) fn command(
        &mut self,
        state: &AppState,
        pack_id: PackId,
        handle: &OperationHandle,
        quick_play_world: Option<String>,
        extra: &LaunchExtra,
    ) -> Result<warden_launcher::LaunchCommand, AppError> {
        self.prepared.quick_play_world = quick_play_world;
        let runner = Runner {
            state,
            pack_id,
            request: TestRequest::default(),
            profile: self.profile.clone(),
            sink: silent_sink(),
            handle,
        };
        Ok(runner.plan_launch_with(&self.prepared, extra)?.command)
    }
}

/// A pasta da sessão, criada logo antes de abrir o jogo (ou o servidor local).
struct OpenedSession {
    sessions_dir: PathBuf,
    /// Primeira abertura desta instância (nenhuma sessão gravada desde que ela foi criada ou
    /// recriada).
    first_launch: bool,
    session: SessionDir,
    session_id: String,
}

impl OpenedSession {
    /// Cria a sessão em `sessions_dir` (o da instância de teste do pack).
    fn create(sessions_dir: PathBuf) -> Result<Self, AppError> {
        let first_launch = list_sessions(&sessions_dir).map_or(true, |sessions| {
            let recreated_at_ms = sessions_dir.parent().map_or(0, records::recreated_at_ms);
            sessions.iter().all(|session| {
                session.record.as_ref().is_none_or(|record| {
                    TestSessionSummary::from_record("", record).started_at_ms < recreated_at_ms
                })
            })
        });
        let session = SessionDir::create(&sessions_dir, SystemTime::now())
            .map_err(|error| AppError::from_domain(&error))?;
        let session_id = session_name(&session);
        Ok(Self {
            sessions_dir,
            first_launch,
            session,
            session_id,
        })
    }
}

/// A abertura planejada.
struct Launch {
    command: warden_launcher::LaunchCommand,
    memory: launch_plan::MemoryChoice,
    signature: ProfileSignature,
    machine: MachineFingerprint,
    /// Os argumentos da JVM do teste (para os ganchos: a L-11 confere os que desligam a
    /// leitura da memória).
    jvm_args: Vec<String>,
    /// Mods do pack (para a sugestão de memória da L-11).
    mod_count: usize,
}

impl Launch {
    /// A memória automática do Warden para o tamanho do pack, neste computador.
    fn pack_suggestion_mb(&self) -> u32 {
        choose_memory(
            crate::settings::TestMemory::Auto,
            crate::settings::TestMemory::Auto,
            self.mod_count,
            self.machine.memory_mb,
        )
        .mb
    }
}

/// Momento dos ganchos antes do jogo.
#[derive(Debug, Clone, Copy)]
enum Moment {
    BeforePrepare,
    BeforeLaunch,
}

/// A linha do Warden com o fim do jogo.
fn exit_line(exit: &GameExit, at_ms: u64) -> ConsoleLine {
    let duration = ("duracaoMs", exit.duration_ms.to_string());
    match exit.outcome {
        Outcome::StoppedByUser => {
            ConsoleLine::warden("console.encerrado", ConsoleLevel::Info, at_ms, [duration])
        }
        Outcome::ClosedNormally => {
            ConsoleLine::warden("console.fechou", ConsoleLevel::Info, at_ms, [duration])
        }
        Outcome::Crashed => ConsoleLine::warden(
            "console.travou",
            ConsoleLevel::Error,
            at_ms,
            [
                duration,
                (
                    "codigo",
                    exit.exit_code
                        .map_or_else(|| "?".to_owned(), |code| code.to_string()),
                ),
            ],
        ),
    }
}

/// Nome da pasta da sessão.
fn session_name(session: &SessionDir) -> String {
    session
        .path()
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// O que o teste lê do pack, de uma vez.
pub(crate) struct PackInfo {
    pub(crate) root: PathBuf,
    pub(crate) requirement: GameRequirement,
    version: Option<String>,
    tree: Option<PackTree>,
    mod_count: usize,
}

/// Só disco. O que vai para a sessão é lido com a trava do pack na mão.
pub(crate) fn read_pack_info(root: &Path) -> Result<PackInfo, AppError> {
    let read = warden_packwiz::read_pack(root).map_err(|error| AppError::from_domain(&error))?;
    let manifest = &read.pack.value;
    let requirement = warden_instance::game_requirement(manifest)
        .map_err(|error| AppError::from_domain(&error))?;
    let mod_count = read.index.as_ref().map_or(0, |index| {
        index
            .value
            .files
            .iter()
            .filter(|entry| entry.file.starts_with("mods/"))
            .count()
    });
    let hash = pack_tree_hash(root, &manifest.index.file)
        .inspect_err(|error| tracing::warn!(%error, "hash da árvore do pack não calculado"))
        .ok();
    let tree = hash.map(|hash| {
        let repo = warden_versioning::PackRepo::open(root).ok();
        PackTree {
            hash,
            head: repo.as_ref().and_then(|repo| repo.head_id().ok().flatten()),
            unsaved_files: repo
                .as_ref()
                .and_then(|repo| repo.unsaved_changes().ok())
                .map_or(0, |changes| {
                    u32::try_from(changes.len()).unwrap_or(u32::MAX)
                }),
        }
    });
    let version = Some(manifest.version.trim().to_owned()).filter(|version| !version.is_empty());
    Ok(PackInfo {
        root: root.to_path_buf(),
        requirement,
        version,
        tree,
        mod_count,
    })
}

/// O jogo do `pack.toml`. Erros: `app.TEST_LOADER_UNSUPPORTED` (`LiteLoader`) e os de versão.
pub(crate) fn game_spec(requirement: &GameRequirement) -> Result<GameSpec, AppError> {
    let loader = match &requirement.loader {
        None => LoaderSpec::Vanilla,
        Some(loader) => {
            let version = loader.version.clone();
            match loader.loader.as_str() {
                "fabric" => LoaderSpec::Fabric { version },
                "forge" => LoaderSpec::Forge { version },
                "neoforge" => LoaderSpec::NeoForge { version },
                "quilt" => LoaderSpec::Quilt { version },
                other => {
                    return Err(AppError::new(AppErrorCode::TestLoaderUnsupported)
                        .with_param("loader", other));
                }
            }
        }
    };
    GameSpec::new(&requirement.minecraft, loader).map_err(|error| AppError::from_domain(&error))
}

/// O erro da instalação do jogo. Quando faltam arquivos que não puderam ser baixados (sem
/// internet), a mensagem diz quais são (SPEC T13); o resto segue o erro do motor.
fn install_error(error: &warden_launcher::Error) -> AppError {
    let mut app = AppError::from_domain(error);
    if !error.missing_files().is_empty() {
        app.code = AppErrorCode::TestGameFilesMissing.into();
    }
    app
}

/// O loader para a política de Java.
pub(crate) fn loader_kind(loader: &LoaderSpec) -> LoaderKind {
    match loader {
        LoaderSpec::Vanilla => LoaderKind::Vanilla,
        LoaderSpec::Fabric { .. } => LoaderKind::Fabric,
        LoaderSpec::Quilt { .. } => LoaderKind::Quilt,
        LoaderSpec::Forge { .. } => LoaderKind::Forge,
        LoaderSpec::NeoForge { .. } => LoaderKind::NeoForge,
    }
}

/// Rede, CurseForge (com a chave, quando houver) e o cache de downloads.
pub(crate) fn materialize_sources(state: &AppState) -> Result<Sources, AppError> {
    let http = warden_http::HttpClient::new(warden_http::HttpConfig::for_version(env!(
        "CARGO_PKG_VERSION"
    )))
    .map_err(|error| AppError::from_domain(&error))?;
    let key = state.secrets.get(warden_secrets::SecretKind::Curseforge)?;
    let curseforge = match key {
        #[cfg(test)]
        Some(key) if state.tests.curseforge_base.is_some() => Some(
            warden_curseforge::CurseforgeClient::with_base_url(
                http.clone(),
                state.tests.curseforge_base.as_deref().unwrap_or_default(),
                Some(key),
            )
            .map_err(|error| AppError::from_domain(&error))?,
        ),
        Some(key) => Some(
            warden_curseforge::CurseforgeClient::new(http.clone(), Some(key))
                .map_err(|error| AppError::from_domain(&error))?,
        ),
        None => None,
    };
    let cache = DownloadCache::open(&state.paths.downloads_cache_dir())
        .map_err(|error| AppError::from_domain(&error))?;
    Ok(Sources {
        http,
        curseforge,
        cache: Arc::new(cache),
    })
}

/// Roda trabalho de disco fora da thread do IPC.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| AppError::internal(format!("tarefa do teste interrompida: {error}")))?
}

/// As sessões gravadas do pack, da mais nova para a mais antiga (as que não terminaram de ser
/// gravadas ficam de fora).
pub(crate) fn sessions_of(
    paths: &AppPaths,
    pack_id: PackId,
) -> Result<Vec<TestSessionSummary>, AppError> {
    let dirs = InstanceDirs::for_pack(paths, pack_id);
    let sessions = list_sessions(&dirs.state_dir.join("sessions"))
        .map_err(|error| AppError::from_domain(&error))?;
    Ok(sessions
        .iter()
        .filter_map(|session| {
            let record = session.record.as_ref()?;
            let id = session_name(&session.dir);
            Some(TestSessionSummary::from_record(&id, record))
        })
        .collect())
}

/// A pasta de uma sessão gravada. Erros: `app.TEST_SESSION_NOT_FOUND` (nome estranho ou
/// pasta ausente).
pub(crate) fn session_dir(
    paths: &AppPaths,
    pack_id: PackId,
    session_id: &str,
) -> Result<SessionDir, AppError> {
    let valid = !session_id.is_empty()
        && session_id.len() <= 64
        && session_id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'_'));
    let not_found =
        || AppError::new(AppErrorCode::TestSessionNotFound).with_param("sessionId", session_id);
    if !valid {
        return Err(not_found());
    }
    let path = InstanceDirs::for_pack(paths, pack_id)
        .state_dir
        .join("sessions")
        .join(session_id);
    if !path.is_dir() {
        return Err(not_found());
    }
    Ok(SessionDir::open(path))
}

/// A pasta do jogo com os registros de uma sessão gravada (`logs/`, `crash-reports/` e
/// `hs_err_pid*.log`). "Como o jogador recebe" (L-07) roda numa instância à parte, apagada no
/// fim: os registros dela ficam copiados na sessão (a pasta falta se o jogo não deixou nenhum).
/// Nos outros modos, é a instância do pack.
pub(crate) fn session_game_dir(
    paths: &AppPaths,
    pack_id: PackId,
    session: &SessionDir,
    mode: TestMode,
) -> PathBuf {
    if mode == TestMode::AsPlayer {
        session.path().join(warden_instance::KEPT_DIR)
    } else {
        InstanceDirs::for_pack(paths, pack_id).game_dir
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod perf_profile_tests;
/// A validação do pacote para servidor no servidor local (E-03), com o jogo e o servidor
/// simulados destes testes.
#[cfg(test)]
mod server_pack_tests;
