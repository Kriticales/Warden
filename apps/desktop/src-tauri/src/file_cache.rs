//! Resultado da leitura de um arquivo guardado em memória enquanto o arquivo não muda.
//!
//! Serve às leituras que passam pelo pack inteiro a cada consulta (metadados dos jars, faixas
//! das configs): só o que mudou no disco é aberto de novo. A identidade é o caminho, o tamanho
//! e a data de modificação, conferidos a cada leitura.
//!
//! Dois cuidados para nunca devolver resultado velho:
//! - arquivo gravado há menos de [`SETTLE`] não é guardado: outra gravação do mesmo tamanho
//!   ainda poderia sair com a mesma data;
//! - arquivo que não se lê também não: a próxima consulta tenta de novo.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

/// Idade mínima da última gravação para a data identificar o conteúdo: 2 s é o passo das datas
/// no FAT e no exFAT, os mais grossos.
const SETTLE: Duration = Duration::from_secs(2);

/// Teto de leitores em paralelo.
const MAX_THREADS: usize = 8;

/// Data de modificação em nanossegundos desde 1970 (0 quando o sistema não a informa).
pub(crate) fn modified_nanos(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos())
}

/// A data `modified` é velha o bastante para identificar o conteúdo. Data desconhecida ou no
/// futuro nunca é.
pub(crate) fn settled(modified: u128) -> bool {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    settled_at(modified, now)
}

fn settled_at(modified: u128, now: u128) -> bool {
    modified != 0 && now.saturating_sub(modified) >= SETTLE.as_nanos()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: u128,
}

impl Stamp {
    fn of(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        Some(Self {
            len: meta.len(),
            modified: modified_nanos(&meta),
        })
    }
}

struct Entry<T> {
    stamp: Stamp,
    value: Arc<T>,
    /// Número da última leitura que usou a entrada.
    used: u64,
}

struct Entries<T> {
    files: HashMap<PathBuf, Entry<T>>,
    /// Quantas leituras já começaram.
    reads: u64,
}

/// O que uma leitura devolveu.
pub(crate) struct Reads<T> {
    /// Na ordem dos caminhos pedidos; `None` para o arquivo que não se leu.
    pub(crate) values: Vec<Option<Arc<T>>>,
    /// Quantos arquivos foram abertos (os demais vieram da memória).
    pub(crate) opened: usize,
}

/// Resultados guardados por arquivo, até `capacity` deles além dos da leitura em curso.
pub(crate) struct FileCache<T> {
    entries: Mutex<Entries<T>>,
    capacity: usize,
}

impl<T: Send + Sync> FileCache<T> {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            entries: Mutex::new(Entries {
                files: HashMap::new(),
                reads: 0,
            }),
            capacity,
        }
    }

    /// Nunca fica presa durante a leitura de um arquivo.
    fn lock(&self) -> MutexGuard<'_, Entries<T>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Os resultados de `paths`: da memória, para os que não mudaram, ou de `load`, chamada em
    /// paralelo (`None`: o arquivo não se leu). Bloqueia: chame fora das threads do Tokio.
    pub(crate) fn read(
        &self,
        paths: &[PathBuf],
        load: impl Fn(&Path) -> Option<T> + Sync,
    ) -> Reads<T> {
        let read = {
            let mut entries = self.lock();
            entries.reads += 1;
            entries.reads
        };
        let opened = AtomicUsize::new(0);
        let next = AtomicUsize::new(0);
        // Cada leitor pega o próximo da fila: um arquivo enorme não segura os outros.
        let work = || {
            let mut done = Vec::new();
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(path) = paths.get(index) else {
                    return done;
                };
                done.push((index, self.read_one(path, read, &load, &opened)));
            }
        };
        let threads = std::thread::available_parallelism()
            .map_or(2, std::num::NonZero::get)
            .min(MAX_THREADS)
            .min(paths.len());
        let mut found: Vec<(usize, Option<Arc<T>>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
            handles
                .into_iter()
                .flat_map(|handle| handle.join().unwrap_or_default())
                .collect()
        });
        found.sort_unstable_by_key(|(index, _)| *index);
        let mut values = vec![None; paths.len()];
        for (index, value) in found {
            if let Some(slot) = values.get_mut(index) {
                *slot = value;
            }
        }
        let opened = opened.into_inner();
        if opened > 0 {
            self.forget(read);
        }
        Reads { values, opened }
    }

    fn read_one(
        &self,
        path: &Path,
        read: u64,
        load: &(impl Fn(&Path) -> Option<T> + Sync),
        opened: &AtomicUsize,
    ) -> Option<Arc<T>> {
        // A data é a de antes da leitura: se o arquivo mudar no meio, a próxima não bate.
        let stamp = Stamp::of(path);
        if let Some(entry) = self.lock().files.get_mut(path)
            && Some(entry.stamp) == stamp
        {
            entry.used = read;
            return Some(Arc::clone(&entry.value));
        }
        opened.fetch_add(1, Ordering::Relaxed);
        let value = Arc::new(load(path)?);
        if let Some(stamp) = stamp
            && settled(stamp.modified)
        {
            self.lock().files.insert(
                path.to_owned(),
                Entry {
                    stamp,
                    value: Arc::clone(&value),
                    used: read,
                },
            );
        }
        Some(value)
    }

    /// Descarta o que saiu do disco e, acima do teto, o que está há mais tempo sem uso. O que a
    /// leitura `read` usou fica sempre: um pack maior que o teto não perde o proveito.
    fn forget(&self, read: u64) {
        let idle: Vec<PathBuf> = self
            .lock()
            .files
            .iter()
            .filter(|(_, entry)| entry.used < read)
            .map(|(path, _)| path.clone())
            .collect();
        let gone: Vec<PathBuf> = idle.into_iter().filter(|path| !path.is_file()).collect();
        let mut entries = self.lock();
        for path in &gone {
            entries.files.remove(path);
        }
        let excess = entries.files.len().saturating_sub(self.capacity);
        if excess == 0 {
            return;
        }
        let mut oldest: Vec<(u64, PathBuf)> = entries
            .files
            .iter()
            .filter(|(_, entry)| entry.used < read)
            .map(|(path, entry)| (entry.used, path.clone()))
            .collect();
        oldest.sort_unstable();
        for (_, path) in oldest.into_iter().take(excess) {
            entries.files.remove(&path);
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.lock().files.len()
    }
}

