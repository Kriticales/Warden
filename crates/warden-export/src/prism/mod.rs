//! Instância pronta para o Prism (E-04; ADR-0050; ARCHITECTURE §12.3): um `.mrpack` gerado pelo
//! Warden em que o Prism baixa os mods pelos endereços de `files[].downloads` — inclusive os da
//! CurseForge, com a chave do próprio jogador — e que o `packwiz modrinth export` não sabe fazer.

mod model;
mod plan;
mod validate;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use futures_util::{StreamExt as _, TryStreamExt as _, stream};
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use tempfile::NamedTempFile;
use url::Url;
use warden_core::{CancellationToken, NoProgress, Progress, ProgressSink, retry_on_sharing_error};
use warden_curseforge::{CurseforgeClient, Distribution, FileRef};
use warden_http::{DownloadRequest, HttpClient};
use warden_instance::{DownloadCache, FileOrigin};
use warden_modrinth::{HashAlgorithm, ModrinthClient};
use warden_packwiz::{HashFormat, Side};
use warden_packwiz_cli::Packwiz;
use zip::write::SimpleFileOptions;

pub use model::{
    PrismAnalysis, PrismBlockedMod, PrismLocalFile, PrismOptions, PrismResult, PrismSwap,
};
use plan::{PackPlan, RefItem, RefSource, curseforge_cdn_url, mrpack_loader_key};

use crate::native::{
    ExportSource, Staged, check_destination, compression_for, off_async_threads, prepare_stage,
    read_source,
};
use crate::{Error, ExportErrorCode, Result};

/// Etapa de resolução dos arquivos (rótulo no catálogo da interface).
pub const STAGE_RESOLVE: &str = "prismResolve";
/// Rótulo da etapa de resolução.
pub const STAGE_RESOLVE_LABEL: &str = "export.prism.resolve";

/// Endereço público da CDN da CurseForge, o que vai gravado no arquivo.
const CURSEFORGE_CDN: &str = "https://edge.forgecdn.net";

/// Quantos arquivos fora do cache baixam ao mesmo tempo: o mesmo que o Testar
/// (`MaterializeOptions::max_parallel_downloads`).
const PARALLEL_DOWNLOADS: usize = 6;

/// Servidores que a geração consulta.
pub struct PrismServices {
    /// Cliente HTTP (downloads).
    pub http: HttpClient,
    /// Cliente da CurseForge; sem chave não confere a distribuição.
    pub curseforge: Option<CurseforgeClient>,
    /// Cliente do Modrinth (troca de mods bloqueados).
    pub modrinth: ModrinthClient,
    /// Cache de downloads (`cache/downloads`).
    pub cache: Arc<DownloadCache>,
    /// De onde baixar os arquivos da CurseForge; só os testes trocam (`None` = CDN pública). O
    /// endereço gravado no arquivo é sempre o da CDN pública.
    pub cdn_download_base: Option<Url>,
}

impl PrismServices {
    /// Serviços com a CDN pública da CurseForge.
    #[must_use]
    pub fn new(
        http: HttpClient,
        curseforge: Option<CurseforgeClient>,
        modrinth: ModrinthClient,
        cache: Arc<DownloadCache>,
    ) -> Self {
        Self {
            http,
            curseforge,
            modrinth,
            cache,
            cdn_download_base: None,
        }
    }
}

fn cancelled() -> Error {
    Error::internal("exportação cancelada")
}

fn lookup(error: impl Display) -> Error {
    Error::new(ExportErrorCode::PrismLookupFailed, error.to_string())
}

/// Mod bloqueado, com o alvo da troca (endereço e hashes do arquivo do Modrinth).
struct Blocked {
    view: PrismBlockedMod,
    target: Option<SwapTarget>,
    index: usize,
}

struct SwapTarget {
    url: String,
    filename: String,
    sha1: String,
    sha512: String,
    size: u64,
}

