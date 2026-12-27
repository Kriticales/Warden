//! Mudanças externas no pack (ARCHITECTURE §15; ROADMAP A-05).
//!
//! [`PackWatcher`] vigia a pasta de um pack e avisa, sem repetir, quais [`Area`]s mudaram
//! quando outro programa (editor de texto, `git pull`, o jogo) mexe nos arquivos. As escritas
//! do próprio Warden não contam: quem escreve abre um [`WriteScope`] no [`WriteLedger`] e o
//! vigia descarta o que acontece durante o escopo e logo depois dele. Essas escritas já
//! avisam a interface por conta própria (`pack-changed`); contá-las de novo recarregaria a
//! tela duas vezes. Uma mudança externa que caia dentro de um escopo não se perde: o aviso
//! do próprio Warden faz a interface reler o disco depois da escrita.
//!
//! O vigia usa o `notify` e a sua própria espera: os eventos brutos viram um conjunto de áreas
//! e o aviso sai quando a pasta fica quieta por [`WatchConfig::debounce`] (ou, numa rajada
//! sem fim, em [`WatchConfig::max_wait`]), para um `git pull` gerar uma recarga só.
//!
//! A vigilância do sistema pertence à pasta que existia quando foi criada, não ao caminho: a
//! thread do vigia confere a pasta nas horas quietas, solta a vigilância quando ela some e cria
//! outra quando ela volta.

use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher, event::ModifyKind};
use warden_core::PackId;

use crate::{Error, ProjectErrorCode as Code, Result};

/// Parte do pack que uma mudança atinge (espelha `PackArea` do evento `pack-changed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Area {
    /// Mods, resource packs, shaders: o índice, os metafiles e os arquivos soltos.
    Inventory,
    /// Configs e demais arquivos do pack.
    Configs,
    /// Nome, autor e versões (`pack.toml`).
    Meta,
    /// Histórico de versões (repositório git do pack).
    History,
}

/// Todas as áreas, na ordem de [`Area`].
pub const ALL_AREAS: [Area; 4] = [Area::Inventory, Area::Configs, Area::Meta, Area::History];

/// Tempos do vigia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchConfig {
    /// Silêncio exigido antes de avisar (ARCHITECTURE §15: 500 ms).
    pub debounce: Duration,
    /// Espera máxima numa rajada contínua, para o aviso sair dentro dos 2 s do CA-T05-01.
    pub max_wait: Duration,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            debounce: Duration::from_millis(500),
            max_wait: Duration::from_millis(1200),
        }
    }
}

/// Folga depois de uma escrita do Warden em que os eventos do sistema ainda são dela.
pub const DEFAULT_GRACE: Duration = Duration::from_millis(750);

#[derive(Debug, Default)]
struct Entry {
    active: usize,
    quiet_until: Option<Instant>,
}

/// Registro das escritas do Warden por pack ("fichas de escrita").
#[derive(Debug, Clone)]
pub struct WriteLedger {
    grace: Duration,
    packs: Arc<Mutex<HashMap<PackId, Entry>>>,
}

impl Default for WriteLedger {
    fn default() -> Self {
        Self::new(DEFAULT_GRACE)
    }
}

impl WriteLedger {
    /// Registro vazio com a folga dada.
    #[must_use]
    pub fn new(grace: Duration) -> Self {
        Self {
            grace,
            packs: Arc::default(),
        }
    }

    /// Marca o começo de uma escrita do Warden no pack; vale até o escopo ser solto, mais a
    /// folga.
    #[must_use]
    pub fn begin(&self, pack: PackId) -> WriteScope {
        self.entries().entry(pack).or_default().active += 1;
        WriteScope {
            ledger: self.clone(),
            pack,
        }
    }

