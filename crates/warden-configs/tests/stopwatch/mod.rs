//! Cronômetro dos critérios de tempo que dependem do disco (CA-T12-07: a edição por fora chega
//! à busca em até 2 s).
//!
//! O tempo de relógio soma o que é do app com o que é da máquina: a gravação, o aviso do
//! sistema de arquivos e a releitura. Numa máquina de CI com o disco travado por 10 s, o limite
//! estoura sem defeito nenhum no app. Por isso cada medida anda ao lado de um **controle**
//! ([`Control`]): uma thread que faz sem parar o mesmo trabalho de disco, noutra pasta e sem
//! passar pelo índice. A regra ([`measure`]):
//!
//! - só passa quem mudou dentro do limite, sempre;
//! - passou do limite com o controle em dia: reprova na hora, porque a demora é do app;
//! - passou do limite com o controle travado: a medida não diz nada sobre o app. É descartada,
//!   e a edição é refeita quando a máquina volta. Se ela não voltar em [`PATIENCE`], reprova
//!   como inconclusiva.
//!
//! O controle nunca aprova nada: um defeito que atrase o app reprova de um jeito ou de outro.

use std::fmt;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

/// Uma batida do controle a partir deste tempo quer dizer que a máquina travou. A batida leva
/// alguns milésimos numa máquina sã. O valor é um quarto do limite de 2 s: abaixo dele, sobra
/// ao índice tempo para a espera dos avisos (no máximo 0,6 s nos testes) e para o mesmo
/// trabalho de disco, com folga.
const STALL: Duration = Duration::from_millis(500);

/// Quanto tempo sem travar a máquina precisa ter para a medida ser refeita.
const CALM: Duration = Duration::from_millis(500);

/// Até quando uma medida é refeita. A trava vista na CI durou uns 10 s, e o nextest encerra o
/// teste aos 180 s.
const PATIENCE: Duration = Duration::from_secs(40);

/// Intervalo entre duas olhadas no resultado, e entre duas batidas do controle.
const TICK: Duration = Duration::from_millis(20);

/// O relógio e o controle de uma medida ([`Control`]; os testes da regra simulam os dois).
pub(crate) trait Machine {
    /// Tempo desde um começo fixo.
    fn now(&self) -> Duration;
    /// Espera um instante.
    fn pause(&self);
    /// A batida mais demorada do controle que terminou depois de `since`, contando a que ainda
    /// não terminou.
    fn slowest_beat(&self, since: Duration) -> Duration;
}

/// Por que uma medida reprovou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    /// Passou do limite com a máquina em dia: a demora é do app.
    Slow { limit: Duration, beat: Duration },
    /// A máquina travou em todas as medidas até [`PATIENCE`].
    Inconclusive { attempts: u32, beat: Duration },
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Slow { limit, beat } => write!(
                f,
                "não mudou em {limit:?} com a máquina em dia (o controle levou no máximo {beat:?})"
            ),
            Self::Inconclusive { attempts, beat } => write!(
                f,
                "inconclusivo: a máquina travou nas {attempts} medidas feitas em {PATIENCE:?} (o \
                 controle chegou a levar {beat:?})"
            ),
        }
    }
}

/// Faz a mudança com `act` e mede quanto `seen` leva para vê-la, com a regra do módulo. As duas
/// recebem o número da tentativa, a partir de 0: cada uma tem de fazer uma mudança que as
/// anteriores não fizeram, para o resultado velho não valer pelo novo.
pub(crate) fn measure(
    machine: &impl Machine,
    limit: Duration,
    mut act: impl FnMut(u32),
    mut seen: impl FnMut(u32) -> bool,
) -> Result<Duration, Failure> {
    let begun = machine.now();
    let mut attempt = 0;
    loop {
        act(attempt);
        let started = machine.now();
        loop {
            let done = seen(attempt);
            let took = machine.now().saturating_sub(started);
            if done && took <= limit {
                return Ok(took);
            }
            if took > limit {
                break;
            }
            machine.pause();
        }
        let beat = machine.slowest_beat(started);
        if beat < STALL {
            return Err(Failure::Slow { limit, beat });
        }
        attempt += 1;
        eprintln!("medida descartada: o controle levou {beat:?}, a máquina travou");
        loop {
            if machine.now().saturating_sub(begun) >= PATIENCE {
                return Err(Failure::Inconclusive {
                    attempts: attempt,
                    beat,
                });
            }
            if machine.slowest_beat(machine.now().saturating_sub(CALM)) < STALL {
                break;
            }
            machine.pause();
        }
    }
}