async fn find_blocked(
    services: &PrismServices,
    plan: &PackPlan,
    cancel: &CancellationToken,
) -> Result<Vec<Blocked>> {
    let curseforge: Vec<(usize, u32, u32)> = plan
        .refs
        .iter()
        .enumerate()
        .filter_map(|(i, r)| match r.source {
            RefSource::Curseforge { project, file } => Some((i, project, file)),
            _ => None,
        })
        .collect();
    if curseforge.is_empty() {
        return Ok(Vec::new());
    }
    let client = services
        .curseforge
        .as_ref()
        .filter(|client| client.has_key())
        .ok_or_else(|| {
            Error::new(
                ExportErrorCode::PrismCurseforgeKeyMissing,
                "falta a chave da CurseForge",
            )
        })?;
    let refs: Vec<FileRef> = curseforge
        .iter()
        .map(|&(_, p, f)| FileRef::new(u64::from(p), u64::from(f)))
        .collect();
    let answers = match client.distribution(&refs, Some(cancel)).await {
        Ok(answers) => answers,
        Err(warden_curseforge::Error::Http(warden_http::Error::Cancelled)) => {
            return Err(cancelled());
        }
        Err(warden_curseforge::Error::KeyMissing) => {
            return Err(Error::new(
                ExportErrorCode::PrismCurseforgeKeyMissing,
                "falta a chave da CurseForge",
            ));
        }
        Err(error) => return Err(lookup(error)),
    };
    let mut blocked = Vec::new();
    for (&(index, ..), answer) in curseforge.iter().zip(answers) {
        let page_url = match answer.distribution {
            Distribution::Allowed { .. } => continue,
            Distribution::Blocked { page_url } => page_url,
            Distribution::Missing => None,
        };
        let item = &plan.refs[index];
        blocked.push(Blocked {
            view: PrismBlockedMod {
                path: item.meta_path.clone(),
                name: item.name.clone(),
                file_name: item.filename.clone(),
                page_url,
                swap: None,
            },
            target: None,
            index,
        });
    }
    find_swaps(services, plan, &mut blocked, cancel).await?;
    Ok(blocked)
}

/// Procura o mesmo arquivo no Modrinth, pelo SHA-1 do metafile.
async fn find_swaps(
    services: &PrismServices,
    plan: &PackPlan,
    blocked: &mut [Blocked],
    cancel: &CancellationToken,
) -> Result<()> {
    let sha1_of = |b: &Blocked| {
        let expected = &plan.refs[b.index].expected;
        (expected.format == HashFormat::Sha1).then(|| expected.value.trim().to_ascii_lowercase())
    };
    let hashes: Vec<String> = blocked.iter().filter_map(sha1_of).collect();
    if hashes.is_empty() {
        return Ok(());
    }
    let found = match services
        .modrinth
        .version_files(&hashes, HashAlgorithm::Sha1, Some(cancel))
        .await
    {
        Ok(found) => found,
        Err(warden_modrinth::Error::Http(warden_http::Error::Cancelled)) => {
            return Err(cancelled());
        }
        Err(error) => return Err(lookup(error)),
    };
    for entry in blocked {
        let Some(hash) = sha1_of(entry) else { continue };
        let Some(version) = found.get(&hash) else {
            continue;
        };
        let Some(file) = version
            .files
            .iter()
            .find(|f| f.hashes.sha1.eq_ignore_ascii_case(&hash))
        else {
            continue;
        };
        if file.hashes.sha512.is_empty() || file.size == 0 || !file.url.starts_with("https://") {
            continue;
        }
        entry.view.swap = Some(PrismSwap {
            project_id: version.project_id.clone(),
            version_id: version.id.clone(),
            version_number: version.version_number.clone(),
            file_name: file.filename.clone(),
        });
        entry.target = Some(SwapTarget {
            url: file.url.clone(),
            filename: file.filename.clone(),
            sha1: hash,
            sha512: file.hashes.sha512.to_ascii_lowercase(),
            size: file.size,
        });
    }
    Ok(())
}

fn untrusted_count(plan: &PackPlan) -> usize {
    plan.refs
        .iter()
        .filter(|r| !matches!(r.source, RefSource::Modrinth { .. }))
        .count()
        + plan
            .overrides
            .keys()
            .filter(|p| plan::is_loose_mod_jar(p))
            .count()
}

/// O que a geração vai fazer: contagens, mods bloqueados (com a troca possível) e arquivos de
/// terceiros que pedem confirmação. Só lê o pack e consulta Modrinth e CurseForge; não baixa
/// arquivos nem escreve nada. É [`read_source`] seguida de [`analyze_prism_files`].
pub async fn analyze_prism(
    root: &Path,
    source: &ExportSource,
    services: &PrismServices,
    cancel: &CancellationToken,
) -> Result<PrismAnalysis> {
    analyze_prism_files(&read_source(root, source)?, services, cancel).await
}

