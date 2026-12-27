//! Desempenho em todo teste (ROADMAP L-10; ARCHITECTURE §7.7; ADR-0038).
//!
//! Com o jogo aberto, uma tarefa própria mede a RAM do processo do jogo e dos filhos
//! ([`warden_perf::ProcessTree`]) a cada [`SAMPLE_INTERVAL`], fora da thread da interface (a
//! leitura do sistema roda em `spawn_blocking`), e manda `OperationEvent::PerfSample` pelo canal
//! do teste. Cada linha do jogo passa pelo [`LoadTracker`]: quando "carregou" ou "entrou no
//! mundo" acontece, uma amostra sai na hora, sem esperar o próximo segundo.
//!
//! A medição para sozinha quando o processo principal sai (o "Parar jogo" e o cancelamento
//! encerram o jogo) e, de todo jeito, no `after_exit` (ou se o teste terminar sem ele).
//!
//! **Memória do jogo** (L-11; S-R5-2): na mesma amostra, [`JvmHeap`] lê o `hsperfdata` da JVM
//! do jogo (sem JDK e sem mexer no jogo) e o [`HeapTracker`] acumula a memória, as coletas, o
//! gráfico e os achados de memória. Com `-XX:+PerfDisableSharedMem` ou `-XX:-UsePerfData` nos
//! argumentos, a amostra já sai com o motivo; sem essas flags e sem leitura em
//! [`NOT_PUBLISHED_AFTER`], "o Java deste teste não publica a memória do jogo". O `hsperfdata`
//! é solto na amostra em que o processo sai. Do `hsperfdata` só saem números: nada dele vai para
//! o log nem para a sessão.
//!
//! No fim, a sessão grava o campo `perf` ([`SessionPerf`]: pico de RAM, pico do Job Object no
//! Windows, tempos, a última sessão de outra versão do pack no mesmo modo, a memória do jogo e
//! os achados de memória) e acrescenta uma linha em `perf/<pack-id>.jsonl` nos dados locais
//! (gancho 1.2, ARCHITECTURE §21.6; ADR-0039 e ADR-0047), que a poda das sessões não apaga.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use serde::Serialize;
use serde_json::{Map, Value};
use tokio::task::JoinHandle;
use warden_launcher::LoaderSpec;
use warden_launcher::log::{LogLevel, LogLine};
use warden_launcher::outcome::Outcome;
use warden_launcher::process::GameHandle;
use warden_launcher::session::{SessionRecord, list_sessions};
use warden_perf::findings::FindingContext;
use warden_perf::hsperf::game_temp_dirs;
use warden_perf::hsperf::{HeapReading, JvmInfo};
use warden_perf::load_time::{PastSession, previous_of_other_version};
use warden_perf::process::{MemorySample, to_mb};
use warden_perf::{
    HeapTracker, HeapUnavailable, JvmHeap, LineSeverity, LoadTracker, Loader, MemoryStats,
    PreviousLoad, ProcessTree, SAMPLE_INTERVAL, SessionPerf, TrackerConfig,
};

use super::{ExitContext, GameContext, HookContext, TestHooks};
use crate::error::AppError;
use crate::events::OperationEvent;
use crate::test_session::TestMode;
use crate::test_session::records::machine_hash;

/// A gravidade da linha, para os sinais de falha: o mixin opcional que falha sai como aviso.
pub(crate) fn line_severity(line: &LogLine) -> LineSeverity {
    match line.level {
        Some(LogLevel::Warn) => LineSeverity::Warning,
        _ => LineSeverity::Other,
    }
}

/// Campo do `session.json` com o desempenho.
pub(crate) const PERF_FIELD: &str = "perf";

/// Sem as flags que desligam a leitura e sem `hsperfdata` até aqui, a JVM do teste não publica a
/// memória (`OpenJ9`, nome de usuário ou pasta temporária fora da code page do Windows). O buffer
/// fica legível ~50–70 ms depois de a JVM abrir (S-R5-2 §8); 10 s cobrem um disco lento ou o
/// antivírus olhando o Java.
pub(crate) const NOT_PUBLISHED_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

/// O gancho de desempenho de um teste.
#[derive(Default)]
pub(crate) struct PerfHook {
    running: Mutex<Option<Running>>,
}