/// Uma batida que terminou: quando, e quanto tempo depois da anterior.
struct Beat {
    at: Duration,
    took: Duration,
}

/// O que a thread do controle divide com quem mede.
struct Pulse {
    origin: Instant,
    beats: Mutex<Vec<Beat>>,
    stop: AtomicBool,
}

impl Pulse {
    /// Conta o intervalo inteiro desde a batida anterior: assim entra também o tempo em que a
    /// thread ficou sem processador.
    fn record(&self) {
        let mut beats = self.beats.lock().unwrap();
        let at = self.origin.elapsed();
        let took = at.saturating_sub(beats.last().map_or(Duration::ZERO, |beat| beat.at));
        beats.push(Beat { at, took });
    }
}

/// O controle de verdade: grava um arquivo até o disco confirmar, espera o aviso do sistema de
/// arquivos e relê a pasta toda. É o que o índice precisa da máquina para ver uma edição.
pub(crate) struct Control {
    pulse: Arc<Pulse>,
    worker: Option<JoinHandle<()>>,
    /// Apagada depois de a thread parar (`Drop`).
    _dir: tempfile::TempDir,
}

impl Control {
    /// Liga o controle numa pasta só dele, preenchida por `fill` como a do teste, para a
    /// releitura ter o mesmo tamanho.
    pub(crate) fn start(fill: impl FnOnce(&Path)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fill(dir.path());
        let (sender, events) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(sender).unwrap();
        watcher.watch(dir.path(), RecursiveMode::Recursive).unwrap();
        let pulse = Arc::new(Pulse {
            origin: Instant::now(),
            beats: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
        });
        let shared = Arc::clone(&pulse);
        let root = dir.path().to_path_buf();
        let worker = std::thread::spawn(move || run(&shared, &root, &events, watcher));
        Self {
            pulse,
            worker: Some(worker),
            _dir: dir,
        }
    }
}

impl Machine for Control {
    fn now(&self) -> Duration {
        self.pulse.origin.elapsed()
    }

    fn pause(&self) {
        std::thread::sleep(TICK);
    }

    fn slowest_beat(&self, since: Duration) -> Duration {
        let beats = self.pulse.beats.lock().unwrap();
        let last = beats.last().map_or(Duration::ZERO, |beat| beat.at);
        beats
            .iter()
            .rev()
            .take_while(|beat| beat.at >= since)
            .map(|beat| beat.took)
            .fold(self.now().saturating_sub(last), Duration::max)
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.pulse.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// A thread do controle. Uma batida que falha (arquivo preso pelo antivírus, aviso perdido) não
/// é registrada: o intervalo até a próxima cresce e mostra a trava.
fn run(
    pulse: &Pulse,
    root: &Path,
    events: &Receiver<notify::Result<notify::Event>>,
    watcher: RecommendedWatcher,
) {
    let mut number = 0u32;
    while !pulse.stop.load(Ordering::SeqCst) {
        number += 1;
        if beat(root, events, &format!("batida-{number}.toml")).is_ok() {
            pulse.record();
        }
        std::thread::sleep(TICK);
    }
    drop(watcher);
}

fn beat(
    root: &Path,
    events: &Receiver<notify::Result<notify::Event>>,
    name: &str,
) -> io::Result<()> {
    let path = root.join(name);
    let mut file = fs::File::create(&path)?;
    file.write_all(b"batida = 1\n")?;
    file.sync_all()?;
    drop(file);
    wait_event(events, name)?;
    read_all(root)?;
    fs::remove_file(&path)
}

/// Espera o aviso do arquivo `name` (cada batida tem o seu: um aviso atrasado não serve).
fn wait_event(events: &Receiver<notify::Result<notify::Event>>, name: &str) -> io::Result<()> {
    let started = Instant::now();
    loop {
        let left = STALL.saturating_mul(2).saturating_sub(started.elapsed());
        match events.recv_timeout(left) {
            Ok(Ok(event)) if event.paths.iter().any(|path| path.ends_with(name)) => return Ok(()),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => return Err(io::ErrorKind::TimedOut.into()),
            Err(RecvTimeoutError::Disconnected) => return Err(io::ErrorKind::BrokenPipe.into()),
        }
    }
}

fn read_all(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            read_all(&entry.path())?;
        } else {
            fs::File::open(entry.path())?.read_to_end(&mut Vec::new())?;
        }
    }
    Ok(())
}