    /// Se um evento ocorrido em `at` é consequência de uma escrita do Warden.
    #[must_use]
    pub fn covers(&self, pack: PackId, at: Instant) -> bool {
        self.entries().get(&pack).is_some_and(|entry| {
            entry.active > 0 || entry.quiet_until.is_some_and(|until| at <= until)
        })
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<PackId, Entry>> {
        self.packs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Uma escrita do Warden em andamento (solta ao sair de escopo).
#[derive(Debug)]
pub struct WriteScope {
    ledger: WriteLedger,
    pack: PackId,
}

impl Drop for WriteScope {
    fn drop(&mut self) {
        let grace = self.ledger.grace;
        let mut entries = self.ledger.entries();
        if let Some(entry) = entries.get_mut(&self.pack) {
            entry.active = entry.active.saturating_sub(1);
            entry.quiet_until = Some(Instant::now() + grace);
        }
    }
}

/// Áreas atingidas por um caminho relativo à raiz do pack; vazio = nada que o Warden mostre.
#[must_use]
pub fn classify(relative: &Path) -> &'static [Area] {
    let parts: Vec<&str> = relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .collect();
    let Some(&first) = parts.first() else {
        return &[];
    };
    let name = parts.last().copied().unwrap_or(first);
    if first == ".git" {
        // Só o que muda o histórico: HEAD e as referências. Objetos e índice são ruído.
        let moves_history = parts
            .get(1)
            .is_some_and(|part| *part == "HEAD" || *part == "refs");
        return if moves_history && !has_extension(name, "lock") {
            &[Area::History]
        } else {
            &[]
        };
    }
    if ["warden-tmp", "tmp", "lock"]
        .iter()
        .any(|extension| has_extension(name, extension))
    {
        return &[];
    }
    if parts == [".warden", "mods.toml"] {
        return &[Area::Inventory, Area::History];
    }
    if parts.len() == 1 {
        match name {
            "pack.toml" => return &[Area::Meta, Area::Inventory],
            "index.toml" | ".packwizignore" => return &[Area::Inventory],
            ".gitignore" | ".gitattributes" => return &[],
            _ => {}
        }
    }
    if name.ends_with(".pw.toml") || matches!(first, "mods" | "resourcepacks" | "shaderpacks") {
        return &[Area::Inventory];
    }
    &[Area::Configs]
}

fn has_extension(name: &str, extension: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

enum Message {
    Changed(BTreeSet<Area>),
    Stop,
}

/// Vigia da pasta de um pack. Soltar o valor para o vigia.
pub struct PackWatcher {
    stop: Sender<Message>,
    worker: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for PackWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PackWatcher").finish_non_exhaustive()
    }
}

impl PackWatcher {
    /// Começa a vigiar `root`. `on_change` roda numa thread do vigia, uma vez por rajada, com
    /// as áreas atingidas em ordem.
    pub fn start(
        pack: PackId,
        root: &Path,
        ledger: WriteLedger,
        config: WatchConfig,
        on_change: impl Fn(Vec<Area>) + Send + 'static,
    ) -> Result<Self> {
        if !root.is_dir() {
            return Err(Error::new(
                Code::FolderMissing,
                format!("a pasta do pack não existe: {}", root.display()),
            ));
        }
        let (sender, receiver) = mpsc::channel();
        let probe = {
            let root = root.to_path_buf();
            let sender = sender.clone();
            RootProbe::start(pack, root.clone(), ledger.clone(), move || {
                watch_root(pack, &root, ledger.clone(), sender.clone())
            })
            .map_err(|error| watch_error(&error))?
        };
        let worker = std::thread::Builder::new()
            .name("warden-pack-watch".into())
            .spawn(move || run_worker(&receiver, config, probe, &on_change))
            .map_err(|error| Error::new(Code::Internal, error.to_string()))?;
        Ok(Self {
            stop: sender,
            worker: Some(worker),
        })
    }
}

impl Drop for PackWatcher {
    fn drop(&mut self) {
        // A thread é a dona da vigilância do sistema e a solta ao terminar. O pedido tem de ser
        // explícito: a vigilância guarda um lado do canal, que por isso nunca se fecha sozinho.
        let _ = self.stop.send(Message::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn watch_error(error: &notify::Error) -> Error {
    Error::new(
        Code::Internal,
        format!("não foi possível vigiar a pasta do pack: {error}"),
    )
}

/// Cria a vigilância do sistema para a pasta que está em `root` agora.
fn watch_root(
    pack: PackId,
    root: &Path,
    ledger: WriteLedger,
    sender: Sender<Message>,
) -> notify::Result<RecommendedWatcher> {
    let roots = roots_of(root);
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
        let Ok(event) = result else {
            return;
        };
        let at = Instant::now();
        if ledger.covers(pack, at) {
            return;
        }
        let areas = areas_of(&event, &roots);
        if !areas.is_empty() {
            // O vigia já parou se o envio falhar: nada a fazer.
            let _ = sender.send(Message::Changed(areas));
        }
    })?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    Ok(watcher)
}

fn roots_of(root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf()];
    if let Ok(canonical) = root.canonicalize()
        && canonical != root
    {
        roots.push(canonical);
    }
    roots
}

fn areas_of(event: &Event, roots: &[PathBuf]) -> BTreeSet<Area> {
    let mut found = BTreeSet::new();
    if matches!(
        event.kind,
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_))
    ) {
        return found;
    }
    for path in &event.paths {
        let Some(relative) = roots.iter().find_map(|root| path.strip_prefix(root).ok()) else {
            continue;
        };
        if relative.as_os_str().is_empty() {
            // A própria pasta do pack apagada ou renomeada: tudo mudou.
            if matches!(
                event.kind,
                EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
            ) {
                found.extend(ALL_AREAS);
            }
            continue;
        }
        found.extend(classify(relative));
    }
    found
}