/// A medição em andamento.
struct Running {
    started_at: SystemTime,
    live: Arc<Mutex<Live>>,
    sampler: JoinHandle<()>,
    game: GameHandle,
    events: Events,
}

/// O canal do teste.
type Events = Arc<dyn Fn(OperationEvent) + Send + Sync>;

/// O que as amostras e as linhas acumulam.
struct Live {
    stats: MemoryStats,
    tracker: LoadTracker,
    previous: Option<PreviousLoad>,
    /// A memória do jogo (L-11).
    heap: HeapTracker,
    /// Por que não há leitura da memória do jogo (decidido no começo, pelas flags, ou depois de
    /// [`NOT_PUBLISHED_AFTER`] sem leitura).
    heap_unavailable: Option<HeapUnavailable>,
}

impl Live {
    /// A amostra para o canal.
    fn event(&self) -> OperationEvent {
        let measured = self.stats.samples > 0;
        let times = self.tracker.times();
        let heap = self.heap.live();
        OperationEvent::PerfSample {
            rss_mb: measured.then(|| self.stats.rss_mb()),
            peak_rss_mb: measured.then(|| self.stats.peak_rss_mb()),
            loaded_ms: times.loaded_ms,
            world_ms: times.world_ms,
            previous: self.previous.clone(),
            heap_used_mb: heap.as_ref().map(|heap| heap.used_mb),
            heap_max_mb: heap.as_ref().map(|heap| heap.max_mb),
            gc_count: heap.as_ref().map(|heap| heap.gc_count),
            gc_ms: heap.as_ref().map(|heap| heap.gc_ms),
            heap: heap.map(|heap| heap.details),
            heap_unavailable: self.heap_unavailable.clone(),
        }
    }
}