/// A análise a partir dos arquivos já lidos por [`read_source`]: consulta as lojas e não volta
/// ao pack.
pub async fn analyze_prism_files(
    files: &BTreeMap<String, Vec<u8>>,
    services: &PrismServices,
    cancel: &CancellationToken,
) -> Result<PrismAnalysis> {
    let plan = PackPlan::read(files, false)?;
    let (blocked, key_missing) = match find_blocked(services, &plan, cancel).await {
        Ok(blocked) => (blocked, false),
        Err(error) if error.is_code(ExportErrorCode::PrismCurseforgeKeyMissing) => {
            (Vec::new(), true)
        }
        Err(error) => return Err(error),
    };
    let count = |f: fn(&RefSource) -> bool| plan.refs.iter().filter(|r| f(&r.source)).count();
    Ok(PrismAnalysis {
        version: plan.manifest.version.trim().to_owned(),
        minecraft: plan.game.minecraft.clone(),
        loader: plan
            .game
            .loader
            .as_ref()
            .map(|l| format!("{} {}", l.loader, l.version))
            .unwrap_or_default(),
        modrinth: count(|s| matches!(s, RefSource::Modrinth { .. })),
        curseforge: count(|s| matches!(s, RefSource::Curseforge { .. })),
        links: count(|s| matches!(s, RefSource::Link { .. })),
        overrides: plan.overrides.len(),
        untrusted: untrusted_count(&plan),
        curseforge_key_missing: key_missing,
        blocked: blocked.into_iter().map(|b| b.view).collect(),
        local_files: plan
            .third_party_locals()
            .into_iter()
            .map(|(path, bytes)| PrismLocalFile {
                path: path.to_owned(),
                bytes,
            })
            .collect(),
    })
}

/// Hashes e tamanho de um arquivo que o Prism vai baixar.
struct Resolved {
    sha1: String,
    sha512: String,
    size: u64,
}

/// Acha o arquivo no cache ou o baixa. O andamento em bytes não sai daqui: com vários downloads
/// juntos, quem chama conta os itens prontos.
async fn resolve(
    services: &PrismServices,
    item: &RefItem,
    cancel: &CancellationToken,
) -> Result<Resolved> {
    let from_cache = |cached: warden_instance::CachedFile| Resolved {
        sha1: cached.hashes.sha1,
        sha512: cached.hashes.sha512,
        size: cached.size,
    };
    if let Some(cached) = services
        .cache
        .find(&item.expected)
        .map_err(download_err(item))?
    {
        return Ok(from_cache(cached));
    }
    let (url, origin, headers) = match &item.source {
        RefSource::Modrinth { url } | RefSource::Link { url } => {
            let parsed = Url::parse(url).map_err(download_err(item))?;
            (parsed, FileOrigin::url(url), warden_http::HeaderMap::new())
        }
        RefSource::Curseforge { project, file } => {
            let url = curseforge_cdn_url(
                &cdn_base(services.cdn_download_base.as_ref())?,
                *file,
                &item.filename,
            )?;
            let headers = match &services.curseforge {
                Some(client) => client.download_headers(&url).map_err(download_err(item))?,
                None => warden_http::HeaderMap::new(),
            };
            (
                url,
                FileOrigin::curseforge(u64::from(*project), u64::from(*file)),
                headers,
            )
        }
    };
    let mut request = DownloadRequest::new(url, PathBuf::new());
    request.expected_hashes.push(item.expected.clone());
    request.headers = headers;
    let fetched = services
        .cache
        .download(&services.http, request, &origin, &NoProgress, Some(cancel))
        .await
        .map_err(|error| {
            if cancel.is_cancelled() {
                cancelled()
            } else {
                download_err(item)(error)
            }
        })?;
    Ok(from_cache(fetched.file))
}

fn download_err<E: Display>(item: &RefItem) -> impl Fn(E) -> Error + '_ {
    move |error| {
        Error::new(
            ExportErrorCode::PrismDownloadFailed,
            format!("{}: {error}", item.meta_path),
        )
        .with_param("name", item.name.clone())
    }
}

/// Endereço público da CDN da CurseForge de um arquivo (o que vai gravado no `.mrpack`).
pub fn curseforge_file_url(file_id: u32, filename: &str) -> Result<Url> {
    curseforge_cdn_url(&cdn_base(None)?, file_id, filename)
}

fn cdn_base(base: Option<&Url>) -> Result<Url> {
    match base {
        Some(base) => Ok(base.clone()),
        None => Url::parse(CURSEFORGE_CDN).map_err(|e| Error::internal(e.to_string())),
    }
}

/// Uma linha de `files[]` do `modrinth.index.json`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    path: String,
    hashes: IndexHashes,
    env: IndexEnv,
    downloads: Vec<String>,
    file_size: u64,
}

#[derive(Serialize)]
struct IndexHashes {
    sha1: String,
    sha512: String,
}

#[derive(Serialize)]
struct IndexEnv {
    client: &'static str,
    server: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct IndexJson<'a> {
    format_version: u8,
    game: &'static str,
    version_id: &'a str,
    name: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    summary: &'a str,
    files: Vec<IndexFile>,
    dependencies: BTreeMap<&'static str, &'a str>,
}