/// Troca a data de modificação de um arquivo de teste.
#[cfg(test)]
pub(crate) fn set_modified(path: &Path, time: SystemTime) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

/// Recua a data de modificação, para o arquivo recém-gravado do teste poder ser guardado.
#[cfg(test)]
pub(crate) fn age(path: &Path, by: Duration) {
    set_modified(path, SystemTime::now() - by);
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    fn file(dir: &Path, name: &str, text: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        age(&path, HOUR);
        path
    }

    fn read(cache: &FileCache<String>, paths: &[PathBuf]) -> (Vec<Option<String>>, usize) {
        let reads = cache.read(paths, |path| fs::read_to_string(path).ok());
        let values = reads.values.iter();
        (
            values.map(|v| v.as_deref().cloned()).collect(),
            reads.opened,
        )
    }

    #[test]
    fn so_abre_de_novo_o_que_mudou_e_mantem_a_ordem() {
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<PathBuf> = (0..20)
            .map(|n| file(dir.path(), &format!("{n}.txt"), &format!("valor {n}")))
            .collect();
        let cache = FileCache::new(100);
        let expected: Vec<Option<String>> = (0..20).map(|n| Some(format!("valor {n}"))).collect();
        assert_eq!(read(&cache, &paths), (expected.clone(), 20));
        assert_eq!(read(&cache, &paths), (expected, 0));

        // Mesmo tamanho, outra data.
        fs::write(&paths[3], "VALOR 3").unwrap();
        age(&paths[3], HOUR / 2);
        let (values, opened) = read(&cache, &paths);
        assert_eq!(opened, 1);
        assert_eq!(values[3].as_deref(), Some("VALOR 3"));
    }

    #[test]
    fn a_data_so_identifica_o_conteudo_depois_de_assentar() {
        let now = 100 * SETTLE.as_nanos();
        assert!(settled_at(now - SETTLE.as_nanos(), now));
        assert!(!settled_at(now - SETTLE.as_nanos() + 1, now));
        assert!(!settled_at(now + 1, now));
        assert!(!settled_at(0, now));
    }

    #[test]
    fn arquivo_sem_data_firme_ou_ilegivel_nao_e_guardado() {
        let dir = tempfile::tempdir().unwrap();
        let path = file(dir.path(), "a.txt", "900");
        let paths = [path.clone(), dir.path().join("nao-existe.txt")];
        let future = SystemTime::now() + HOUR;
        set_modified(&path, future);
        let cache = FileCache::new(100);
        assert_eq!(read(&cache, &paths), (vec![Some("900".into()), None], 2));
        assert_eq!(cache.len(), 0);
        // Outra gravação com o mesmo tamanho e a mesma data: vale o conteúdo de agora.
        fs::write(&path, "800").unwrap();
        set_modified(&path, future);
        assert_eq!(read(&cache, &paths).0[0].as_deref(), Some("800"));
    }

    #[test]
    fn descarta_o_que_sumiu_e_o_mais_antigo_acima_do_teto() {
        let dir = tempfile::tempdir().unwrap();
        let old = [file(dir.path(), "a", "a"), file(dir.path(), "b", "b")];
        let cache = FileCache::new(3);
        read(&cache, &old);
        fs::remove_file(&old[0]).unwrap();
        let next = [file(dir.path(), "c", "c"), file(dir.path(), "d", "d")];
        read(&cache, &next);
        assert_eq!(cache.len(), 3);
        // `b` continua no disco: o que sumiu foi `a`.
        assert_eq!(read(&cache, &old[1..]).1, 0);

        // Um pack maior que o teto fica inteiro; o resto sai.
        let big: Vec<PathBuf> = (0..5)
            .map(|n| file(dir.path(), &format!("g{n}"), "g"))
            .collect();
        read(&cache, &big);
        assert_eq!(cache.len(), 5);
        assert_eq!(read(&cache, &big).1, 0);
        assert_eq!(read(&cache, &old[1..]).1, 1);
    }
}