/// O motivo já conhecido no começo: um argumento do teste que desliga a leitura.
fn blocking_argument(jvm_args: &[String]) -> Option<HeapUnavailable> {
    crate::test_profiles::perf_flags(jvm_args)
        .into_iter()
        .next()
        .map(|argument| HeapUnavailable::Argument { argument })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PerfHook {
    fn take(&self) -> Option<Running> {
        lock(&self.running).take()
    }
}

impl Drop for PerfHook {
    /// O teste terminou sem `after_exit` (erro no meio): a medição não fica rodando.
    fn drop(&mut self) {
        if let Some(running) = self.take() {
            running.sampler.abort();
        }
    }
}

#[async_trait::async_trait]
impl TestHooks for PerfHook {
    fn name(&self) -> &'static str {
        "perf"
    }

    async fn on_game_started(&self, context: &HookContext<'_>, game: &GameContext<'_>) {
        // A comparação sai das sessões gravadas (poucos arquivos pequenos), fora da thread do
        // async; as linhas do jogo esperam no canal enquanto isso.
        let sessions_dir = context.dirs.state_dir.join("sessions");
        let current_session = game.session_dir.to_path_buf();
        let mode = context.mode;
        let pack_version = game.pack_version.map(ToOwned::to_owned);
        let previous = tokio::task::spawn_blocking(move || {
            previous_load(
                &sessions_dir,
                &current_session,
                mode,
                pack_version.as_deref(),
            )
        })
        .await
        .ok()
        .flatten();
        let heap_unavailable = blocking_argument(game.jvm_args);
        let live = Arc::new(Mutex::new(Live {
            stats: MemoryStats::default(),
            tracker: LoadTracker::new(game.spec.minecraft.as_str(), loader(&game.spec.loader)),
            previous,
            heap: HeapTracker::new(TrackerConfig {
                xmx_mb: Some(game.memory_mb),
                pack_suggestion_mb: Some(game.pack_suggestion_mb),
            }),
            heap_unavailable: heap_unavailable.clone(),
        }));
        let sampler = tokio::spawn(sample_loop(SamplerInput {
            live: Arc::clone(&live),
            pid: game.pid,
            game: game.game.clone(),
            events: Arc::clone(game.events),
            // Com uma flag que desliga a leitura, nem procura (não há o que achar).
            heap: heap_unavailable
                .is_none()
                .then(|| JvmHeap::new(game.pid, game_temp_dirs(game.game_env))),
            started_at: game.started_at,
        }));
        let previous = lock(&self.running).replace(Running {
            started_at: game.started_at,
            live,
            sampler,
            game: game.game.clone(),
            events: Arc::clone(game.events),
        });
        if let Some(previous) = previous {
            previous.sampler.abort();
        }
    }

    fn on_game_line(&self, line: &LogLine) {
        let changed = {
            let guard = lock(&self.running);
            let Some(running) = guard.as_ref() else {
                return;
            };
            let mut measured = lock(&running.live);
            measured
                .tracker
                .observe(&line.text, line_severity(line), line.elapsed_ms)
                .then(|| (measured.event(), Arc::clone(&running.events)))
        };
        // Um tempo mudou: a faixa mostra na hora, sem esperar a próxima amostra.
        if let Some((event, events)) = changed {
            events(event);
        }
    }

    async fn after_exit(
        &self,
        context: &HookContext<'_>,
        exit: &ExitContext<'_>,
    ) -> Result<Map<String, Value>, AppError> {
        let Some(running) = self.take() else {
            return Ok(Map::new());
        };
        running.sampler.abort();
        let _ = running.sampler.await;
        let session_id = exit
            .record
            .extra
            .get("sessionId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let perf = {
            let live = lock(&running.live);
            let times = live.tracker.times();
            SessionPerf {
                peak_rss_mb: (live.stats.samples > 0).then(|| live.stats.peak_rss_mb()),
                peak_commit_mb: running.game.peak_memory_bytes().map(to_mb),
                times,
                samples: live.stats.samples,
                previous: live.previous.clone(),
                heap: live.heap.summary(),
                heap_unavailable: live.heap_unavailable.clone(),
                findings: live.heap.findings(FindingContext {
                    session_id: &session_id,
                    loaded: times.loaded_ms.is_some(),
                }),
            }
        };
        tracing::info!(
            peak_rss_mb = ?perf.peak_rss_mb,
            loaded_ms = ?perf.times.loaded_ms,
            world_ms = ?perf.times.world_ms,
            samples = perf.samples,
            heap_peak_mb = ?perf.heap.as_ref().map(|heap| heap.peak_used_mb),
            heap_peak_after_gc_mb = ?perf.heap.as_ref().and_then(|heap| heap.peak_after_gc_mb),
            heap_unavailable = ?perf.heap_unavailable,
            memory_findings = perf.findings.len(),
            "desempenho do teste"
        );
        let mut line = history_line(&perf, exit.record, context.mode);
        if !context.profile.is_default() {
            line.perfil.nome = Some(context.profile.name.clone());
        }
        let game_dir = context.dirs.game_dir.clone();
        let file = context.paths.perf_file(context.pack_id);
        let written = tokio::task::spawn_blocking(move || {
            if line.modo == TestMode::Normal
                && let Some(tick) = super::perf_profile::saved_ticks(&game_dir, running.started_at)
            {
                line.tick_medio_ms = Some(tick.mspt_median);
                line.tick_p95_ms = tick.mspt_p95;
            }
            append_line(&file, &line)
        })
        .await;
        match written {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                tracing::warn!(%error, "linha do histórico de desempenho não gravada");
            }
            Err(error) => tracing::warn!(%error, "histórico de desempenho interrompido"),
        }
        let mut fields = Map::new();
        fields.insert(
            PERF_FIELD.to_owned(),
            serde_json::to_value(&perf).map_err(|error| AppError::internal(error.to_string()))?,
        );
        Ok(fields)
    }
}

/// O que a tarefa de medição recebe.
struct SamplerInput {
    live: Arc<Mutex<Live>>,
    pid: u32,
    game: GameHandle,
    events: Events,
    /// A leitura da memória do jogo (`None`: um argumento do teste a desliga).
    heap: Option<JvmHeap>,
    /// Quando o processo abriu (o tempo das amostras de memória conta daqui).
    started_at: SystemTime,
}

/// Uma amostra: a RAM do processo e, quando há, a memória do jogo com o que se sabe da JVM.
type Measured = (MemorySample, Option<(HeapReading, Option<JvmInfo>)>);

