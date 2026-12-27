//! Leitura dos materiais dos jars de um pack, em paralelo e com o cache.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{JarMaterials, MaterialsCache, read_materials};
use crate::error::{Error, LimitKind};
use crate::index::{JarFailure, PackJar, file_identity, sha256_hex};
use crate::limits::Limits;

/// Números da leitura.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MaterialsStats {
    /// Jars pedidos.
    pub jars: usize,
    /// Leituras que vieram do cache.
    pub cache_hits: usize,
    /// Jars lidos inteiros do disco (zero quando o cache reconheceu todos).
    pub jars_read: usize,
}

/// Resultado de [`read_pack_materials`].
#[derive(Debug)]
pub struct PackMaterials {
    /// Item do pack e o que o jar dele declara, na ordem pedida (sem os que falharam).
    pub jars: Vec<(String, JarMaterials)>,
    /// Jars que não deu para ler.
    pub failures: Vec<JarFailure>,
    /// Números da leitura.
    pub stats: MaterialsStats,
}

struct Done {
    materials: JarMaterials,
    from_cache: bool,
    read: bool,
}

/// Lê os materiais dos jars de um pack. `on_done` recebe quantos já terminaram, de qualquer
/// thread e fora de ordem. Falhar ao gravar o cache não é erro: na próxima vez o jar é lido de
/// novo.
#[must_use]
pub fn read_pack_materials(
    jars: &[PackJar],
    cache: Option<&MaterialsCache>,
    limits: &Limits,
    on_done: &(dyn Fn(usize) + Sync),
) -> PackMaterials {
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .clamp(1, 8)
        .min(jars.len().max(1));
    let next = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let mut slots: Vec<Option<Result<Done, Error>>> = jars.iter().map(|_| None).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let position = next.fetch_add(1, Ordering::Relaxed);
                        let Some(jar) = jars.get(position) else {
                            break done;
                        };
                        done.push((position, read_one(jar, cache, limits)));
                        on_done(finished.fetch_add(1, Ordering::Relaxed) + 1);
                    }
                })
            })
            .collect();
        for handle in handles {
            for (position, result) in handle.join().unwrap_or_default() {
                if let Some(slot) = slots.get_mut(position) {
                    *slot = Some(result);
                }
            }
        }
    });
    let mut out = PackMaterials {
        jars: Vec::new(),
        failures: Vec::new(),
        stats: MaterialsStats {
            jars: jars.len(),
            ..MaterialsStats::default()
        },
    };
    for (slot, jar) in slots.into_iter().zip(jars) {
        let result = slot.unwrap_or_else(|| {
            Err(Error::Read {
                path: jar.path.clone(),
                source: std::io::Error::other("a leitura dos materiais parou"),
            })
        });
        match result {
            Ok(done) => {
                out.stats.cache_hits += usize::from(done.from_cache);
                out.stats.jars_read += usize::from(done.read);
                out.jars.push((jar.item.clone(), done.materials));
            }
            Err(error) => out.failures.push(JarFailure {
                item: jar.item.clone(),
                error,
            }),
        }
    }
    out
}

fn read_one(jar: &PackJar, cache: Option<&MaterialsCache>, limits: &Limits) -> Result<Done, Error> {
    let identity = cache.and_then(|_| file_identity(&jar.path));
    let known = jar
        .sha256
        .clone()
        .or_else(|| cache?.index().known_sha256(identity.as_deref()?));
    let hit = |sha: &str, read| {
        Some(Done {
            materials: cache?.load(sha)?,
            from_cache: true,
            read,
        })
    };
    if let Some(done) = known.as_deref().and_then(|sha| hit(sha, false)) {
        return Ok(done);
    }
    // O hash e a leitura saem dos mesmos bytes.
    let bytes = read_capped(&jar.path, limits)?;
    let sha = sha256_hex(&bytes);
    if let (Some(cache), Some(identity)) = (cache, &identity) {
        let _ = cache.index().remember_sha256(identity, &sha);
    }
    if let Some(done) = hit(&sha, true) {
        return Ok(done);
    }
    let materials = read_materials(&bytes, sha, limits)?;
    if let Some(cache) = cache {
        let _ = cache.store(&materials);
    }
    Ok(Done {
        materials,
        from_cache: false,
        read: true,
    })
}

/// O arquivo inteiro, recusando o que passa de [`Limits::max_file_bytes`].
fn read_capped(path: &Path, limits: &Limits) -> Result<Vec<u8>, Error> {
    let error = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(error)?
        .take(limits.max_file_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(error)?;
    let actual = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if actual > limits.max_file_bytes {
        return Err(Error::LimitExceeded {
            kind: LimitKind::FileSize,
            limit: limits.max_file_bytes,
            actual,
        });
    }
    Ok(bytes)
}