/// `env` pelo lado do metafile: só valores da especificação, nunca `unknown`.
fn env_for(side: &Side, optional: bool) -> IndexEnv {
    let used = if optional { "optional" } else { "required" };
    let (client, server) = match side {
        Side::Client => (used, "unsupported"),
        Side::Server => ("unsupported", used),
        Side::Unset | Side::Both | Side::Other(_) => (used, used),
    };
    IndexEnv { client, server }
}

/// Uma linha de `files[]` por mod, resource pack ou shader de referência, na ordem do pack. O que
/// falta no cache baixa até [`PARALLEL_DOWNLOADS`] por vez, na mesma tarefa: a primeira falha (a
/// do item que vem antes no pack) ou o cancelamento interrompe os outros downloads.
async fn build_entries(
    services: &PrismServices,
    plan: &PackPlan,
    swapped: &BTreeMap<usize, &SwapTarget>,
    progress: &dyn ProgressSink,
    cancel: &CancellationToken,
) -> Result<Vec<IndexFile>> {
    progress.stage(STAGE_RESOLVE, STAGE_RESOLVE_LABEL);
    let total = plan.refs.len() as u64;
    progress.progress(Progress::items(0, Some(total)));
    let done = &AtomicU64::new(0);
    let entries: Vec<_> = plan
        .refs
        .iter()
        .enumerate()
        .map(|(position, item)| async move {
            let target = swapped.get(&position).copied();
            let entry = index_file(services, item, target, cancel).await?;
            let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
            progress.progress(Progress::items(finished, Some(total)));
            Ok(entry)
        })
        .collect();
    stream::iter(entries)
        .buffered(PARALLEL_DOWNLOADS)
        .try_collect()
        .await
}

/// A linha de `files[]` de um item: do arquivo de `target` (mod trocado pelo Modrinth) ou do
/// próprio item, com os hashes do cache de downloads.
async fn index_file(
    services: &PrismServices,
    item: &RefItem,
    target: Option<&SwapTarget>,
    cancel: &CancellationToken,
) -> Result<IndexFile> {
    if cancel.is_cancelled() {
        return Err(cancelled());
    }
    let (path, download, resolved) = if let Some(target) = target {
        let folder = item.dest.rsplit_once('/').map_or("", |(dir, _)| dir);
        let path = if folder.is_empty() {
            target.filename.clone()
        } else {
            format!("{folder}/{}", target.filename)
        };
        (
            path,
            target.url.clone(),
            Resolved {
                sha1: target.sha1.clone(),
                sha512: target.sha512.clone(),
                size: target.size,
            },
        )
    } else {
        let resolved = resolve(services, item, cancel).await?;
        let download = match &item.source {
            RefSource::Modrinth { url } | RefSource::Link { url } => url.clone(),
            RefSource::Curseforge { file, .. } => {
                curseforge_cdn_url(&cdn_base(None)?, *file, &item.filename)?.into()
            }
        };
        (item.dest.clone(), download, resolved)
    };
    Ok(IndexFile {
        path,
        hashes: IndexHashes {
            sha1: resolved.sha1,
            sha512: resolved.sha512,
        },
        env: env_for(&item.side, item.optional),
        downloads: vec![download],
        file_size: resolved.size,
    })
}

/// Gera a instância pronta para o Prism em `destination` (arquivo novo, fora do pack), a partir
/// da cópia de staging do pack, do estado atual ou de uma versão salva.
///
/// Etapas: confere o destino; copia o pack e roda o `refresh` (como a exportação nativa); confere
/// a distribuição dos mods da CurseForge; resolve `sha1`, `sha512` e tamanho de cada arquivo pelo
/// cache de downloads (baixando o que faltar); monta o zip determinístico; valida o resultado e
/// só então grava o arquivo. Qualquer falha deixa o destino como estava.
///
/// É [`stage_prism`] (as duas primeiras) seguida de [`finish_prism`].
#[allow(clippy::too_many_arguments)] // Mesmo desenho de `export`: cada parâmetro é um serviço.
pub async fn export_prism(
    root: &Path,
    source: &ExportSource,
    destination: &Path,
    staging_parent: &Path,
    packwiz: &Packwiz,
    services: &PrismServices,
    options: &PrismOptions,
    progress: &dyn ProgressSink,
    cancel: &CancellationToken,
) -> Result<PrismResult> {
    let staged = stage_prism(root, source, destination, staging_parent, packwiz, cancel).await?;
    finish_prism(staged, services, options, progress, cancel).await
}