/// Acompanha a pasta do pack, que pode sumir e voltar, e é dono da vigilância do sistema (`W`)
/// da pasta que existe agora. O Windows não avisa quando a própria pasta vigiada é apagada ou
/// renomeada, por isso a presença é conferida.
struct RootProbe<W, C> {
    pack: PackId,
    root: PathBuf,
    ledger: WriteLedger,
    /// Cria a vigilância. Uma nova a cada volta da pasta, em vez de religar a antiga: o `notify`
    /// guarda restos da pasta apagada e pode seguir a que foi renomeada.
    connect: C,
    watcher: Option<W>,
    present: bool,
    failure_logged: bool,
}

impl<W, C: Fn() -> notify::Result<W>> RootProbe<W, C> {
    fn start(pack: PackId, root: PathBuf, ledger: WriteLedger, connect: C) -> notify::Result<Self> {
        let watcher = Some(connect()?);
        Ok(Self {
            pack,
            root,
            ledger,
            connect,
            watcher,
            present: true,
            failure_logged: false,
        })
    }

    /// Confere a pasta e acerta a vigilância com ela. Devolve se é preciso reler o pack inteiro:
    /// a pasta sumiu, voltou ou só agora pôde ser vigiada de novo. A vigilância é refeita antes
    /// de responder, para a releitura cobrir o que mudou até ela existir, e mesmo quando quem
    /// recriou a pasta foi o próprio Warden (caso em que não há aviso a dar).
    fn check(&mut self) -> bool {
        let at = Instant::now();
        let present = self.root.is_dir();
        let mut changed = present != self.present;
        self.present = present;
        if !present {
            self.watcher = None;
        } else if self.watcher.is_none() {
            match (self.connect)() {
                Ok(watcher) => {
                    self.watcher = Some(watcher);
                    self.failure_logged = false;
                    changed = true;
                }
                // Fica para a próxima conferência; o registro sai uma vez só.
                Err(error) if !self.failure_logged => {
                    self.failure_logged = true;
                    tracing::warn!(%error, "a pasta do pack voltou, mas ainda não pôde ser vigiada");
                }
                Err(_) => {}
            }
        }
        changed && !self.ledger.covers(self.pack, at)
    }
}