/// O que cada amostra mede, fora da thread do async.
struct Meter {
    tree: ProcessTree,
    heap: Option<JvmHeap>,
}

impl Meter {
    /// A RAM do processo e, quando há, a memória do jogo. `None` quando o processo saiu: o
    /// `hsperfdata` é solto nessa mesma amostra.
    fn sample(&mut self) -> Option<Measured> {
        match self.heap.as_mut() {
            Some(heap) => {
                let (memory, reading) = heap.sample(&mut self.tree)?;
                Some((memory, reading.map(|reading| (reading, heap.info()))))
            }
            None => Some((self.tree.sample()?, None)),
        }
    }
}

/// Mede a cada [`SAMPLE_INTERVAL`] até o processo principal sair.
async fn sample_loop(input: SamplerInput) {
    let SamplerInput {
        live,
        pid,
        game,
        events,
        heap,
        started_at,
    } = input;
    let Ok(Some(tree)) = tokio::task::spawn_blocking(move || ProcessTree::open(pid)).await else {
        tracing::info!(
            pid,
            "processo do jogo não pôde ser aberto para medir a memória"
        );
        return;
    };
    let mut meter = Meter { tree, heap };
    let mut ticker = tokio::time::interval(SAMPLE_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        ticker.tick().await;
        if game.has_exited() {
            break;
        }
        let Ok((back, sample)) = tokio::task::spawn_blocking(move || {
            let sample = meter.sample();
            (meter, sample)
        })
        .await
        else {
            break;
        };
        meter = back;
        let Some((memory, heap)) = sample else {
            break;
        };
        let elapsed = started_at.elapsed().unwrap_or_default();
        let event = {
            let mut live = lock(&live);
            live.stats.push(memory);
            match heap {
                Some((reading, info)) => {
                    let elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
                    live.heap.push(elapsed_ms, reading, info);
                }
                None if live.heap_unavailable.is_none()
                    && !live.heap.has_readings()
                    && elapsed >= NOT_PUBLISHED_AFTER =>
                {
                    tracing::info!(pid, "a JVM do jogo não publica a memória (hsperfdata)");
                    live.heap_unavailable = Some(HeapUnavailable::NotPublished);
                }
                None => {}
            }
            live.event()
        };
        events(event);
    }
}

/// O loader do motor para os marcadores.
fn loader(spec: &LoaderSpec) -> Loader {
    match spec {
        LoaderSpec::Vanilla => Loader::Vanilla,
        LoaderSpec::Fabric { .. } => Loader::Fabric,
        LoaderSpec::Quilt { .. } => Loader::Quilt,
        LoaderSpec::Forge { .. } => Loader::Forge,
        LoaderSpec::NeoForge { .. } => Loader::NeoForge,
    }
}

/// A última sessão de outra versão do pack, no mesmo modo, que carregou.
fn previous_load(
    sessions_dir: &Path,
    current_session: &Path,
    mode: TestMode,
    pack_version: Option<&str>,
) -> Option<PreviousLoad> {
    let sessions = list_sessions(sessions_dir)
        .inspect_err(|error| tracing::warn!(%error, "sessões anteriores não lidas"))
        .ok()?;
    let past: Vec<(String, Option<String>, Option<u32>)> = sessions
        .iter()
        .filter(|session| session.dir.path() != current_session)
        .filter_map(|session| {
            let record = session.record.as_ref()?;
            if session_mode(record) != mode {
                return None;
            }
            let id = session
                .dir
                .path()
                .file_name()?
                .to_string_lossy()
                .into_owned();
            Some((
                id,
                record.pack_version.clone(),
                session_perf(record)?.times.loaded_ms,
            ))
        })
        .collect();
    previous_of_other_version(
        pack_version,
        past.iter().map(|(id, version, loaded_ms)| PastSession {
            session_id: id,
            pack_version: version.as_deref(),
            loaded_ms: *loaded_ms,
        }),
    )
}

/// O modo gravado na sessão (sessões antigas sem o campo eram testes normais).
fn session_mode(record: &SessionRecord) -> TestMode {
    record
        .extra
        .get("mode")
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default()
}