mod rule {
    //! A regra, com relógio e controle simulados: nada aqui depende da máquina.

    use std::cell::Cell;
    use std::ops::Range;

    use super::*;

    const LIMIT: Duration = Duration::from_secs(2);

    /// Uma máquina que fica travada no intervalo dado (em ms; vazio = nunca). Fora dele, a
    /// batida do controle leva 5 ms.
    struct Simulated {
        now: Cell<Duration>,
        stall: Range<u64>,
    }

    impl Simulated {
        fn new(stall: Range<u64>) -> Self {
            Self {
                now: Cell::new(Duration::ZERO),
                stall,
            }
        }
    }

    impl Machine for Simulated {
        fn now(&self) -> Duration {
            self.now.get()
        }

        fn pause(&self) {
            self.now.set(self.now.get() + TICK);
        }

        fn slowest_beat(&self, since: Duration) -> Duration {
            let healthy = Duration::from_millis(5);
            let from = Duration::from_millis(self.stall.start);
            let until = Duration::from_millis(self.stall.end).min(self.now.get());
            if until < since {
                return healthy;
            }
            until.saturating_sub(from).max(healthy)
        }
    }

    /// Mede um app que mostra a mudança `delays[tentativa]` ms depois dela (o último valor vale
    /// para as seguintes). Devolve o resultado e quantas mudanças foram feitas.
    fn run(machine: &Simulated, delays: &[u64]) -> (Result<Duration, Failure>, u32) {
        let edits = Cell::new(0);
        let edited_at = Cell::new(Duration::ZERO);
        let result = measure(
            machine,
            LIMIT,
            |_| {
                edits.set(edits.get() + 1);
                edited_at.set(machine.now());
            },
            |attempt| {
                let delay = delays[(attempt as usize).min(delays.len() - 1)];
                machine.now() >= edited_at.get() + Duration::from_millis(delay)
            },
        );
        (result, edits.get())
    }

    #[test]
    fn dentro_do_limite_passa_na_primeira() {
        let (result, edits) = run(&Simulated::new(0..0), &[300]);
        assert_eq!(result, Ok(Duration::from_millis(300)));
        assert_eq!(edits, 1);
    }

    #[test]
    fn demora_do_app_com_a_maquina_em_dia_reprova_na_hora() {
        // A segunda tentativa seria rápida: não pode haver segunda tentativa.
        let (result, edits) = run(&Simulated::new(0..0), &[2_100, 100]);
        assert!(matches!(result, Err(Failure::Slow { .. })), "{result:?}");
        assert_eq!(edits, 1);
    }

    #[test]
    fn batida_lenta_abaixo_da_trava_nao_desculpa_o_app() {
        let (result, edits) = run(&Simulated::new(100..590), &[2_100, 100]);
        assert!(matches!(result, Err(Failure::Slow { .. })), "{result:?}");
        assert_eq!(edits, 1);
    }

    #[test]
    fn trava_de_antes_da_medida_nao_desculpa_o_app() {
        let machine = Simulated::new(0..5_000);
        machine.now.set(Duration::from_millis(5_020));
        let (result, edits) = run(&machine, &[2_100, 100]);
        assert!(matches!(result, Err(Failure::Slow { .. })), "{result:?}");
        assert_eq!(edits, 1);
    }

    #[test]
    fn trava_da_maquina_descarta_a_medida_e_repete_quando_ela_volta() {
        let machine = Simulated::new(50..10_000);
        let (result, edits) = run(&machine, &[10_100, 300]);
        assert_eq!(result, Ok(Duration::from_millis(300)));
        assert_eq!(edits, 2);
        // A segunda mudança só saiu depois de a máquina ficar em dia por `CALM`.
        assert!(machine.now() >= Duration::from_millis(10_800));
    }

    #[test]
    fn demora_do_app_depois_da_trava_ainda_reprova() {
        let (result, edits) = run(&Simulated::new(50..10_000), &[10_100, 2_100, 100]);
        assert!(matches!(result, Err(Failure::Slow { .. })), "{result:?}");
        assert_eq!(edits, 2);
    }

    #[test]
    fn maquina_que_nao_volta_reprova_como_inconclusiva() {
        let machine = Simulated::new(50..1_000_000);
        let (result, edits) = run(&machine, &[1_000_000]);
        assert!(
            matches!(result, Err(Failure::Inconclusive { attempts: 1, .. })),
            "{result:?}"
        );
        assert_eq!(edits, 1);
        assert!(machine.now() < PATIENCE + LIMIT);
    }
}