fn run_worker<W, C: Fn() -> notify::Result<W>>(
    receiver: &mpsc::Receiver<Message>,
    config: WatchConfig,
    mut probe: RootProbe<W, C>,
    on_change: &dyn Fn(Vec<Area>),
) {
    let mut pending: BTreeSet<Area> = BTreeSet::new();
    let mut first: Option<Instant> = None;
    let mut last = Instant::now();
    loop {
        let wait = match first {
            None => config.debounce,
            Some(started) => {
                let deadline = (last + config.debounce).min(started + config.max_wait);
                deadline.saturating_duration_since(Instant::now())
            }
        };
        match receiver.recv_timeout(wait) {
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(Message::Changed(areas)) => {
                pending.extend(areas);
                last = Instant::now();
                first.get_or_insert(last);
            }
            Err(RecvTimeoutError::Timeout) => {
                if probe.check() {
                    pending.extend(ALL_AREAS);
                    first.get_or_insert_with(Instant::now);
                }
                // O tempo de espera da rajada acabou (ou a pasta sumiu ou voltou agora): avisa.
                if first.is_some() {
                    on_change(std::mem::take(&mut pending).into_iter().collect());
                    first = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn areas(path: &str) -> Vec<Area> {
        classify(Path::new(path)).to_vec()
    }

    #[test]
    fn caminhos_do_pack_caem_na_area_certa() {
        assert_eq!(areas("pack.toml"), [Area::Meta, Area::Inventory]);
        assert_eq!(areas("index.toml"), [Area::Inventory]);
        assert_eq!(areas("mods/sodium.pw.toml"), [Area::Inventory]);
        assert_eq!(areas("mods/solto.jar"), [Area::Inventory]);
        assert_eq!(areas("config/create-common.toml"), [Area::Configs]);
        assert_eq!(areas("kubejs/server_scripts/a.js"), [Area::Configs]);
        assert_eq!(areas("options.txt"), [Area::Configs]);
        assert_eq!(areas(".git/HEAD"), [Area::History]);
        assert_eq!(areas(".git/refs/heads/main"), [Area::History]);
    }

    #[test]
    fn ruido_nao_vira_mudanca() {
        assert!(areas("").is_empty());
        assert!(areas(".git/objects/ab/cdef").is_empty());
        assert!(areas(".git/index").is_empty());
        assert!(areas(".git/refs/heads/main.lock").is_empty());
        assert!(areas("pack.toml.123-0.warden-tmp").is_empty());
        assert!(areas("config/a.toml.tmp").is_empty());
        assert!(areas(".gitignore").is_empty());
    }

    #[test]
    fn ledger_cobre_o_escopo_e_a_folga_depois_dele() {
        let ledger = WriteLedger::new(Duration::from_millis(200));
        let pack = PackId::new();
        let other = PackId::new();
        assert!(!ledger.covers(pack, Instant::now()));
        let scope = ledger.begin(pack);
        assert!(ledger.covers(pack, Instant::now()));
        assert!(!ledger.covers(other, Instant::now()));
        drop(scope);
        assert!(ledger.covers(pack, Instant::now()));
        let later = Instant::now() + Duration::from_millis(400);
        assert!(!ledger.covers(pack, later));
    }

    #[test]
    fn escopos_aninhados_so_terminam_com_o_ultimo() {
        let ledger = WriteLedger::new(Duration::ZERO);
        let pack = PackId::new();
        let first = ledger.begin(pack);
        let second = ledger.begin(pack);
        drop(first);
        assert!(ledger.covers(pack, Instant::now() + Duration::from_secs(1)));
        drop(second);
        assert!(!ledger.covers(pack, Instant::now() + Duration::from_secs(1)));
    }

    /// Pasta de teste e quantas das próximas tentativas de vigiar devem falhar. Cada vigilância é
    /// um clone de `alive`: a contagem de donos diz quantas estão ligadas.
    struct Fixture {
        dir: tempfile::TempDir,
        alive: Arc<()>,
        failures: Arc<Mutex<usize>>,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir(dir.path().join("pack")).unwrap();
            Self {
                dir,
                alive: Arc::default(),
                failures: Arc::default(),
            }
        }

        fn root(&self) -> PathBuf {
            self.dir.path().join("pack")
        }

        fn probe(
            &self,
            pack: PackId,
            ledger: WriteLedger,
        ) -> RootProbe<Arc<()>, impl Fn() -> notify::Result<Arc<()>>> {
            let alive = self.alive.clone();
            let failures = self.failures.clone();
            let connect = move || {
                let mut left = failures.lock().unwrap();
                if *left > 0 {
                    *left -= 1;
                    return Err(notify::Error::generic("ainda não"));
                }
                Ok(alive.clone())
            };
            RootProbe::start(pack, self.root(), ledger, connect).unwrap()
        }

        /// Vigilâncias ligadas: fora a da própria fixture e a que fica dentro de `connect`.
        fn watching(&self) -> usize {
            Arc::strong_count(&self.alive) - 2
        }
    }

    #[test]
    fn vigilancia_que_falha_na_volta_da_pasta_e_tentada_de_novo() {
        let fixture = Fixture::new();
        let mut probe = fixture.probe(PackId::new(), WriteLedger::default());
        assert!(!probe.check());
        assert_eq!(fixture.watching(), 1);

        std::fs::remove_dir(fixture.root()).unwrap();
        assert!(probe.check(), "a pasta sumiu");
        assert_eq!(fixture.watching(), 0);
        assert!(!probe.check());

        *fixture.failures.lock().unwrap() = 2;
        std::fs::create_dir(fixture.root()).unwrap();
        assert!(probe.check(), "a pasta voltou");
        assert!(!probe.check(), "outra falha não é novidade");
        assert_eq!(fixture.watching(), 0);
        // O que mudou enquanto ninguém vigiava só aparece com mais uma releitura.
        assert!(probe.check(), "a vigilância voltou");
        assert_eq!(fixture.watching(), 1);
        assert!(!probe.check());
    }

    #[test]
    fn pasta_recriada_pelo_warden_volta_a_ser_vigiada_sem_aviso() {
        let fixture = Fixture::new();
        let ledger = WriteLedger::default();
        let pack = PackId::new();
        let mut probe = fixture.probe(pack, ledger.clone());
        let _scope = ledger.begin(pack);

        std::fs::remove_dir(fixture.root()).unwrap();
        assert!(!probe.check());
        assert_eq!(fixture.watching(), 0);
        std::fs::create_dir(fixture.root()).unwrap();
        assert!(!probe.check());
        assert_eq!(fixture.watching(), 1);
    }

    #[test]
    fn pasta_inexistente_e_recusada() {
        let error = PackWatcher::start(
            PackId::new(),
            Path::new("/nao/existe/mesmo"),
            WriteLedger::default(),
            WatchConfig::default(),
            |_| {},
        )
        .unwrap_err();
        assert_eq!(error.code, Code::FolderMissing);
    }
}