/// O campo `perf` de uma sessão gravada (`None` nas sessões de antes da L-10).
pub(crate) fn session_perf(record: &SessionRecord) -> Option<SessionPerf> {
    record
        .extra
        .get(PERF_FIELD)
        .and_then(|value| serde_json::from_value(value.clone()).ok())
}

/// Uma linha de `perf/<pack-id>.jsonl` (ARCHITECTURE §21.6). Os nomes são o contrato com o
/// histórico da 1.2 (W-10): não mude sem migrar.
#[derive(Debug, Serialize)]
struct HistoryLine {
    sessao: String,
    data: String,
    modo: TestMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    carregou_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mundo_ms: Option<u32>,
    ram_pico_mb: Option<u32>,
    /// Pico da memória do jogo (heap da JVM) **depois das coletas**, em MB (L-11; SPEC T33):
    /// [`warden_perf::HeapSummary::peak_after_gc_mb`]. Sem medida depois de uma coleta (sem
    /// leitura, teste curto, ZGC ou Shenandoah), `null`: nunca o uso bruto, que conta o que a
    /// próxima coleta ainda limpa e, gravado aqui, não teria conserto.
    heap_pico_mb: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tick_medio_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tick_p95_ms: Option<f64>,
    perfil: HistoryProfile,
    computador: Option<String>,
    arvore: Option<String>,
    primeira_abertura: bool,
    resultado: Outcome,
}

/// O perfil do teste na linha do histórico.
#[derive(Debug, Serialize)]
struct HistoryProfile {
    id: String,
    /// Nome do perfil (os perfis com nome são da L-08; o Padrão fica sem).
    #[serde(skip_serializing_if = "Option::is_none")]
    nome: Option<String>,
    assinatura: Option<String>,
}

/// Monta a linha a partir do desempenho e do registro da sessão (com os campos do Testar).
fn history_line(perf: &SessionPerf, record: &SessionRecord, mode: TestMode) -> HistoryLine {
    let extra = &record.extra;
    let text = |value: Option<&Value>| value.and_then(Value::as_str).map(ToOwned::to_owned);
    HistoryLine {
        sessao: text(extra.get("sessionId")).unwrap_or_default(),
        data: record.started_at.clone(),
        modo: mode,
        carregou_ms: perf.times.loaded_ms,
        mundo_ms: perf.times.world_ms,
        ram_pico_mb: perf.peak_rss_mb,
        heap_pico_mb: perf.heap.as_ref().and_then(|heap| heap.peak_after_gc_mb),
        tick_medio_ms: None,
        tick_p95_ms: None,
        perfil: HistoryProfile {
            id: text(extra.get("profile")).unwrap_or_else(|| "default".to_owned()),
            nome: None,
            assinatura: text(
                extra
                    .get("profileSignature")
                    .and_then(|sig| sig.get("hash")),
            ),
        },
        // A impressão do computador: SHA-256 dos campos gravados na sessão, calculado aqui e
        // nunca enviado.
        computador: extra.get("machine").map(machine_hash),
        arvore: text(extra.get("packTree").and_then(|tree| tree.get("hash"))),
        primeira_abertura: extra
            .get("firstLaunch")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        resultado: record.outcome,
    }
}

/// Acrescenta uma linha JSON ao arquivo (criando a pasta). Se uma gravação interrompida deixou
/// a última linha sem quebra, começa numa linha nova, para a seguinte não se perder junto.
fn append_line(file: &Path, line: &HistoryLine) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut text = serde_json::to_string(line).map_err(std::io::Error::other)?;
    text.push('\n');
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(file)?;
    if ends_mid_line(&mut out)? {
        text.insert(0, '\n');
    }
    out.write_all(text.as_bytes())
}