/// A cópia do pack pronta para virar a instância, com o destino já conferido. Apaga a pasta
/// temporária ao sair de escopo.
pub struct StagedPrism {
    copy: Staged,
    destination: PathBuf,
}

/// Confere o destino e copia o pack para `staging_parent`. Só disco: é a etapa que precisa da
/// trava do pack (ADR-0078).
pub async fn stage_prism(
    root: &Path,
    source: &ExportSource,
    destination: &Path,
    staging_parent: &Path,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<StagedPrism> {
    check_destination(root, destination, false)?;
    Ok(StagedPrism {
        copy: prepare_stage(root, source, staging_parent, packwiz, cancel).await?,
        destination: destination.to_path_buf(),
    })
}

/// Consulta as lojas, baixa o que falta no cache, monta o arquivo a partir da cópia, confere e
/// grava no destino. Não volta ao pack: mudá-lo nesse meio-tempo não muda o arquivo.
pub async fn finish_prism(
    staged: StagedPrism,
    services: &PrismServices,
    options: &PrismOptions,
    progress: &dyn ProgressSink,
    cancel: &CancellationToken,
) -> Result<PrismResult> {
    let StagedPrism { copy, destination } = staged;
    debug_assert!(
        copy.dir.path().is_dir(),
        "a cópia de staging vive até o fim"
    );
    let plan = PackPlan::read(&copy.files, true)?;

    let locals = plan.third_party_locals();
    if !locals.is_empty() && !options.confirm_local_files {
        return Err(Error::new(
            ExportErrorCode::PrismLocalNeedsConfirmation,
            "há arquivos de terceiros sem confirmação de licença",
        )
        .with_param("count", locals.len().to_string()));
    }

    let blocked = find_blocked(services, &plan, cancel).await?;
    let mut unresolved = Vec::new();
    let mut swapped: BTreeMap<usize, &SwapTarget> = BTreeMap::new();
    for entry in &blocked {
        match (&entry.target, options.swaps.contains(&entry.view.path)) {
            (Some(target), true) => {
                swapped.insert(entry.index, target);
            }
            _ => unresolved.push(entry.view.name.clone()),
        }
    }
    if !unresolved.is_empty() {
        return Err(Error::new(
            ExportErrorCode::PrismBlocked,
            format!("mods bloqueados para terceiros: {}", unresolved.join(", ")),
        )
        .with_param("count", unresolved.len().to_string())
        .with_param("mods", unresolved.join(", ")));
    }

    let mut files = build_entries(services, &plan, &swapped, progress, cancel).await?;
    files.sort_by(|a, b| a.path.cmp(&b.path));

    let loader = plan
        .game
        .loader
        .as_ref()
        .and_then(|l| mrpack_loader_key(&l.loader).map(|key| (key, l.version.as_str())));
    let mut dependencies = BTreeMap::from([("minecraft", plan.game.minecraft.as_str())]);
    if let Some((key, version)) = loader {
        dependencies.insert(key, version);
    }
    let index = IndexJson {
        format_version: 1,
        game: "minecraft",
        version_id: plan.manifest.version.trim(),
        name: plan.manifest.name.trim(),
        summary: plan.manifest.description.trim(),
        files,
        dependencies,
    };
    let mut json = serde_json::to_vec_pretty(&index).map_err(|e| Error::internal(e.to_string()))?;
    json.push(b'\n');
    let file_paths: BTreeSet<String> = index.files.iter().map(|f| f.path.clone()).collect();
    let override_paths: BTreeSet<String> = plan.overrides.keys().cloned().collect();
    off_async_threads(|| {
        let bytes = build_zip(&json, &plan.overrides, cancel)?;
        let checked = validate::validate(
            &bytes,
            &validate::Expect {
                minecraft: &plan.game.minecraft,
                loader,
                override_paths: &override_paths,
                file_paths: &file_paths,
            },
        )?;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        write_new(&destination, &bytes)?;
        Ok(PrismResult {
            path: destination.clone(),
            bytes: bytes.len() as u64,
            sha256: hex::encode(Sha256::digest(&bytes)),
            files: checked.files,
            overrides: checked.overrides,
            untrusted: checked.untrusted,
        })
    })
}

fn build_zip(
    index: &[u8],
    overrides: &BTreeMap<String, Vec<u8>>,
    cancel: &CancellationToken,
) -> Result<Vec<u8>> {
    let zip_err = |e: zip::result::ZipError| Error::internal(e.to_string());
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    zip.start_file("modrinth.index.json", options)
        .map_err(zip_err)?;
    zip.write_all(index)
        .map_err(|e| Error::internal(e.to_string()))?;
    for (path, bytes) in overrides {
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        zip.start_file(
            format!("overrides/{path}"),
            options.compression_method(compression_for(path)),
        )
        .map_err(zip_err)?;
        zip.write_all(bytes)
            .map_err(|e| Error::internal(e.to_string()))?;
    }
    Ok(zip.finish().map_err(zip_err)?.into_inner())
}

/// Grava só em um arquivo novo: se o destino apareceu no meio do caminho, não sobrescreve.
fn write_new(destination: &Path, bytes: &[u8]) -> Result<()> {
    let mut output = new_output(destination)?;
    output
        .write_all(bytes)
        .map_err(|e| Error::internal(e.to_string()))?;
    persist_new(output, destination)
}

/// Temporário ao lado do destino, para [`persist_new`]. Some sozinho se a geração parar antes.
/// Também usado pelo pacote para servidor.
pub(crate) fn new_output(destination: &Path) -> Result<NamedTempFile> {
    let parent = destination
        .parent()
        .ok_or_else(|| Error::internal("destino sem pasta pai"))?;
    tempfile::Builder::new()
        .prefix(".warden-export-")
        .tempfile_in(parent)
        .map_err(|e| Error::internal(e.to_string()))
}

/// Dá ao temporário pronto o nome do destino, sem sobrescrever. O antivírus costuma abrir o
/// arquivo recém-gravado por instantes: a recusa passageira do Windows é tentada de novo, com
/// a política da ARCHITECTURE §15, e não descarta o arquivo pronto.
pub(crate) fn persist_new(output: NamedTempFile, destination: &Path) -> Result<()> {
    output
        .as_file()
        .sync_all()
        .map_err(|e| Error::internal(e.to_string()))?;
    let mut pending = Some(output);
    retry_on_sharing_error(|| {
        let output = pending
            .take()
            .ok_or_else(|| std::io::Error::other("o temporário já foi gravado"))?;
        match output.persist_noclobber(destination) {
            Ok(_) => Ok(()),
            Err(failed) => {
                pending = Some(failed.file);
                Err(failed.error)
            }
        }
    })
    .map_err(|error| persist_error(&error))
}

fn persist_error(error: &std::io::Error) -> Error {
    if error.kind() == std::io::ErrorKind::AlreadyExists {
        Error::new(
            ExportErrorCode::DestinationNotEmpty,
            format!("o destino já existe: {error}"),
        )
    } else {
        Error::internal(format!("não deu para gravar o arquivo no destino: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Condvar, Mutex};
    use std::time::Duration;

    use sha1::Sha1;
    use warden_http::HttpConfig;
    use warden_packwiz::{CurseForgeFile, Metafile, PACK_FILE, PackManifest};

    use super::*;

    fn leftovers(dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect()
    }

    /// export-5: a recusa do sistema (antivírus, permissão) não é "o destino já existe".
    #[test]
    fn so_o_destino_existente_vira_destino_ocupado() {
        use std::io::{Error as IoError, ErrorKind};
        let occupied = persist_error(&IoError::from(ErrorKind::AlreadyExists));
        assert!(occupied.is_code(ExportErrorCode::DestinationNotEmpty));
        let denied = persist_error(&IoError::from(ErrorKind::PermissionDenied));
        assert!(
            !denied.is_code(ExportErrorCode::DestinationNotEmpty),
            "{denied}"
        );
    }

    #[test]
    fn falha_ao_gravar_mostra_o_erro_do_sistema_e_nao_deixa_temporario() {
        let dir = tempfile::tempdir().unwrap();
        // O temporário é criado; só o nome final, comprido demais, é recusado.
        let error = write_new(&dir.path().join("a".repeat(300)), b"pronto").unwrap_err();
        assert!(
            !error.is_code(ExportErrorCode::DestinationNotEmpty),
            "{error}"
        );
        assert_eq!(leftovers(dir.path()), Vec::<PathBuf>::new());
    }

    #[test]
    fn destino_que_apareceu_no_meio_fica_como_estava() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("pack.mrpack");
        std::fs::write(&destination, b"de outra pessoa").unwrap();
        let error = write_new(&destination, b"pronto").unwrap_err();
        assert!(error.is_code(ExportErrorCode::DestinationNotEmpty));
        assert_eq!(std::fs::read(&destination).unwrap(), b"de outra pessoa");
        assert_eq!(leftovers(dir.path()), [destination]);
    }

    /// O antivírus que segura o arquivo recém-gravado, sem `FILE_SHARE_DELETE`, e solta em 200 ms.
    #[cfg(windows)]
    #[test]
    fn windows_gravacao_espera_o_antivirus_soltar_o_temporario() {
        use std::os::windows::fs::OpenOptionsExt as _;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("pack.mrpack");
        let mut output = new_output(&destination).unwrap();
        output.write_all(b"pronto").unwrap();
        let antivirus = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(output.path())
            .unwrap();
        let holder = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(antivirus);
        });
        persist_new(output, &destination).unwrap();
        holder.join().unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"pronto");
        assert_eq!(leftovers(dir.path()), [destination]);
    }

    /// export-4: regiões e jars já vêm comprimidos.
    #[test]
    fn overrides_ja_comprimidos_entram_sem_deflate() {
        let overrides = BTreeMap::from([
            ("config/a.toml".to_owned(), b"a = 1".to_vec()),
            ("config/r.0.0.mca".to_owned(), b"regiao".to_vec()),
            ("mods/local.jar".to_owned(), b"jar".to_vec()),
        ]);
        let bytes = build_zip(b"{}", &overrides, &CancellationToken::new()).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        for (path, method) in [
            ("modrinth.index.json", zip::CompressionMethod::Deflated),
            ("overrides/config/a.toml", zip::CompressionMethod::Deflated),
            ("overrides/config/r.0.0.mca", zip::CompressionMethod::Stored),
            ("overrides/mods/local.jar", zip::CompressionMethod::Stored),
        ] {
            assert_eq!(zip.by_name(path).unwrap().compression(), method, "{path}");
        }
    }

    #[test]
    fn cancelar_para_a_montagem_do_zip() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let overrides = BTreeMap::from([("config/a.toml".to_owned(), b"a = 1".to_vec())]);
        let error = build_zip(b"{}", &overrides, &cancel).unwrap_err();
        assert_eq!(error.to_string(), cancelled().to_string());
    }

    /// Quantos mods os testes de download têm.
    const MODS: u32 = 12;
    /// Limite para as requisições chegarem juntas; só é gasto inteiro quando o teste falha.
    const GATHER: Duration = Duration::from_secs(30);

    fn jar(number: u32) -> Vec<u8> {
        format!("JAR-{number}").into_bytes()
    }

    #[derive(Default)]
    struct Traffic {
        in_flight: usize,
        most: usize,
        received: usize,
        answered: usize,
        open: bool,
    }

    /// O que a CDN faz quando [`PARALLEL_DOWNLOADS`] requisições estão esperando resposta.
    #[derive(Clone)]
    enum WhenFull {
        Answer,
        Cancel(CancellationToken),
    }

    /// CDN simulada que segura as respostas até [`PARALLEL_DOWNLOADS`] requisições chegarem.
    struct Cdn {
        url: Url,
        traffic: Arc<(Mutex<Traffic>, Condvar)>,
    }

    impl Cdn {
        /// `missing`: os mods que respondem 404. O primeiro deles é o último a ser respondido
        /// entre os que chegaram juntos.
        fn start(when_full: &WhenFull, missing: &'static [u32]) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let traffic = Arc::<(Mutex<Traffic>, Condvar)>::default();
            let (shared, when_full) = (Arc::clone(&traffic), when_full.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let (shared, when_full) = (Arc::clone(&shared), when_full.clone());
                    std::thread::spawn(move || {
                        serve(stream.unwrap(), &shared, &when_full, missing);
                    });
                }
            });
            Self {
                url: Url::parse(&url).unwrap(),
                traffic,
            }
        }
    }

    fn serve(
        mut stream: TcpStream,
        (traffic, changed): &(Mutex<Traffic>, Condvar),
        when_full: &WhenFull,
        missing: &[u32],
    ) {
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            if stream.read(&mut byte).unwrap() == 0 {
                return;
            }
            request.push(byte[0]);
        }
        let request = String::from_utf8(request).unwrap();
        let number: u32 = request
            .split_once("/mod-")
            .and_then(|(_, rest)| rest.split_once(".jar"))
            .unwrap()
            .0
            .parse()
            .unwrap();

        let mut now = traffic.lock().unwrap();
        now.in_flight += 1;
        now.received += 1;
        now.most = now.most.max(now.in_flight);
        if now.in_flight == PARALLEL_DOWNLOADS {
            match when_full {
                WhenFull::Answer => now.open = true,
                WhenFull::Cancel(cancel) => cancel.cancel(),
            }
            changed.notify_all();
        }
        now = changed
            .wait_timeout_while(now, GATHER, |now| !now.open)
            .unwrap()
            .0;
        // Uma espera que venceu solta as outras: o teste falha pela contagem, sem demorar mais.
        now.open = true;
        changed.notify_all();
        if missing.first() == Some(&number) {
            now = changed
                .wait_timeout_while(now, GATHER, |now| now.answered + 1 < PARALLEL_DOWNLOADS)
                .unwrap()
                .0;
        }
        now.in_flight -= 1;
        drop(now);

        let (status, body) = if missing.contains(&number) {
            ("404 Not Found", Vec::new())
        } else {
            ("200 OK", jar(number))
        };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        // Quem pediu pode ter desistido (cancelamento).
        let _ = stream.write_all(&[head.as_bytes(), &body].concat());
        traffic.lock().unwrap().answered += 1;
        changed.notify_all();
    }

    /// Só o andamento contado em itens; o de bytes de um download não pode aparecer.
    #[derive(Default)]
    struct Steps(Mutex<Vec<Progress>>);

    impl ProgressSink for Steps {
        fn stage(&self, _stage: &str, _label_key: &str) {}

        fn progress(&self, progress: Progress) {
            self.0.lock().unwrap().push(progress);
        }
    }

    /// Um pack com [`MODS`] mods da CurseForge fora do cache, resolvidos com `cdn`.
    async fn entries(
        cdn: &Cdn,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<Vec<IndexFile>> {
        let temp = tempfile::tempdir().unwrap();
        let manifest = PackManifest::new("Teste", "1.21.1").to_toml_string();
        let mut files = BTreeMap::from([(PACK_FILE.to_owned(), manifest.into_bytes())]);
        for number in 1..=MODS {
            let meta = Metafile::curseforge(
                &CurseForgeFile {
                    name: format!("Mod {number}"),
                    project_id: number,
                    file_id: number,
                    filename: format!("mod-{number}.jar"),
                    hash_format: HashFormat::Sha1,
                    hash: hex::encode(Sha1::digest(jar(number))),
                },
                Side::Both,
            );
            files.insert(
                format!("mods/{number:02}.pw.toml"),
                meta.to_toml_string().into_bytes(),
            );
        }
        let plan = PackPlan::read(&files, false).unwrap();
        let http = HttpClient::new(HttpConfig::for_version("1")).unwrap();
        let modrinth = ModrinthClient::with_base_url(http.clone(), cdn.url.as_str(), None).unwrap();
        let cache = Arc::new(DownloadCache::open(&temp.path().join("downloads")).unwrap());
        let mut services = PrismServices::new(http, None, modrinth, cache);
        services.cdn_download_base = Some(cdn.url.clone());
        build_entries(&services, &plan, &BTreeMap::new(), progress, cancel).await
    }

    /// export-7: os mods que faltam baixam juntos, como no Testar, e saem na ordem do pack.
    #[tokio::test]
    async fn mods_fora_do_cache_baixam_ao_mesmo_tempo_e_na_ordem() {
        let cdn = Cdn::start(&WhenFull::Answer, &[]);
        let steps = Steps::default();
        let files = entries(&cdn, &steps, &CancellationToken::new())
            .await
            .unwrap();

        let most = cdn.traffic.0.lock().unwrap().most;
        assert_eq!(most, PARALLEL_DOWNLOADS, "requisições ao mesmo tempo");
        let found: Vec<_> = files
            .iter()
            .map(|f| (f.path.clone(), f.hashes.sha1.clone()))
            .collect();
        let expected: Vec<_> = (1..=MODS)
            .map(|n| {
                (
                    format!("mods/mod-{n}.jar"),
                    hex::encode(Sha1::digest(jar(n))),
                )
            })
            .collect();
        assert_eq!(found, expected);
        let total = Some(u64::from(MODS));
        let counted: Vec<_> = (0..=u64::from(MODS))
            .map(|done| Progress::items(done, total))
            .collect();
        assert_eq!(*steps.0.lock().unwrap(), counted);
    }

    #[tokio::test]
    async fn com_varias_falhas_o_erro_e_o_do_primeiro_mod() {
        let cdn = Cdn::start(&WhenFull::Answer, &[3, 5]);
        let error = entries(&cdn, &NoProgress, &CancellationToken::new())
            .await
            .err()
            .unwrap();
        assert!(error.is_code(ExportErrorCode::PrismDownloadFailed));
        assert!(error.to_string().contains("mods/03.pw.toml"), "{error}");
    }

    #[tokio::test]
    async fn cancelar_interrompe_os_downloads_e_nao_comeca_outros() {
        let cancel = CancellationToken::new();
        let cdn = Cdn::start(&WhenFull::Cancel(cancel.clone()), &[]);
        let error = entries(&cdn, &NoProgress, &cancel).await.err().unwrap();
        assert_eq!(error.to_string(), cancelled().to_string());
        assert_eq!(cdn.traffic.0.lock().unwrap().received, PARALLEL_DOWNLOADS);
    }
}
