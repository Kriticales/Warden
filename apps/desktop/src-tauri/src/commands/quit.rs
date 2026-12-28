//! Fechar o Warden (SPEC T13, "Regras"; CA-T13-07 e CA-T13-17).
//!
//! Com um jogo aberto, a interface pergunta antes (`game-quit-requested`). Com uma gravação em
//! curso num pack, a janela fica aberta até ela terminar e então fecha sozinha: encerrar no meio
//! deixaria o pack com parte dos arquivos na versão nova e parte na antiga. A decisão e a espera
//! ficam aqui, sem depender de resposta da interface, que só mostra a situação (`quit-waiting`).
//! A janela minimizada (fechada pela barra de tarefas) volta à tela antes do aviso ou da pergunta.
//!
//! - [`QuitHub::hold_writing`]: para quem grava sem operação nem trava (criar e importar um pack).
//! - `quit_force`: "Fechar mesmo assim", quando a espera passa de [`ASK_AFTER`].
//! - `quit_hold`: a interface ainda tem uma pergunta antes desta (configs não salvas), que o Rust
//!   não enxerga; a espera acaba e o pedido de fechar é repetido depois da resposta.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Manager as _, State};
use tauri_specta::Event as _;
use tokio::time::Instant;
use warden_core::CancellationToken;

use crate::FrontWindow;
use crate::events::{GameQuitRequested, GameState, QuitPhase, QuitWaiting};
use crate::operations::{OperationSnapshot, OperationState};
use crate::state::AppState;

/// Intervalo entre duas conferências do que falta terminar. As travas não avisam quando são
/// soltas, e a espera não pode entrar na fila delas.
const POLL: Duration = Duration::from_millis(100);

/// Quanto o fechamento espera as tarefas canceladas pararem e apagarem as sobras.
const STOP_LIMIT: Duration = Duration::from_secs(5);

/// De quanto em quanto tempo a espera por uma gravação pergunta se é para fechar mesmo assim.
const ASK_AFTER: Duration = Duration::from_secs(30);

/// O que ainda está em andamento quando pedem para fechar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Work {
    /// Nada: pode fechar.
    None,
    /// Só tarefas que param quando canceladas.
    Stoppable,
    /// Uma gravação que não pode ser cortada.
    Writing,
}

impl Work {
    fn phase(self) -> QuitPhase {
        match self {
            Self::None => QuitPhase::Done,
            Self::Stoppable => QuitPhase::Stopping,
            Self::Writing => QuitPhase::Writing,
        }
    }
}

/// Junta os sinais de trabalho em andamento. `writing` (alguém grava ou publica com a trava ou o
/// guarda do fechamento na mão) cobre os comandos que não aparecem em Tarefas.
fn work_of(operations: &[OperationSnapshot], writing: bool) -> Work {
    // A conferência do pack não tem "Cancelar", mas só lê: cortá-la não estraga nada.
    let mut running = operations
        .iter()
        .filter(|operation| !operation.state.is_finished())
        .filter(|operation| operation.kind != crate::commands::diagnostics::CHECK)
        .peekable();
    if writing {
        Work::Writing
    } else if running.peek().is_none() {
        Work::None
    } else if running.all(|operation| operation.cancellable) {
        Work::Stoppable
    } else {
        Work::Writing
    }
}

fn unfinished_work(state: &AppState) -> Work {
    let writing = state.locks.writing() || state.quit.writing();
    work_of(&state.operations.list(), writing)
}

/// Cancela as tarefas que aceitam cancelamento.
fn cancel_stoppable(state: &AppState) {
    for operation in state.operations.list() {
        let stoppable = operation.cancellable
            && !operation.state.is_finished()
            && operation.state != OperationState::Cancelling;
        if stoppable && let Err(error) = state.operations.cancel(operation.id) {
            // Entrou no trecho que não pode ser interrompido: a espera a trata como gravação.
            tracing::debug!(%error, operation_id = %operation.id, "tarefa não cancelada ao fechar");
        }
    }
}

/// A espera em curso.
#[derive(Debug)]
struct Waiting {
    /// Acionado por `quit_hold`.
    stop: CancellationToken,
    phase: QuitPhase,
}

#[derive(Debug, Default)]
struct Inner {
    waiting: Option<Waiting>,
    /// A espera acabou e o próximo pedido de fechar é o dela.
    leaving: bool,
}

/// O fechamento em curso: no máximo uma espera por vez.
#[derive(Debug, Default)]
pub(crate) struct QuitHub {
    inner: Mutex<Inner>,
    /// Quantos [`WritingGuard`] estão na mão.
    writes: AtomicUsize,
}