/// Se o arquivo tem conteúdo e não termina em quebra de linha.
fn ends_mid_line(file: &mut File) -> std::io::Result<bool> {
    if file.metadata()?.len() == 0 {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    Ok(last != *b"\n")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::time::UNIX_EPOCH;

    use warden_launcher::GameSpec;
    use warden_launcher::outcome::CrashArtifacts;
    use warden_launcher::process::GameExit;
    use warden_perf::HeapSummary;

    use super::*;

    fn record() -> SessionRecord {
        let exit = GameExit {
            outcome: Outcome::ClosedNormally,
            exit_code: Some(0),
            stop_requested: false,
            duration_ms: 1_000,
            artifacts: CrashArtifacts::default(),
        };
        let spec = GameSpec::new("1.20.1", LoaderSpec::Vanilla).unwrap();
        SessionRecord::from_exit(UNIX_EPOCH, &exit, &spec, 21, None, Path::new("jogo"))
    }

    fn line(heap: Option<HeapSummary>) -> Value {
        let perf = SessionPerf {
            heap,
            ..SessionPerf::default()
        };
        serde_json::to_value(history_line(&perf, &record(), TestMode::Normal)).unwrap()
    }

    /// Uma gravação interrompida deixa a última linha sem quebra: a seguinte começa numa linha
    /// nova, e não se perde junto.
    #[test]
    fn linha_cortada_nao_leva_a_seguinte() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pack.jsonl");
        std::fs::write(&file, r#"{"sessao":"cortada""#).unwrap();
        let mut record = record();
        record.extra =
            serde_json::from_value(serde_json::json!({ "sessionId": "2026-10-01_10-00-00" }))
                .unwrap();
        let line = history_line(&SessionPerf::default(), &record, TestMode::Normal);
        append_line(&file, &line).unwrap();
        append_line(&file, &line).unwrap();
        assert_eq!(warden_perf::history::read(&file).unwrap().len(), 2);
        // Só a quebra que faltava: nenhuma linha em branco.
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), 3, "{text}");
    }

    /// CA-T33-01: a poda real das sessões não encurta o histórico da T33.
    #[test]
    fn ca_t33_01_quarenta_testes_sobrevivem_a_poda() {
        use warden_launcher::session::{SessionDir, prune_closed};
        use warden_perf::history;

        let dir = tempfile::tempdir().unwrap();
        let sessions = dir.path().join("sessions");
        let file = dir.path().join("perf/pack.jsonl");
        let mut perf = SessionPerf::default();
        perf.times.loaded_ms = Some(42_000);
        perf.times.world_ms = Some(60_000);
        perf.peak_rss_mb = Some(4500);
        let mut record = record();
        let machine = serde_json::json!({"os":"linux","cpus":4});
        for i in 0..40 {
            let at = UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000 + i * 60);
            let session = SessionDir::create(&sessions, at).unwrap();
            record.extra = serde_json::from_value(serde_json::json!({
                "sessionId":session.path().file_name().unwrap().to_string_lossy(),
                "profile":"default", "profileSignature":{"hash":"assinatura"},
                "machine":machine, "packTree":{"hash":"árvore"}, "firstLaunch":i == 0,
            }))
            .unwrap();
            session.write_record(&record).unwrap();
            append_line(&file, &history_line(&perf, &record, TestMode::Normal)).unwrap();
        }
        assert_eq!(prune_closed(&sessions, 10).unwrap().len(), 30);
        let lines = history::read(&file).unwrap();
        assert_eq!(lines.len(), 40);
        let report = history::compare(
            &lines,
            &[],
            Some("árvore"),
            "default",
            &machine_hash(&machine),
            None,
        );
        assert_eq!(report.excluded.first_launch, 1);
        let now = report.now.unwrap();
        assert_eq!(now.load_time.tests, 39);
        assert_eq!(now.load_time.median, Some(42_000.0));
        assert_eq!(now.memory.median, Some(4500.0));
    }

    /// SPEC T33: o histórico grava o pico da memória do jogo depois das coletas, não o uso bruto;
    /// sem medida depois de uma coleta (ou sem leitura), `null`.
    #[test]
    fn historico_grava_o_pico_depois_das_coletas_e_null_sem_ele() {
        let measured = HeapSummary {
            peak_used_mb: 3950,
            peak_after_gc_mb: Some(1830),
            max_mb: 4096,
            ..HeapSummary::default()
        };
        assert_eq!(line(Some(measured.clone()))["heap_pico_mb"], 1830);
        let unmeasured = HeapSummary {
            peak_after_gc_mb: None,
            ..measured
        };
        let without = line(Some(unmeasured));
        assert_eq!(without.get("heap_pico_mb"), Some(&Value::Null));
        assert_eq!(line(None).get("heap_pico_mb"), Some(&Value::Null));
    }
}
