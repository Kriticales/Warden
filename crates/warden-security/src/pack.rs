//! Os jars de um pack: leitura em paralelo e com cache.
//!
//! Na segunda vez nenhum jar é aberto: o hash vem do chamador ([`PackJar::sha256`], do índice do
//! cache de downloads) ou da identidade do arquivo que o índice de jars já guarda
//! ([`file_identity`]), e a leitura sai de [`SecurityCache`].

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use warden_core::CancellationToken;
use warden_jarmeta::index::{JarIndexCache, PackJar, file_identity};

use crate::budget::Turn;
use crate::cache::SecurityCache;
use crate::scan::scan_in_turn;
use crate::{Error, JarReport, ScanLimits, SignatureList};

/// Onde guardar o que já foi lido.
#[derive(Debug, Clone, Copy)]
pub struct Caches<'a> {
    /// As leituras de segurança.
    pub reports: &'a SecurityCache,
    /// O índice de jars, que sabe o hash de cada arquivo já visto sem reler o jar.
    pub files: &'a JarIndexCache,
}

/// Como ler os jars de um pack.
#[derive(Clone, Copy)]
pub struct PackOptions<'a> {
    /// `None`: lê tudo e não grava nada.
    pub caches: Option<Caches<'a>>,
    /// Limites de cada jar.
    pub limits: ScanLimits,
    /// Parar no meio, inclusive de um jar: os que faltam ficam de fora do resultado.
    pub cancel: &'a CancellationToken,
    /// Chamada a cada jar terminado, com quantos já foram. Vem de várias threads, e os números
    /// podem chegar fora de ordem.
    pub on_progress: &'a (dyn Fn(usize) + Sync),
}

/// O resultado de um jar do pack.
#[derive(Debug)]
pub struct ScannedJar {
    /// [`PackJar::item`].
    pub item: String,
    /// A leitura, ou por que não deu. `Err` nunca quer dizer que o jar está limpo: ele não foi
    /// conferido.
    pub result: Result<JarReport, Error>,
    /// Veio do cache.
    pub from_cache: bool,
    /// O jar foi lido inteiro do disco.
    pub read: bool,
}

/// Resultado de [`scan_pack`].
#[derive(Debug, Default)]
pub struct PackScan {
    /// Um por jar, na ordem da entrada.
    pub jars: Vec<ScannedJar>,
    /// Foi interrompido: faltam jars.
    pub cancelled: bool,
    /// Quantas gravações do cache falharam. Não é erro: na próxima vez o jar é lido de novo.
    pub cache_write_failures: usize,
}

/// Lê os jars, até 8 ao mesmo tempo. Um jar grande não segura os outros: cada leitor pega o
/// próximo da fila. Só os que ocupam muita memória esperam um pelo outro.
#[must_use]
pub fn scan_pack(jars: &[PackJar], list: &SignatureList, options: &PackOptions<'_>) -> PackScan {
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .clamp(1, 8)
        .min(jars.len());
    let next = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let write_failures = AtomicUsize::new(0);
    let heavy = Mutex::new(());
    let worker = || {
        let mut done = Vec::new();
        while !options.cancel.is_cancelled() {
            let position = next.fetch_add(1, Ordering::Relaxed);
            let Some(jar) = jars.get(position) else {
                break;
            };
            let (scanned, failures) = scan_one(jar, list, options, &heavy);
            if matches!(scanned.result, Err(Error::Cancelled)) {
                break;
            }
            write_failures.fetch_add(failures, Ordering::Relaxed);
            done.push((position, scanned));
            (options.on_progress)(finished.fetch_add(1, Ordering::Relaxed) + 1);
        }
        done
    };
    let mut slots: Vec<Option<ScannedJar>> = jars.iter().map(|_| None).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers).map(|_| scope.spawn(worker)).collect();
        for handle in handles {
            // Uma leitura não entra em pânico (QUALITY §2); se entrar, os jars daquele leitor
            // aparecem como falha (abaixo) em vez de sumir do resultado.
            for (position, scanned) in handle.join().unwrap_or_default() {
                if let Some(slot) = slots.get_mut(position) {
                    *slot = Some(scanned);
                }
            }
        }
    });
    let cancelled = options.cancel.is_cancelled() && slots.iter().any(Option::is_none);
    let jars = slots
        .into_iter()
        .zip(jars)
        .filter_map(|(slot, jar)| match slot {
            None if !cancelled => Some(ScannedJar {
                item: jar.item.clone(),
                result: Err(Error::Interrupted),
                from_cache: false,
                read: false,
            }),
            slot => slot,
        })
        .collect();
    PackScan {
        jars,
        cancelled,
        cache_write_failures: write_failures.into_inner(),
    }
}

/// Um jar, e quantas gravações do cache falharam.
fn scan_one(
    jar: &PackJar,
    list: &SignatureList,
    options: &PackOptions<'_>,
    heavy: &Mutex<()>,
) -> (ScannedJar, usize) {
    let scanned = |result, from_cache, read| ScannedJar {
        item: jar.item.clone(),
        result,
        from_cache,
        read,
    };
    let known = jar.sha256.as_deref().map(str::to_ascii_lowercase);
    let mut identity = None;
    if let Some(caches) = &options.caches {
        let sha256 = known.or_else(|| {
            identity = file_identity(&jar.path);
            caches.files.known_sha256(identity.as_deref()?)
        });
        let report = sha256.and_then(|sha| caches.reports.load(&sha, list.version()));
        if let Some(report) = report {
            return (scanned(Ok(report), true, false), 0);
        }
    }
    let mut turn = Turn::new(heavy);
    let result = read_file(&jar.path, options.limits.max_file_bytes, &mut turn)
        .and_then(|bytes| scan_in_turn(&bytes, list, &options.limits, options.cancel, turn));
    let mut failures = 0;
    if let (Ok(report), Some(caches)) = (&result, &options.caches) {
        failures += usize::from(caches.reports.store(report).is_err());
        if let Some(identity) = &identity {
            let remembered = caches
                .files
                .remember_sha256(identity, &report.hashes.sha256);
            failures += usize::from(remembered.is_err());
        }
    }
    (scanned(result, false, true), failures)
}

/// Lê o arquivo inteiro, recusando o que passa do limite.
fn read_file(path: &Path, limit: u64, turn: &mut Turn<'_>) -> Result<Vec<u8>, Error> {
    let failed = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let file = File::open(path).map_err(failed)?;
    let size = file.metadata().map_err(failed)?.len();
    let too_large = |actual| Error::FileTooLarge { limit, actual };
    if size > limit {
        return Err(too_large(size));
    }
    let capacity = usize::try_from(size).unwrap_or(0);
    turn.wait_if_heavy(capacity);
    let mut bytes = Vec::with_capacity(capacity);
    // O arquivo pode crescer entre a medida e a leitura.
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    let actual = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if actual > limit {
        return Err(too_large(actual));
    }
    Ok(bytes)
}