impl QuitHub {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Começa a espera. `None`: já há uma.
    fn begin(&self, phase: QuitPhase) -> Option<CancellationToken> {
        let mut inner = self.lock();
        if inner.waiting.is_some() {
            return None;
        }
        let stop = CancellationToken::new();
        inner.waiting = Some(Waiting {
            stop: stop.clone(),
            phase,
        });
        Some(stop)
    }

    /// A situação da espera em curso.
    fn phase(&self) -> Option<QuitPhase> {
        self.lock().waiting.as_ref().map(|waiting| waiting.phase)
    }

    /// Troca a situação da espera `stop`. Devolve `false` se ela já foi encerrada.
    fn set_phase(&self, stop: &CancellationToken, phase: QuitPhase) -> bool {
        let mut inner = self.lock();
        match inner.waiting.as_mut() {
            Some(waiting) if !stop.is_cancelled() => {
                waiting.phase = phase;
                true
            }
            _ => false,
        }
    }

    /// Encerra a espera `stop` para fechar. Devolve `false` se ela já foi encerrada.
    fn leave(&self, stop: &CancellationToken) -> bool {
        let mut inner = self.lock();
        if stop.is_cancelled() {
            return false;
        }
        inner.waiting = None;
        inner.leaving = true;
        true
    }

    /// Segura o fechamento enquanto o guarda existir. Não é uma trava: só para o que grava sem
    /// operação em Tarefas nem trava de pack, e só em volta da gravação, nunca de uma consulta à
    /// internet.
    pub(crate) fn hold_writing(&self) -> WritingGuard<'_> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        WritingGuard(&self.writes)
    }

    fn writing(&self) -> bool {
        self.writes.load(Ordering::SeqCst) > 0
    }

    fn take_leaving(&self) -> bool {
        std::mem::take(&mut self.lock().leaving)
    }

    /// Encerra a espera sem fechar.
    fn hold(&self) {
        if let Some(waiting) = self.lock().waiting.take() {
            waiting.stop.cancel();
        }
    }
}

/// Uma gravação que o fechamento espera ([`QuitHub::hold_writing`]); acaba quando ele é solto,
/// inclusive num erro.
#[derive(Debug)]
#[must_use = "o fechamento só espera enquanto o guarda existir"]
pub(crate) struct WritingGuard<'a>(&'a AtomicUsize);

impl Drop for WritingGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Se há uma gravação que o fechamento espera (testes).
#[cfg(test)]
pub(crate) fn is_writing(state: &AppState) -> bool {
    unfinished_work(state) == Work::Writing
}

/// Quem fecha pela barra de tarefas com a janela minimizada tem de ver o aviso ou a pergunta: sem
/// isso, o Warden parece não fechar.
fn show_if_minimized(window: &impl FrontWindow, answer: &CloseAnswer) {
    if !matches!(answer, CloseAnswer::Close) && window.is_minimized() {
        window.bring_to_front();
    }
}

/// O que fazer com um pedido de fechar.
#[derive(Debug)]
enum CloseAnswer {
    /// Fecha agora.
    Close,
    /// Segura a janela e pergunta do jogo.
    AskGame(GameState),
    /// Segura a janela e mostra a situação. Com `start`, começa a espera; sem ele, já há uma.
    Wait {
        phase: QuitPhase,
        start: Option<CancellationToken>,
    },
}

fn answer_close(state: &AppState) -> CloseAnswer {
    let leaving = state.quit.take_leaving();
    if let Some(game) = state.tests.current() {
        return CloseAnswer::AskGame(game);
    }
    if let Some(phase) = state.quit.phase() {
        return CloseAnswer::Wait { phase, start: None };
    }
    let work = unfinished_work(state);
    // Quem não parou no prazo da espera não segura a janela outra vez.
    if work == Work::None || (leaving && work == Work::Stoppable) {
        return CloseAnswer::Close;
    }
    CloseAnswer::Wait {
        phase: work.phase(),
        start: state.quit.begin(work.phase()),
    }
}

