//! As versões salvas do pack, lidas direto do repositório: nada é gravado na pasta do pack.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use warden_jarmeta::Loader;
use warden_jarmeta::index::{JarIndex, JarIndexCache, sha256_hex};
use warden_packwiz::{HashFormat, Metafile, PackIndex, PackManifest, check_relative_path};
use warden_versioning::{PackRepo, SavedVersion, Snapshot};

use super::compare::{file_matches, plain_file};
use super::{LIMIT, ListedMod, ModList, is_hidden, may_be};
use crate::LogLoader;

/// Uma versão salva do pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    /// Número da versão.
    pub version: String,
    /// Quando foi publicada (RFC 3339), se foi.
    pub published: Option<String>,
    /// Minecraft da versão.
    pub minecraft: String,
    /// Loader da versão.
    pub loader: Option<LogLoader>,
    /// É mais velha que a atual do pack ([`History::current`]).
    pub outdated: bool,
}

impl Release {
    /// O log pode ser desta versão: o que ele diz do Minecraft e do loader é igual.
    pub(super) fn accepts(&self, list: &ModList) -> bool {
        list.minecraft
            .as_ref()
            .is_none_or(|minecraft| *minecraft == self.minecraft)
            && list.loader.is_none_or(|loader| Some(loader) == self.loader)
    }
}

/// O que se sabe dos mods de um jar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum JarMods {
    /// O jar nunca foi lido: só o nome do arquivo é conhecido.
    #[default]
    Unread,
    /// Lido, e o loader da versão não o mostra na lista de mods (biblioteca ou mod de outro
    /// loader).
    Unlisted,
    /// Id e versão de cada mod do jar para o loader da versão.
    Listed(BTreeMap<String, Option<String>>),
}

/// Um jar da pasta `mods` do jogador numa versão do pack.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavedMod {
    /// Nome para mostrar.
    pub name: String,
    /// Nome do arquivo.
    pub filename: String,
    /// O jogador pode desligar.
    pub optional: bool,
    /// Os mods do jar.
    pub jar: JarMods,
}

/// Os jars embutidos nos jars de uma versão. O loader os mostra na lista de mods, mas eles não
/// estão na pasta do jogador.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Embedded {
    /// Nomes de arquivo, em minúsculas.
    pub files: BTreeSet<String>,
    /// Ids dos mods.
    pub ids: BTreeSet<String>,
}

impl Embedded {
    /// O mod da lista é um destes. Quando a lista diz o arquivo, só ele decide: um jar solto na
    /// pasta com o id de um embutido é um mod a mais, e a cópia duplicada costuma ser a causa.
    pub(super) fn has(&self, listed: &ListedMod) -> bool {
        if let Some(file) = &listed.filename {
            let file = plain_file(file);
            return self
                .files
                .iter()
                .any(|known| file_matches(&file, &plain_file(known)).is_some());
        }
        listed.id.as_ref().is_some_and(|id| {
            self.ids.contains(id)
                || (is_hidden(id) && self.ids.iter().any(|known| may_be(id, known, false)))
        })
    }
}

/// Uma versão que pode ser a do jogador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// A versão.
    pub release: Release,
    /// SHA-256 do `pack.toml` salvo e do publicado (a exportação pode refazer o índice, e com
    /// ele o `pack.toml`).
    pub pack_sha256: BTreeSet<String>,
    /// Os jars que o jogador recebe na pasta `mods`. `None`: não foram lidos (a lista não traz
    /// mods, ou um arquivo desta versão está quebrado).
    pub mods: Option<Vec<SavedMod>>,
    /// O que vem dentro deles.
    pub embedded: Embedded,
}

/// O que foi lido do histórico para comparar com uma lista.
#[derive(Debug, Default)]
pub struct History {
    /// A versão atual do pack para os jogadores: a publicada mais nova ou, sem nenhuma
    /// publicada, a salva mais nova. `None`: nenhuma versão salva.
    pub current: Option<Release>,
    /// Da mais nova para a mais antiga: as [`LIMIT`] mais novas com o Minecraft e o loader do
    /// log, e a que tem o hash do `packwiz.json`, qualquer que seja.
    pub candidates: Vec<Candidate>,
    /// Jars sem índice no cache, pelo hash do pack. Quem chama pode baixá-los, indexá-los e
    /// ler o histórico de novo; o Fabric só diz ids, e sem eles a comparação fica incompleta.
    pub unread: BTreeSet<(HashFormat, String)>,
    /// Versões que não deu para ler (arquivo do pack ausente ou inválido) e ficaram de fora.
    pub unreadable: Vec<String>,
}

/// Falha ao ler o repositório do pack.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct ReadError(#[from] warden_versioning::Error);