/// Espera o que falta terminar, sem segurar trava nenhuma, e avisa cada mudança de situação.
/// Devolve `false` se a espera foi encerrada por `quit_hold`.
async fn wait_for_work(
    state: &AppState,
    stop: &CancellationToken,
    notify: impl Fn(QuitPhase),
) -> bool {
    let started = Instant::now();
    let mut ask_at = started + ASK_AFTER;
    // O primeiro aviso é de quem começou a espera.
    let mut shown = state.quit.phase();
    loop {
        // Antes de cancelar qualquer coisa: `quit_hold` responde ao primeiro aviso.
        tokio::select! {
            biased;
            () = stop.cancelled() => return false,
            () = tokio::time::sleep(POLL) => {}
        }
        cancel_stoppable(state);
        let work = unfinished_work(state);
        let done = match work {
            Work::None => true,
            Work::Stoppable => started.elapsed() >= STOP_LIMIT,
            Work::Writing => false,
        };
        if done {
            let leaving = state.quit.leave(stop);
            if leaving {
                notify(QuitPhase::Done);
            }
            return leaving;
        }
        let now = Instant::now();
        let ask = work == Work::Writing && now >= ask_at;
        let phase = if ask {
            ask_at = now + ASK_AFTER;
            QuitPhase::Overdue
        } else if work == Work::Writing && shown == Some(QuitPhase::Overdue) {
            continue;
        } else {
            work.phase()
        };
        if ask || shown != Some(phase) {
            shown = Some(phase);
            if !state.quit.set_phase(stop, phase) {
                return false;
            }
            notify(phase);
        }
    }
}

fn emit(app: &AppHandle, phase: QuitPhase) {
    if let Err(error) = (QuitWaiting { phase }).emit(app) {
        tracing::warn!(%error, "evento quit-waiting não enviado");
    }
}

/// O pedido de fechar a janela.
pub(crate) fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    let tauri::WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let Some(state) = window.try_state::<AppState>() else {
        return;
    };
    let answer = answer_close(&state);
    show_if_minimized(window, &answer);
    match answer {
        CloseAnswer::Close => {}
        CloseAnswer::AskGame(game) => {
            api.prevent_close();
            if let Err(error) = (GameQuitRequested { game }).emit(window.app_handle()) {
                tracing::warn!(%error, "evento game-quit-requested não enviado");
            }
        }
        CloseAnswer::Wait { phase, start } => {
            api.prevent_close();
            emit(window.app_handle(), phase);
            if let Some(stop) = start {
                tracing::info!(?phase, "fechamento espera o que está em andamento");
                tauri::async_runtime::spawn(close_when_done(window.clone(), stop));
            }
        }
    }
}

/// Espera e repete o pedido de fechar. É um `close`, e não a saída direta, para passar de novo
/// pelas perguntas: configs que ficaram sem salvar seguram a janela na interface.
async fn close_when_done(window: tauri::Window, stop: CancellationToken) {
    let app = window.app_handle();
    let state = app.state::<AppState>();
    if !wait_for_work(&state, &stop, |phase| emit(app, phase)).await {
        return;
    }
    tracing::info!("fechando o Warden depois da espera");
    if let Err(error) = window.close() {
        tracing::warn!(%error, "a janela não fechou pelo pedido; saindo direto");
        app.exit(0);
    }
}

/// Sai do Warden depois que o jogo foi parado (`test_quit_app`), com a mesma espera do X. Se já
/// há uma espera, quem fecha é ela.
pub(crate) async fn exit_when_done(app: &AppHandle, state: &AppState) {
    let work = unfinished_work(state);
    if work != Work::None {
        let Some(stop) = state.quit.begin(work.phase()) else {
            return;
        };
        emit(app, work.phase());
        if !wait_for_work(state, &stop, |phase| emit(app, phase)).await {
            return;
        }
    }
    app.exit(0);
}

/// "Fechar mesmo assim": sai com a gravação em curso.
#[tauri::command]
#[specta::specta]
pub(crate) fn quit_force(app: AppHandle) {
    tracing::warn!("fechando o Warden no meio de uma gravação, a pedido");
    app.exit(0);
}

/// A interface ainda tem outra pergunta antes de fechar: a espera acaba sem fechar.
#[tauri::command]
#[specta::specta]
pub(crate) fn quit_hold(state: State<'_, AppState>) {
    state.quit.hold();
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::commands::diagnostics;
    use crate::events::GamePhase;
    use crate::operations::OperationKind;
    use crate::state::tests::test_state;
    use warden_core::PackId;

    const WRITE: OperationKind = OperationKind::new("teste.gravacao");
    const EXPORT: OperationKind = OperationKind::new("teste.exportacao");

    fn game() -> GameState {
        GameState {
            pack_id: PackId::new(),
            pack_name: "Vale".into(),
            state: GamePhase::Running,
            session_id: None,
            operation_id: None,
            profile: None,
            started_at_ms: 0,
        }
    }

    /// O pedido começou uma espera nova.
    fn started(answer: CloseAnswer) -> (QuitPhase, CancellationToken) {
        match answer {
            CloseAnswer::Wait {
                phase,
                start: Some(stop),
            } => (phase, stop),
            other => panic!("devia começar uma espera: {other:?}"),
        }
    }

    /// Roda a espera até o fim enquanto `script` mexe no estado; devolve se é para fechar, os
    /// avisos com o segundo de cada um e quanto durou.
    async fn run_wait(
        state: &AppState,
        stop: &CancellationToken,
        script: impl Future<Output = ()>,
    ) -> (bool, Vec<(QuitPhase, u64)>, Duration) {
        let begin = Instant::now();
        let notices = Mutex::new(Vec::new());
        let wait = wait_for_work(state, stop, |phase| {
            let at = begin.elapsed().as_secs();
            notices.lock().unwrap().push((phase, at));
        });
        let (closes, ()) = tokio::join!(wait, script);
        (closes, notices.into_inner().unwrap(), begin.elapsed())
    }

    #[test]
    fn sem_nada_em_andamento_fecha_na_hora() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let done = state.operations.start(WRITE, None, false);
        done.finish(Ok(())).unwrap();
        assert!(matches!(answer_close(&state), CloseAnswer::Close));
    }

    /// app-nucleo-2: uma gravação sem "Cancelar" segura a janela, rodando ou na fila da trava.
    #[test]
    fn gravacao_em_curso_segura_a_janela() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let writing = state.operations.start(WRITE, Some(PackId::new()), false);
        writing.set_waiting_for_lock(true);
        let (phase, _stop) = started(answer_close(&state));
        assert_eq!(phase, QuitPhase::Writing);
    }

    /// app-nucleo-2: os comandos curtos que gravam sem aparecer em Tarefas (editar informações,
    /// Lixeira…) e a publicação, que só têm a trava.
    #[tokio::test]
    async fn gravacao_sem_operacao_tambem_segura_a_janela() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let pack = PackId::new();
        let reading = state.locks.read(pack).await;
        assert!(matches!(answer_close(&state), CloseAnswer::Close));
        drop(reading);

        let writing = state.locks.write(pack).await;
        assert_eq!(unfinished_work(&state), Work::Writing);
        drop(writing);
        assert_eq!(unfinished_work(&state), Work::None);

        let publishing = state.locks.publishing(pack).await;
        assert_eq!(unfinished_work(&state), Work::Writing);
        drop(publishing);
        assert_eq!(unfinished_work(&state), Work::None);
    }

    /// pa-32: a criação e a importação de um pack gravam sem operação nem trava.
    #[test]
    fn guarda_de_gravacao_segura_a_janela_ate_ser_solto() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let first = state.quit.hold_writing();
        let second = state.quit.hold_writing();
        let (phase, stop) = started(answer_close(&state));
        assert_eq!(phase, QuitPhase::Writing);
        drop(first);
        assert!(is_writing(&state), "o outro guarda continua na mão");
        drop(second);
        assert!(!is_writing(&state));
        stop.cancel();
        state.quit.hold();
        assert!(matches!(answer_close(&state), CloseAnswer::Close));
    }

    /// Uma janela de mentira que anota se foi trazida de volta.
    struct FakeWindow {
        minimized: bool,
        restored: std::cell::Cell<bool>,
    }

    impl FrontWindow for FakeWindow {
        fn is_minimized(&self) -> bool {
            self.minimized
        }

        fn bring_to_front(&self) {
            self.restored.set(true);
        }
    }

    /// pa-33: pela barra de tarefas, com a janela minimizada, o aviso e a pergunta aparecem.
    #[test]
    fn janela_minimizada_volta_para_o_aviso_e_para_a_pergunta() {
        let wait = CloseAnswer::Wait {
            phase: QuitPhase::Writing,
            start: None,
        };
        let cases = [
            (CloseAnswer::AskGame(game()), true, true),
            (wait, true, true),
            (CloseAnswer::Close, true, false),
            (CloseAnswer::AskGame(game()), false, false),
        ];
        for (answer, minimized, expected) in cases {
            let window = FakeWindow {
                minimized,
                restored: std::cell::Cell::new(false),
            };
            show_if_minimized(&window, &answer);
            assert_eq!(window.restored.get(), expected, "{answer:?} {minimized}");
        }
    }

    #[test]
    fn a_conferencia_do_pack_so_le_e_nao_segura() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let _check = state.operations.start(diagnostics::CHECK, None, false);
        assert!(matches!(answer_close(&state), CloseAnswer::Close));
        let _export = state.operations.start(EXPORT, None, true);
        assert_eq!(unfinished_work(&state), Work::Stoppable);
    }

    #[test]
    fn com_jogo_aberto_a_pergunta_do_jogo_vem_primeiro() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let _writing = state.operations.start(WRITE, None, false);
        let playing = state.tests.begin(game(), Arc::new(|_| {})).unwrap();
        assert!(matches!(answer_close(&state), CloseAnswer::AskGame(_)));
        assert_eq!(state.quit.phase(), None);
        drop(playing);
        started(answer_close(&state));
    }

    /// app-nucleo-2: a espera acaba com a gravação, e o segundo clique no X não cria outra.
    #[tokio::test]
    async fn fecha_quando_a_gravacao_termina() {
        tokio::time::pause();
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let pack = PackId::new();
        let writing = state.operations.start(WRITE, Some(pack), false);
        let lock = state.locks.write(pack).await;
        let (_, stop) = started(answer_close(&state));
        let (closes, notices, took) = run_wait(&state, &stop, async {
            tokio::time::sleep(Duration::from_secs(3)).await;
            let again = answer_close(&state);
            assert!(
                matches!(
                    again,
                    CloseAnswer::Wait {
                        phase: QuitPhase::Writing,
                        start: None
                    }
                ),
                "{again:?}"
            );
            writing.finish(Ok(())).unwrap();
            // A operação terminou, mas a trava ainda está na mão de alguém.
            tokio::time::sleep(Duration::from_secs(2)).await;
            drop(lock);
        })
        .await;
        assert!(closes);
        assert_eq!(notices, [(QuitPhase::Done, 5)]);
        assert!(took < Duration::from_secs(6), "{took:?}");
        // O pedido repetido pela espera fecha a janela.
        assert!(matches!(answer_close(&state), CloseAnswer::Close));
    }

    /// Uma gravação que não termina: pergunta aos 30 s e de novo a cada 30 s, sem sair sozinha.
    #[tokio::test]
    async fn gravacao_demorada_pergunta_e_continua_esperando() {
        tokio::time::pause();
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let writing = state.operations.start(WRITE, None, false);
        let (_, stop) = started(answer_close(&state));
        let (closes, notices, _) = run_wait(&state, &stop, async {
            tokio::time::sleep(Duration::from_secs(70)).await;
            assert_eq!(state.quit.phase(), Some(QuitPhase::Overdue));
            writing.finish(Ok(())).unwrap();
        })
        .await;
        assert!(closes);
        let phases: Vec<_> = notices.iter().map(|(phase, _)| *phase).collect();
        assert_eq!(
            phases,
            [QuitPhase::Overdue, QuitPhase::Overdue, QuitPhase::Done]
        );
        assert_eq!(notices[0].1, 30, "{notices:?}");
        assert!((60..=61).contains(&notices[1].1), "{notices:?}");
    }

    /// As canceláveis são canceladas e têm poucos segundos para parar.
    #[tokio::test]
    async fn tarefas_cancelaveis_sao_canceladas_e_a_espera_tem_limite() {
        tokio::time::pause();
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let export = state.operations.start(EXPORT, None, true);
        let stubborn = state.operations.start(EXPORT, None, true);
        let (phase, stop) = started(answer_close(&state));
        assert_eq!(phase, QuitPhase::Stopping);
        let (closes, notices, took) = run_wait(&state, &stop, async {
            export.token().cancelled().await;
            let cancelled = export.ensure_not_cancelled();
            assert!(export.finish(cancelled).is_err());
        })
        .await;
        assert!(closes);
        assert!(stubborn.is_cancelled());
        assert_eq!(notices, [(QuitPhase::Done, 5)]);
        assert!(took < STOP_LIMIT + Duration::from_secs(1), "{took:?}");
        // A teimosa não prende a janela outra vez no pedido da espera, só num novo.
        assert!(matches!(answer_close(&state), CloseAnswer::Close));
        started(answer_close(&state));
    }

    /// Com configs não salvas a pergunta delas vem antes: nada é cancelado, a janela não fecha
    /// e o próximo pedido começa outra espera.
    #[tokio::test]
    async fn quit_hold_encerra_a_espera_sem_cancelar_nem_fechar() {
        tokio::time::pause();
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let export = state.operations.start(EXPORT, None, true);
        let (_, stop) = started(answer_close(&state));
        let (closes, notices, _) = run_wait(&state, &stop, async { state.quit.hold() }).await;
        assert!(!closes);
        assert!(notices.is_empty(), "{notices:?}");
        assert!(!export.is_cancelled());
        let (_, next) = started(answer_close(&state));
        assert!(!state.quit.leave(&stop), "a espera encerrada não fecha");
        assert!(!next.is_cancelled());
        assert_eq!(state.quit.phase(), Some(QuitPhase::Stopping));
    }
}