/// Um arquivo do pack ausente ou inválido numa versão: ela fica de fora, com aviso.
#[derive(Debug, thiserror::Error)]
enum VersionError {
    #[error(transparent)]
    Repo(#[from] warden_versioning::Error),
    #[error(transparent)]
    Pack(#[from] warden_packwiz::Error),
    #[error("falta {0} ou não é texto")]
    Missing(String),
}

fn read(repo: &PackRepo, snapshot: &Snapshot, path: &str) -> Result<Vec<u8>, VersionError> {
    check_relative_path(path)?;
    repo.read_file_at(snapshot, path)?
        .ok_or_else(|| VersionError::Missing(path.to_owned()))
}

fn read_text(repo: &PackRepo, snapshot: &Snapshot, path: &str) -> Result<String, VersionError> {
    String::from_utf8(read(repo, snapshot, path)?)
        .map_err(|_| VersionError::Missing(path.to_owned()))
}

/// Os índices dos jars, lidos uma vez: as versões de um pack repetem quase todos.
struct Jars<'a> {
    cache: &'a JarIndexCache,
    sha256_for: &'a mut dyn FnMut(HashFormat, &str) -> Option<String>,
    known: HashMap<(HashFormat, String), Option<JarIndex>>,
}

impl Jars<'_> {
    fn get(&mut self, format: HashFormat, hash: &str) -> Option<&JarIndex> {
        let hash = hash.to_ascii_lowercase();
        let Self {
            cache,
            sha256_for,
            known,
        } = self;
        known
            .entry((format, hash))
            .or_insert_with_key(|(format, hash)| {
                let sha256 = if *format == HashFormat::Sha256 {
                    Some(hash.clone())
                } else {
                    sha256_for(*format, hash)
                };
                cache.load(&sha256?)
            })
            .as_ref()
    }
}

/// Lê do repositório as versões que podem ser a do jogador.
///
/// `sha256_for` traduz o hash que o pack usa (`sha1`, `sha512`…) no SHA-256 que o cache de
/// índices usa, pelo cache de downloads; `None` quando o jar não foi baixado.
///
/// # Errors
///
/// Falha ao listar as versões do repositório. Uma versão ilegível não é erro: fica em
/// [`History::unreadable`].
pub fn read_history(
    repo: &PackRepo,
    list: &ModList,
    cache: &JarIndexCache,
    sha256_for: &mut dyn FnMut(HashFormat, &str) -> Option<String>,
) -> Result<History, ReadError> {
    let published: BTreeMap<String, String> = repo
        .published_versions()?
        .into_iter()
        .map(|version| (version.version, version.date))
        .collect();
    // Da mais nova para a mais antiga; tags de outras branches de um pack importado não são do
    // histórico dele.
    let mut saved: Vec<SavedVersion> = repo.versions()?;
    saved.retain(|version| version.reachable);
    let current = saved
        .iter()
        .position(|version| published.contains_key(&version.version))
        .unwrap_or(0);

    let mut history = History::default();
    let mut jars = Jars {
        cache,
        sha256_for,
        known: HashMap::new(),
    };
    let mut compatible = 0;
    for (position, saved) in saved.iter().enumerate() {
        // Depois das 20, só interessa achar o hash, que pode ser de uma versão mais velha.
        if compatible == LIMIT && list.pack_sha256.is_none() && history.current.is_some() {
            break;
        }
        let snapshot = Snapshot::Version(saved.version.clone());
        let read = read_manifest(repo, &snapshot).and_then(|(manifest, saved_hash)| {
            let mut hashes = BTreeSet::from([saved_hash]);
            if saved.is_published {
                hashes.extend(
                    repo.published_manifest(&saved.version)?
                        .map(|bytes| sha256_hex(&bytes)),
                );
            }
            Ok((manifest, hashes))
        });
        let (manifest, pack_sha256) = match read {
            Ok(read) => read,
            Err(error) => {
                skip(&mut history, saved, &error);
                continue;
            }
        };
        let release = Release {
            version: saved.version.clone(),
            published: published.get(&saved.version).cloned(),
            minecraft: manifest.minecraft_version().unwrap_or_default().to_owned(),
            loader: manifest
                .loaders()
                .into_iter()
                .find_map(|(loader, _)| LogLoader::from_pack(loader)),
            outdated: position > current,
        };
        if position >= current && history.current.is_none() {
            history.current = Some(release.clone());
        }
        let has_hash = list
            .pack_sha256
            .as_ref()
            .is_some_and(|hash| pack_sha256.contains(hash));
        let fits = compatible < LIMIT && release.accepts(list);
        if !has_hash && !fits {
            continue;
        }
        let mut candidate = Candidate {
            release,
            pack_sha256,
            mods: None,
            embedded: Embedded::default(),
        };
        if !list.mods.is_empty() {
            match read_mods(repo, &snapshot, &manifest, &mut jars, &mut candidate) {
                Ok(mods) => candidate.mods = Some(mods),
                // O hash identifica a versão mesmo sem a lista de mods dela.
                Err(error) if has_hash => skip(&mut history, saved, &error),
                Err(error) => {
                    skip(&mut history, saved, &error);
                    continue;
                }
            }
        }
        compatible += usize::from(fits);
        history.candidates.push(candidate);
    }
    history.unread = jars
        .known
        .into_iter()
        .filter_map(|(key, index)| index.is_none().then_some(key))
        .collect();
    Ok(history)
}

fn skip(history: &mut History, saved: &SavedVersion, error: &VersionError) {
    tracing::warn!(version = saved.version, %error, "versão salva ilegível: fora da comparação");
    history.unreadable.push(saved.version.clone());
}

fn read_manifest(
    repo: &PackRepo,
    snapshot: &Snapshot,
) -> Result<(PackManifest, String), VersionError> {
    let bytes = read(repo, snapshot, "pack.toml")?;
    let hash = sha256_hex(&bytes);
    let text =
        String::from_utf8(bytes).map_err(|_| VersionError::Missing("pack.toml".to_owned()))?;
    Ok((PackManifest::parse(&text)?.value, hash))
}

/// Os jars que o jogador recebe na pasta `mods` nesta versão, pelo índice.
fn read_mods(
    repo: &PackRepo,
    snapshot: &Snapshot,
    manifest: &PackManifest,
    jars: &mut Jars<'_>,
    candidate: &mut Candidate,
) -> Result<Vec<SavedMod>, VersionError> {
    let mut mods = Vec::new();
    let index_file = &manifest.index.file;
    let index = PackIndex::parse(&read_text(repo, snapshot, index_file)?)?.value;
    let base = index_file.rsplit_once('/').map(|(folder, _)| folder);
    for entry in index.normalized_entries() {
        let destination = if entry.alias.is_empty() {
            &entry.file
        } else {
            &entry.alias
        };
        if !destination.starts_with("mods/") {
            continue;
        }
        let (name, filename, optional, format, hash) = if entry.metafile {
            let path = base.map_or_else(
                || entry.file.clone(),
                |base| format!("{base}/{}", entry.file),
            );
            let meta = Metafile::parse(&read_text(repo, snapshot, &path)?)?.value;
            if !meta.side.on_client() {
                continue;
            }
            let format = meta.hash_format()?;
            let optional = meta.option.is_some_and(|option| option.optional);
            (
                meta.name,
                meta.filename,
                optional,
                format,
                meta.download.hash,
            )
        } else {
            let format = if entry.hash_format.is_empty() {
                &index.hash_format
            } else {
                &entry.hash_format
            };
            let format = HashFormat::parse(format)?;
            (
                String::new(),
                destination.clone(),
                false,
                format,
                entry.hash,
            )
        };
        let filename = filename.rsplit('/').next().unwrap_or_default().to_owned();
        if !filename.to_ascii_lowercase().ends_with(".jar") {
            continue;
        }
        let jar = jars.get(format, &hash).map_or(JarMods::Unread, |index| {
            jar_mods(index, candidate.release.loader, &mut candidate.embedded)
        });
        mods.push(SavedMod {
            name: if name.is_empty() {
                filename.clone()
            } else {
                name
            },
            filename,
            optional,
            jar,
        });
    }
    Ok(mods)
}

/// Os mods do jar de cima, para o loader da versão; os embutidos vão para `embedded`.
fn jar_mods(index: &JarIndex, loader: Option<LogLoader>, embedded: &mut Embedded) -> JarMods {
    let loader = loader.map(|loader| match loader {
        LogLoader::Forge => Loader::Forge,
        LogLoader::NeoForge => Loader::NeoForge,
        LogLoader::Fabric => Loader::Fabric,
        LogLoader::Quilt => Loader::Quilt,
    });
    let mut listed = BTreeMap::new();
    for jar in &index.jars {
        if jar.parent.is_some() || !jar.path.is_empty() {
            embedded
                .files
                .extend(jar.path.rsplit('/').next().map(str::to_lowercase));
            embedded
                .ids
                .extend(jar.mods.iter().map(|module| module.id.clone()));
            continue;
        }
        for module in &jar.mods {
            if loader.is_none_or(|loader| module.loaders.contains(&loader)) {
                listed.insert(module.id.clone(), module.version.clone());
            }
        }
    }
    if listed.is_empty() {
        JarMods::Unlisted
    } else {
        JarMods::Listed(listed)
    }
}
