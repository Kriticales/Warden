//! Exportação nativa: a mesma lista do índice alimenta prévia, pasta e zip.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio::runtime::{Handle, RuntimeFlavor};
use warden_core::{CancellationToken, resolve_inside};
use warden_packwiz::hash::hash_bytes;
use warden_packwiz::{
    HashFormat, PACK_FILE, PACKWIZIGNORE_FILE, PackIndex, PackManifest, appended_lines,
    check_relative_path, ignore_text, line_ending, read_ignore_file,
};
use warden_packwiz_cli::{Packwiz, RunContext, snapshot};
use warden_project::hygiene::{self, HygieneCause, HygieneFinding};
use warden_project::transaction::PackTransaction;
use warden_versioning::{PackRepo, Snapshot};
use zip::write::SimpleFileOptions;

use crate::{Error, ExportErrorCode, Result};

/// Origem da exportação. Uma versão salva nunca lê a árvore de trabalho.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExportSource {
    /// Estado atual do pack.
    Current,
    /// Tag `v<version>` validada por `warden-versioning`.
    Saved {
        /// Número `SemVer` sem o prefixo `v`.
        version: String,
    },
}

/// Saída nativa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    /// Diretório com a árvore do pack.
    Folder,
    /// Arquivo ZIP com a mesma árvore.
    Zip,
}

/// Motivo de um alerta da prévia; a interface escolhe o texto exibido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExportAlert {
    /// Arquivo distribuído com mais de 20 MiB.
    LargeFile,
    /// `options.txt` sem `preserve` pode sobrescrever as preferências do jogador.
    OptionsOverridesPreferences,
    /// Arquivo distribuído diretamente na raiz do pack.
    LooseRootFile,
    /// Motivo identificado pela varredura de higiene do pack.
    Hygiene {
        /// Causa original da higiene.
        cause: HygieneCause,
    },
}

/// Um arquivo distribuído, em ordem de caminho.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PreviewFile {
    /// Caminho relativo, com `/`.
    pub path: String,
    /// Bytes reais da origem.
    #[specta(type = specta_typescript::Number)]
    pub bytes: u64,
    /// Referência `.pw.toml`, sem o jar do mod.
    pub reference: bool,
    /// Arquivo distribuído em bytes, sem ser referência nem controle.
    pub local: bool,
    /// Arquivo de `config/` ou `defaultconfigs/`.
    pub config: bool,
    /// Alertas deste arquivo.
    pub alerts: Vec<ExportAlert>,
}

/// Contagem e tamanho por pasta, incluindo a raiz (`.`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PreviewFolder {
    /// Caminho relativo da pasta.
    pub path: String,
    /// Arquivos nesta pasta e nas subpastas.
    #[specta(type = specta_typescript::Number)]
    pub files: usize,
    /// Soma dos tamanhos nesta pasta e nas subpastas.
    #[specta(type = specta_typescript::Number)]
    pub bytes: u64,
}

/// Avisos anteriores à exportação.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Preflight {
    /// Arquivos suspeitos encontrados na pasta, inclusive fora do índice.
    pub hygiene: Vec<HygieneFinding>,
    /// O estado atual diverge da última versão salva.
    pub unsaved_changes: bool,
    /// A contagem de erros de diagnóstico fica ausente até a API de D-01 existir.
    pub diagnostic_errors: Option<u32>,
}

/// Prévia dos mesmos arquivos que a exportação vai considerar.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportPreview {
    /// Arquivos exatos da saída (inclusive manifesto e índice).
    pub files: Vec<PreviewFile>,
    /// Pastas da árvore, com seus totais.
    pub folders: Vec<PreviewFolder>,
    /// Total de bytes dos arquivos da lista.
    #[specta(type = specta_typescript::Number)]
    pub bytes: u64,
    /// Número de referências a mods/resource packs/shaders.
    #[specta(type = specta_typescript::Number)]
    pub references: usize,
    /// Conferências e avisos.
    pub preflight: Preflight,
}

/// Resultado persistido.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    /// Pasta ou arquivo escolhido no diálogo nativo.
    pub path: PathBuf,
    /// Arquivos distribuídos, em ordem.
    pub files: Vec<String>,
    /// Bytes da saída final (zip comprimido ou soma dos arquivos).
    #[specta(type = specta_typescript::Number)]
    pub bytes: u64,
}

pub(crate) enum SourceReader {
    Current(PathBuf),
    Saved { repo: PackRepo, snapshot: Snapshot },
}

impl SourceReader {
    pub(crate) fn open(root: &Path, source: &ExportSource) -> Result<Self> {
        match source {
            ExportSource::Current => Ok(Self::Current(root.to_path_buf())),
            ExportSource::Saved { version } => {
                let repo = PackRepo::open(root).map_err(err)?;
                let snapshot = Snapshot::Version(version.clone());
                repo.files_at(&snapshot).map_err(err)?;
                Ok(Self::Saved { repo, snapshot })
            }
        }
    }

    pub(crate) fn read(&self, relative: &str) -> Result<Vec<u8>> {
        self.find(relative)?
            .ok_or_else(|| Error::internal(format!("arquivo ausente: {relative}")))
    }

    /// Como [`Self::read`]; `None` se o arquivo não existe na origem.
    fn find(&self, relative: &str) -> Result<Option<Vec<u8>>> {
        check_relative_path(relative).map_err(err)?;
        match self {
            Self::Current(root) => match regular_file(root, relative)? {
                Some((path, _)) => if_present(fs::read(path), relative),
                None => Ok(None),
            },
            Self::Saved { repo, snapshot } => repo.read_file_at(snapshot, relative).map_err(err),
        }
    }

    /// Tamanho do arquivo, com as mesmas recusas de [`Self::find`]. Na pasta do pack, não abre o
    /// arquivo; na versão salva, lê e solta o conteúdo.
    fn size(&self, relative: &str) -> Result<Option<u64>> {
        match self {
            Self::Current(root) => {
                check_relative_path(relative).map_err(err)?;
                Ok(regular_file(root, relative)?.map(|(_, metadata)| metadata.len()))
            }
            Self::Saved { .. } => self
                .find(relative)?
                .map(|bytes| u64::try_from(bytes.len()).map_err(err))
                .transpose(),
        }
    }

    /// Recusa do arquivo do índice que não existe na origem. Na pasta do pack, ele foi apagado
    /// fora do Warden, e a pessoa resolve; numa versão salva, não deveria acontecer.
    fn missing_from_index(&self, relative: &str) -> Error {
        match self {
            Self::Current(_) => Error::new(
                ExportErrorCode::PackOutOfDate,
                format!("arquivo do índice ausente na pasta: {relative}"),
            )
            .with_param("file", relative),
            Self::Saved { .. } => Error::internal(format!("arquivo ausente na versão: {relative}")),
        }
    }
}

/// O caminho completo e os metadados de um arquivo comum da pasta do pack; `None` se ele não
/// existe. Link simbólico no caminho é recusado.
fn regular_file(root: &Path, relative: &str) -> Result<Option<(PathBuf, fs::Metadata)>> {
    // Antes do `resolve_inside`, que já recusa o link quebrado ou que sai do pack, mas sem dizer
    // que é um link.
    let mut component = String::with_capacity(relative.len());
    for segment in relative.split('/') {
        if !component.is_empty() {
            component.push('/');
        }
        component.push_str(segment);
        let metadata = if_present(fs::symlink_metadata(root.join(&component)), &component)?;
        match metadata {
            Some(metadata) if metadata.file_type().is_symlink() => {
                return Err(link_in_pack(&component));
            }
            Some(_) => {}
            None => return Ok(None),
        }
    }
    let path = resolve_inside(root, relative).map_err(err)?;
    let Some(metadata) = if_present(fs::symlink_metadata(&path), relative)? else {
        return Ok(None);
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(Error::internal(format!(
            "arquivo não é regular: {relative}"
        )));
    }
    Ok(Some((path, metadata)))
}

/// O resultado de uma leitura do disco, com `None` no lugar de "não existe" (inclusive quando uma
/// pasta do caminho virou arquivo) e com o caminho nos outros erros.
fn if_present<T>(read: io::Result<T>, relative: &str) -> Result<Option<T>> {
    match read {
        Ok(value) => Ok(Some(value)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(Error::internal(format!("ler {relative}: {error}"))),
    }
}

/// Recusa do link simbólico (ou junção) em `path`, relativo ao pack.
pub(crate) fn link_in_pack(path: &str) -> Error {
    Error::new(
        ExportErrorCode::LinkInPack,
        format!("link simbólico ou junção no pack: {path}"),
    )
    .with_param("path", path)
}

pub(crate) fn err(error: impl std::fmt::Display) -> Error {
    Error::internal(error.to_string())
}

/// O `pack.toml` e o `index.toml` da origem, com o índice já interpretado.
struct Control {
    manifest: Vec<u8>,
    index: Vec<u8>,
    parsed: PackIndex,
}

fn read_control(reader: &SourceReader) -> Result<Control> {
    let manifest_bytes = reader.read(PACK_FILE)?;
    let manifest = PackManifest::parse(std::str::from_utf8(&manifest_bytes).map_err(err)?)
        .map_err(err)?
        .value;
    // A tela e o contrato de publicação usam os dois nomes canônicos.
    if manifest.index.file != "index.toml" {
        return Err(Error::internal("o índice do pack precisa ser index.toml"));
    }
    let index_bytes = reader.read("index.toml")?;
    let parsed = PackIndex::parse(std::str::from_utf8(&index_bytes).map_err(err)?)
        .map_err(err)?
        .value;
    Ok(Control {
        manifest: manifest_bytes,
        index: index_bytes,
        parsed,
    })
}

/// O que `get` lê de cada arquivo do índice, por caminho, depois de conferir os caminhos.
fn read_entries<T>(
    reader: &SourceReader,
    index: &PackIndex,
    get: impl Fn(&str) -> Result<Option<T>>,
) -> Result<BTreeMap<String, T>> {
    let mut entries = BTreeMap::new();
    for entry in index.normalized_entries() {
        check_index_path(&entry.file)?;
        let value = get(&entry.file)?.ok_or_else(|| reader.missing_from_index(&entry.file))?;
        entries.insert(entry.file, value);
    }
    Ok(entries)
}

/// Recusa caminho que não pode estar no índice de um pack exportado.
fn check_index_path(file: &str) -> Result<()> {
    check_relative_path(file).map_err(err)?;
    if file.contains('\\') {
        return Err(Error::internal(format!(
            "separador inválido no índice: {file}"
        )));
    }
    if file == "CHANGELOG.md"
        || file == ".warden"
        || file.starts_with(".warden/")
        || file == ".git"
        || file.starts_with(".git/")
    {
        return Err(Error::internal(format!(
            "arquivo privado no índice: {file}"
        )));
    }
    if is_control(file) {
        return Err(Error::internal(format!(
            "arquivo de controle repetido no índice: {file}"
        )));
    }
    Ok(())
}

pub(crate) fn indexed_files(reader: &SourceReader) -> Result<BTreeMap<String, Vec<u8>>> {
    let control = read_control(reader)?;
    let mut files = read_entries(reader, &control.parsed, |path| reader.find(path))?;
    files.insert(PACK_FILE.to_owned(), control.manifest);
    files.insert("index.toml".to_owned(), control.index);
    Ok(files)
}

/// Os mesmos arquivos de [`indexed_files`], com as mesmas recusas, só com o tamanho de cada um;
/// junto, o índice.
fn indexed_sizes(reader: &SourceReader) -> Result<(PackIndex, BTreeMap<String, u64>)> {
    let control = read_control(reader)?;
    let mut sizes = read_entries(reader, &control.parsed, |path| reader.size(path))?;
    for (path, bytes) in [(PACK_FILE, control.manifest), ("index.toml", control.index)] {
        sizes.insert(path.to_owned(), u64::try_from(bytes.len()).map_err(err)?);
    }
    Ok((control.parsed, sizes))
}

/// Os arquivos do pack que uma exportação leva (`pack.toml`, `index.toml` e os do índice), por
/// caminho relativo e já lidos: quem analisa a partir daqui não volta ao pack.
pub fn read_source(root: &Path, source: &ExportSource) -> Result<BTreeMap<String, Vec<u8>>> {
    indexed_files(&SourceReader::open(root, source)?)
}

/// Lê a prévia sem escrever no pack nem no cache.
pub fn preview(root: &Path, source: &ExportSource) -> Result<ExportPreview> {
    let reader = SourceReader::open(root, source)?;
    let (index, files) = indexed_sizes(&reader)?;
    let (hygiene, unsaved_changes) = match source {
        ExportSource::Current => {
            let hygiene = hygiene::scan(root).map_err(err)?;
            // A mesma conta do cabeçalho do pack ("N alterações"): desde a última versão
            // salva, não desde o último ponto de segurança.
            let unsaved = PackRepo::open(root)
                .and_then(|repo| repo.files_changed_since_last_version())
                .map_or(true, |changes| !changes.is_empty());
            (hygiene, unsaved)
        }
        ExportSource::Saved { .. } => (Vec::new(), false),
    };
    let mut total = 0_u64;
    let mut references = 0;
    let mut rows = Vec::with_capacity(files.len());
    let mut folders = BTreeMap::<String, (usize, u64)>::new();
    for (path, &bytes) in &files {
        total = total.saturating_add(bytes);
        let reference = path.ends_with(".pw.toml");
        let local = !reference && !matches!(path.as_str(), PACK_FILE | "index.toml");
        references += usize::from(reference);
        let config = path.starts_with("config/") || path.starts_with("defaultconfigs/");
        let mut alerts = Vec::new();
        if bytes > 20 * 1024 * 1024 {
            alerts.push(ExportAlert::LargeFile);
        }
        if path == "options.txt" && !index.entry(path).is_some_and(|entry| entry.preserve) {
            alerts.push(ExportAlert::OptionsOverridesPreferences);
        }
        if !matches!(path.as_str(), PACK_FILE | "index.toml") && !path.contains('/') {
            alerts.push(ExportAlert::LooseRootFile);
        }
        for finding in &hygiene {
            if finding.path == *path
                || (finding.is_dir && path.starts_with(&format!("{}/", finding.path)))
            {
                alerts.extend(
                    finding
                        .reasons
                        .iter()
                        .cloned()
                        .map(|cause| ExportAlert::Hygiene { cause }),
                );
            }
        }
        let root_total = folders.entry(".".into()).or_default();
        root_total.0 += 1;
        root_total.1 = root_total.1.saturating_add(bytes);
        let mut folder = String::new();
        for segment in path
            .split('/')
            .take(path.split('/').count().saturating_sub(1))
        {
            if !folder.is_empty() {
                folder.push('/');
            }
            folder.push_str(segment);
            let sum = folders.entry(folder.clone()).or_default();
            sum.0 += 1;
            sum.1 = sum.1.saturating_add(bytes);
        }
        rows.push(PreviewFile {
            path: path.clone(),
            bytes,
            reference,
            local,
            config,
            alerts,
        });
    }
    Ok(ExportPreview {
        files: rows,
        folders: folders
            .into_iter()
            .map(|(path, (files, bytes))| PreviewFolder { path, files, bytes })
            .collect(),
        bytes: total,
        references,
        preflight: Preflight {
            hygiene,
            unsaved_changes,
            diagnostic_errors: None,
        },
    })
}

/// Exclui um arquivo indexado do pack: grava a regra e atualiza o índice transacionalmente.
pub async fn exclude_from_pack(
    root: &Path,
    relative: &str,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<()> {
    check_relative_path(relative).map_err(err)?;
    if relative.contains(['[', ']']) {
        return Err(Error::new(
            ExportErrorCode::ExcludeNeedsManualRule,
            "nome com colchetes exige exclusão manual no .packwizignore",
        ));
    }
    if matches!(relative, PACK_FILE | "index.toml") {
        return Err(Error::internal(
            "não é possível excluir pack.toml ou index.toml",
        ));
    }
    let reader = SourceReader::open(root, &ExportSource::Current)?;
    let (_, files) = indexed_sizes(&reader)?;
    let is_file = files.contains_key(relative);
    let is_folder = files
        .keys()
        .any(|path| path.starts_with(&format!("{relative}/")));
    if !is_file && !is_folder {
        return Err(Error::internal(format!(
            "caminho fora do índice: {relative}"
        )));
    }
    // A regra vai no fim dos bytes originais: o arquivo pode não estar em UTF-8.
    let mut ignore = read_ignore_file(&root.join(PACKWIZIGNORE_FILE))
        .map_err(err)?
        .unwrap_or_default();
    let rule = if is_folder {
        format!("/{relative}/")
    } else {
        format!("/{relative}")
    };
    let added = {
        let text = ignore_text(PACKWIZIGNORE_FILE, &ignore).map_err(err)?;
        appended_lines(&text, &[&rule], line_ending(&text))
    };
    ignore.extend_from_slice(added.as_bytes());
    let mut tx = PackTransaction::new(root.to_path_buf());
    tx.write(PACKWIZIGNORE_FILE, ignore)
        .map_err(Error::from_project)?;
    tx.commit(packwiz, cancel)
        .await
        .map_err(Error::from_project)?;
    Ok(())
}

/// Cópia limpa do pack (só `pack.toml`, `index.toml` e os arquivos do índice) já conferida
/// com o `packwiz refresh`: a base da exportação nativa e dos formatos de outros launchers.
pub(crate) struct Staged {
    /// Pasta temporária da cópia; apagada ao sair de escopo.
    pub(crate) dir: tempfile::TempDir,
    /// Os arquivos da cópia depois do refresh, por caminho relativo.
    pub(crate) files: BTreeMap<String, Vec<u8>>,
}

/// Roda uma etapa de disco sem ocupar uma thread do Tokio: no runtime de várias threads (o do
/// app), as outras tarefas passam para outra thread enquanto ela roda. A etapa continua dentro
/// da mesma tarefa, ao contrário de `spawn_blocking`: a espera não pode ser abandonada com ela
/// no meio, e a trava do pack que quem chama segura só é solta depois do fim.
pub(crate) fn off_async_threads<T>(work: impl FnOnce() -> T) -> T {
    match Handle::try_current().map(|handle| handle.runtime_flavor()) {
        // No runtime de uma thread só não há para onde passar as outras tarefas.
        Ok(RuntimeFlavor::MultiThread) => tokio::task::block_in_place(work),
        _ => work(),
    }
}

/// Monta a cópia de staging, roda `refresh --build` nela e confere que o pack já estava em dia
/// (ARCHITECTURE §12, passos 2 e 3).
pub(crate) async fn prepare_stage(
    root: &Path,
    source: &ExportSource,
    staging_parent: &Path,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<Staged> {
    let (stage, original) = off_async_threads(|| -> Result<_> {
        fs::create_dir_all(staging_parent).map_err(err)?;
        let stage = tempfile::Builder::new()
            .prefix("export-")
            .tempdir_in(staging_parent)
            .map_err(err)?;
        let reader = SourceReader::open(root, source)?;
        let mut original = Original::default();
        for (path, bytes) in indexed_files(&reader)? {
            if cancel.is_cancelled() {
                return Err(Error::internal("exportação cancelada"));
            }
            let target = resolve_inside(stage.path(), &path).map_err(err)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(err)?;
            }
            fs::write(target, &bytes).map_err(err)?;
            original.add(path, bytes);
        }
        Ok((stage, original))
    })?;
    packwiz
        .refresh(stage.path(), true, RunContext::new(cancel))
        .await
        .map_err(err)?;
    let (refreshed, before) = off_async_threads(|| -> Result<_> {
        let refreshed = indexed_files(&SourceReader::Current(stage.path().to_path_buf()))?;
        verify_refresh(&original, &refreshed)?;
        let before = snapshot(stage.path(), |_| true).map_err(err)?;
        Ok((refreshed, before))
    })?;
    packwiz
        // Com `--build` de novo: sem ele, um pack com `no-internal-hashes` perderia os hashes que
        // a primeira passada preencheu.
        .refresh(stage.path(), true, RunContext::new(cancel))
        .await
        .map_err(err)?;
    let after = off_async_threads(|| snapshot(stage.path(), |_| true)).map_err(err)?;
    if before != after {
        return Err(Error::internal(
            "a saída não é estável após packwiz refresh",
        ));
    }
    if cancel.is_cancelled() {
        return Err(Error::internal("exportação cancelada"));
    }
    Ok(Staged {
        dir: stage,
        files: refreshed,
    })
}

/// O que a conferência do refresh precisa saber do pack antes dele. Guardar os bytes de tudo
/// seria uma segunda cópia do pack na memória.
#[derive(Default)]
struct Original {
    /// `pack.toml` e `index.toml`, comparados pelo conteúdo interpretado.
    control: BTreeMap<String, Vec<u8>>,
    /// SHA-256 dos outros arquivos, por caminho relativo.
    hashes: BTreeMap<String, String>,
}

impl Original {
    fn add(&mut self, path: String, bytes: Vec<u8>) {
        if is_control(&path) {
            self.control.insert(path, bytes);
        } else {
            let hash = hash_bytes(HashFormat::Sha256, &bytes);
            self.hashes.insert(path, hash);
        }
    }
}

/// `pack.toml` ou `index.toml`.
fn is_control(path: &str) -> bool {
    matches!(path, PACK_FILE | "index.toml")
}

/// O destino precisa ser novo (ou, para pasta, uma pasta vazia), não ser link simbólico e ficar
/// fora da pasta do pack.
pub(crate) fn check_destination(
    root: &Path,
    destination: &Path,
    folder_allowed: bool,
) -> Result<()> {
    if destination.exists()
        && fs::symlink_metadata(destination)
            .map_err(err)?
            .file_type()
            .is_symlink()
    {
        return Err(Error::new(
            ExportErrorCode::DestinationNotEmpty,
            "o destino não pode ser um link simbólico",
        ));
    }
    if destination.exists()
        && (!folder_allowed
            || !destination.is_dir()
            || fs::read_dir(destination).map_err(err)?.next().is_some())
    {
        return Err(Error::new(
            ExportErrorCode::DestinationNotEmpty,
            format!("o destino já existe: {}", destination.display()),
        ));
    }
    let root_real = root.canonicalize().map_err(err)?;
    let parent_real = destination
        .parent()
        .ok_or_else(|| Error::internal("destino sem pasta pai"))?
        .canonicalize()
        .map_err(err)?;
    if parent_real.starts_with(root_real) {
        return Err(Error::new(
            ExportErrorCode::DestinationInsidePack,
            "o destino precisa ficar fora da pasta do pack",
        ));
    }
    Ok(())
}

/// Gera pasta ou zip determinístico. `destination` deve estar vazio/inexistente.
pub async fn export(
    root: &Path,
    source: &ExportSource,
    format: ExportFormat,
    destination: &Path,
    staging_parent: &Path,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<ExportResult> {
    check_destination(root, destination, format == ExportFormat::Folder)?;
    let staged = prepare_stage(root, source, staging_parent, packwiz, cancel).await?;
    let refreshed = staged.files;
    let files = refreshed.keys().cloned().collect::<Vec<_>>();
    let bytes = off_async_threads(|| match format {
        ExportFormat::Folder => write_folder(destination, &refreshed, cancel),
        ExportFormat::Zip => write_zip(destination, &refreshed, cancel),
    })?;
    Ok(ExportResult {
        path: destination.to_path_buf(),
        files,
        bytes,
    })
}

fn verify_refresh(original: &Original, refreshed: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    // O pack.toml e o índice estão sempre nos dois lados: `indexed_files` não termina sem eles.
    let listed = refreshed.keys().filter(|path| !is_control(path));
    if original.hashes.keys().ne(listed) {
        return Err(Error::new(
            ExportErrorCode::PackOutOfDate,
            "o refresh mudou a lista de arquivos; atualize o pack antes de exportar",
        ));
    }
    if original.hashes.iter().any(|(path, hash)| {
        refreshed
            .get(path)
            .is_none_or(|bytes| hash_bytes(HashFormat::Sha256, bytes) != *hash)
    }) {
        return Err(Error::new(
            ExportErrorCode::PackOutOfDate,
            "o refresh mudou um arquivo do pack",
        ));
    }
    let parse_manifest = |files: &BTreeMap<String, Vec<u8>>| -> Result<PackManifest> {
        Ok(
            PackManifest::parse(std::str::from_utf8(&files[PACK_FILE]).map_err(err)?)
                .map_err(err)?
                .value,
        )
    };
    let mut old_manifest = parse_manifest(&original.control)?;
    let new_manifest = parse_manifest(refreshed)?;
    old_manifest.index.hash.clone_from(&new_manifest.index.hash);
    if old_manifest != new_manifest {
        return Err(Error::new(
            ExportErrorCode::PackOutOfDate,
            "o refresh mudou o manifesto além do hash do índice",
        ));
    }
    let parse_index = |files: &BTreeMap<String, Vec<u8>>| -> Result<PackIndex> {
        Ok(
            PackIndex::parse(std::str::from_utf8(&files["index.toml"]).map_err(err)?)
                .map_err(err)?
                .value,
        )
    };
    let mut old_entries = parse_index(&original.control)?.normalized_entries();
    let mut new_entries = parse_index(refreshed)?.normalized_entries();
    for entry in &mut old_entries {
        entry.hash.clear();
    }
    for entry in &mut new_entries {
        entry.hash.clear();
    }
    if old_entries != new_entries {
        return Err(Error::new(
            ExportErrorCode::PackOutOfDate,
            "o refresh mudou o índice além dos hashes",
        ));
    }
    Ok(())
}

fn write_folder(
    destination: &Path,
    files: &BTreeMap<String, Vec<u8>>,
    cancel: &CancellationToken,
) -> Result<u64> {
    let created = !destination.exists();
    if created {
        fs::create_dir(destination).map_err(err)?;
    }
    let mut written = Vec::new();
    let result = (|| {
        let mut total = 0_u64;
        for (relative, bytes) in files {
            if cancel.is_cancelled() {
                return Err(Error::internal("exportação cancelada"));
            }
            let path = resolve_inside(destination, relative).map_err(err)?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(err)?;
            }
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(err)?;
            written.push(path);
            file.write_all(bytes).map_err(err)?;
            total = total.saturating_add(u64::try_from(bytes.len()).map_err(err)?);
        }
        Ok(total)
    })();
    if result.is_err() {
        for path in &written {
            let _ = fs::remove_file(path);
        }
        let mut dirs = BTreeSet::new();
        for path in &written {
            let mut dir = path.parent().map(Path::to_path_buf);
            while let Some(path) = dir {
                if path == destination {
                    break;
                }
                dirs.insert(path.clone());
                dir = path.parent().map(Path::to_path_buf);
            }
        }
        for dir in dirs.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
        if created {
            let _ = fs::remove_dir(destination);
        }
    }
    result
}

/// Extensões de arquivos que já vêm comprimidos: o deflate quase não diminui e custa caro
/// (A-04: num pack real, 420 MB de regiões `.mca` dentro de `config/` levavam ~8 s para
/// comprimir 11%). Ficam guardados sem compressão no zip.
const ALREADY_COMPRESSED: &[&str] = &[
    "7z", "gif", "gz", "jar", "jpeg", "jpg", "mca", "mcc", "mcr", "mp3", "mrpack", "nbt", "ogg",
    "png", "rar", "tgz", "webp", "xz", "zip", "zst",
];

/// Como cada arquivo entra no zip: guardado se já vem comprimido, senão com deflate.
pub(crate) fn compression_for(path: &str) -> zip::CompressionMethod {
    let extension = path
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension.to_ascii_lowercase());
    if extension.is_some_and(|extension| ALREADY_COMPRESSED.contains(&extension.as_str())) {
        zip::CompressionMethod::Stored
    } else {
        zip::CompressionMethod::Deflated
    }
}

fn write_zip(
    destination: &Path,
    files: &BTreeMap<String, Vec<u8>>,
    cancel: &CancellationToken,
) -> Result<u64> {
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(err)?;
    let result = (|| {
        let mut zip = zip::ZipWriter::new(file);
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default())
            .unix_permissions(0o644);
        let mut directories = BTreeSet::new();
        for path in files.keys() {
            let mut prefix = String::new();
            for segment in path
                .split('/')
                .take(path.split('/').count().saturating_sub(1))
            {
                prefix.push_str(segment);
                prefix.push('/');
                directories.insert(prefix.clone());
            }
        }
        for directory in directories {
            zip.add_directory(directory, options.unix_permissions(0o755))
                .map_err(err)?;
        }
        for (path, bytes) in files {
            if cancel.is_cancelled() {
                return Err(Error::internal("exportação cancelada"));
            }
            zip.start_file(path, options.compression_method(compression_for(path)))
                .map_err(err)?;
            zip.write_all(bytes).map_err(err)?;
        }
        let file = zip.finish().map_err(err)?;
        file.metadata().map(|meta| meta.len()).map_err(err)
    })();
    if result.is_err() {
        let _ = fs::remove_file(destination);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use git2::Repository;
    use warden_packwiz::{IndexEntry, PackManifest};

    fn fixture(root: &Path) {
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join("config/a.txt"), b"ajuste").unwrap();
        fs::create_dir_all(root.join("crash-reports")).unwrap();
        fs::write(root.join("crash-reports/x.txt"), b"falha").unwrap();
        let mut index = PackIndex::default();
        index.files.push(IndexEntry::new("config/a.txt", ""));
        fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
        fs::write(
            root.join("pack.toml"),
            PackManifest::new("Teste", "1.21.1").to_toml_string(),
        )
        .unwrap();
    }

    #[test]
    fn preview_lista_apenas_indice_e_alerta_higiene() {
        let temp = tempfile::tempdir().unwrap();
        fixture(temp.path());
        let preview = preview(temp.path(), &ExportSource::Current).unwrap();
        assert_eq!(
            preview
                .files
                .iter()
                .map(|item| item.path.as_str())
                .collect::<Vec<_>>(),
            ["config/a.txt", "index.toml", "pack.toml"]
        );
        assert!(
            preview
                .preflight
                .hygiene
                .iter()
                .any(|item| item.path.starts_with("crash-reports"))
        );
        assert_eq!(
            preview
                .folders
                .iter()
                .find(|item| item.path == "config")
                .unwrap()
                .files,
            1
        );
        assert!(
            preview
                .files
                .iter()
                .find(|item| item.path == "config/a.txt")
                .unwrap()
                .local
        );
    }

    #[test]
    fn zip_e_deterministico_e_tem_so_arquivos_do_indice() {
        let temp = tempfile::tempdir().unwrap();
        let files = BTreeMap::from([
            ("pack.toml".to_owned(), b"pack".to_vec()),
            ("index.toml".to_owned(), b"index".to_vec()),
            ("config/a.txt".to_owned(), b"ajuste".to_vec()),
        ]);
        let a = temp.path().join("a.zip");
        let b = temp.path().join("b.zip");
        write_zip(&a, &files, &CancellationToken::new()).unwrap();
        write_zip(&b, &files, &CancellationToken::new()).unwrap();
        assert_eq!(fs::read(&a).unwrap(), fs::read(&b).unwrap());
        let mut zip = zip::ZipArchive::new(fs::File::open(a).unwrap()).unwrap();
        let mut names = (0..zip.len())
            .map(|index| zip.by_index(index).unwrap().name().unwrap().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        assert_eq!(
            names,
            ["config/", "config/a.txt", "index.toml", "pack.toml"]
        );
        let occupied = temp.path().join("existente.zip");
        fs::write(&occupied, b"arquivo de outra pessoa").unwrap();
        assert!(write_zip(&occupied, &files, &CancellationToken::new()).is_err());
        assert_eq!(fs::read(occupied).unwrap(), b"arquivo de outra pessoa");
    }

    /// O que já vem comprimido (regiões de mundo, zips, imagens) entra guardado; o resto, com
    /// deflate. O conteúdo é o mesmo nos dois casos (A-04).
    #[test]
    fn zip_guarda_sem_comprimir_o_que_ja_vem_comprimido() {
        let temp = tempfile::tempdir().unwrap();
        let region: Vec<u8> = (0..64 * 1024_u32).map(|n| (n % 7) as u8).collect();
        let files = BTreeMap::from([
            ("config/a.toml".to_owned(), b"chave = 1\n".repeat(100)),
            ("config/mundo/region/r.0.0.mca".to_owned(), region.clone()),
            (
                "config/paxi/datapacks/Extra.ZIP".to_owned(),
                b"PK".repeat(50),
            ),
            ("config/imagem.png".to_owned(), vec![1; 300]),
            ("config/sem-extensao".to_owned(), vec![2; 300]),
            ("config/pasta.zip/b.json".to_owned(), vec![b' '; 300]),
        ]);
        let path = temp.path().join("pack.zip");
        write_zip(&path, &files, &CancellationToken::new()).unwrap();
        let mut zip = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        for (name, method) in [
            ("config/a.toml", zip::CompressionMethod::Deflated),
            (
                "config/mundo/region/r.0.0.mca",
                zip::CompressionMethod::Stored,
            ),
            (
                "config/paxi/datapacks/Extra.ZIP",
                zip::CompressionMethod::Stored,
            ),
            ("config/imagem.png", zip::CompressionMethod::Stored),
            ("config/sem-extensao", zip::CompressionMethod::Deflated),
            ("config/pasta.zip/b.json", zip::CompressionMethod::Deflated),
        ] {
            let mut entry = zip.by_name(name).unwrap();
            assert_eq!(entry.compression(), method, "{name}");
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
            assert_eq!(bytes, files[name], "{name}");
        }
    }

    /// Os erros que a pessoa resolve sozinha têm código próprio: a interface explica cada um.
    #[tokio::test]
    async fn destino_ocupado_ou_dentro_do_pack_e_colchetes_tem_codigo_proprio() {
        use warden_core::{DomainCode, DomainError as _};
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("pack");
        fs::create_dir_all(&pack).unwrap();
        fixture(&pack);
        // Nenhum dos casos chega a rodar o packwiz.
        let cli = Packwiz::new(
            temp.path().join("packwiz-inexistente"),
            temp.path().join("cache"),
            temp.path().join("packwiz.json"),
        );
        let cancel = CancellationToken::new();
        let staging = temp.path().join("staging");
        let code = |error: Error| error.code();

        let occupied = temp.path().join("existente.zip");
        fs::write(&occupied, b"de outra pessoa").unwrap();
        let error = export(
            &pack,
            &ExportSource::Current,
            ExportFormat::Zip,
            &occupied,
            &staging,
            &cli,
            &cancel,
        )
        .await
        .unwrap_err();
        assert_eq!(
            code(error),
            DomainCode::Domain(ExportErrorCode::DestinationNotEmpty)
        );
        assert_eq!(fs::read(&occupied).unwrap(), b"de outra pessoa");

        let error = export(
            &pack,
            &ExportSource::Current,
            ExportFormat::Folder,
            &pack.join("saida"),
            &staging,
            &cli,
            &cancel,
        )
        .await
        .unwrap_err();
        assert_eq!(
            code(error),
            DomainCode::Domain(ExportErrorCode::DestinationInsidePack)
        );

        let error = exclude_from_pack(&pack, "config/[a].txt", &cli, &cancel)
            .await
            .unwrap_err();
        assert_eq!(
            code(error),
            DomainCode::Domain(ExportErrorCode::ExcludeNeedsManualRule)
        );
    }

    #[test]
    fn versao_salva_le_blobs_da_tag_sem_ler_pasta_atual() {
        let temp = tempfile::tempdir().unwrap();
        fixture(temp.path());
        let repo = Repository::init(temp.path()).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("pack.toml")).unwrap();
        index.add_path(Path::new("index.toml")).unwrap();
        index.add_path(Path::new("config/a.txt")).unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let signature = git2::Signature::now("Teste", "teste@example.invalid").unwrap();
        let commit = repo
            .commit(Some("HEAD"), &signature, &signature, "v1", &tree, &[])
            .unwrap();
        let object = repo.find_object(commit, None).unwrap();
        repo.tag("v1.0.0", &object, &signature, "versão", false)
            .unwrap();
        fs::write(temp.path().join("config/a.txt"), b"mudou").unwrap();
        let reader = SourceReader::open(
            temp.path(),
            &ExportSource::Saved {
                version: "1.0.0".into(),
            },
        )
        .unwrap();
        assert_eq!(reader.read("config/a.txt").unwrap(), b"ajuste");
        assert!(
            SourceReader::open(
                temp.path(),
                &ExportSource::Saved {
                    version: "2.0.0".into()
                }
            )
            .is_err()
        );
    }

    /// Apagar pelo Explorador um arquivo do índice é "índice desatualizado", com o nome dele.
    #[test]
    fn arquivo_do_indice_apagado_fora_do_warden_diz_qual_sumiu() {
        use warden_core::DomainError as _;
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fixture(root);
        let check = |case: &str| {
            let error = preview(root, &ExportSource::Current).unwrap_err();
            assert!(
                error.is_code(ExportErrorCode::PackOutOfDate),
                "{case}: {error:?}"
            );
            assert_eq!(error.params()["file"], "config/a.txt", "{case}");
            assert!(error.to_string().contains("config/a.txt"), "{case}");
            let error = read_source(root, &ExportSource::Current).unwrap_err();
            assert!(
                error.is_code(ExportErrorCode::PackOutOfDate),
                "{case}: {error:?}"
            );
        };
        fs::remove_file(root.join("config/a.txt")).unwrap();
        check("só o arquivo");
        fs::remove_dir(root.join("config")).unwrap();
        check("a pasta inteira");
        fs::write(root.join("config"), b"virou arquivo").unwrap();
        check("a pasta virou arquivo");
    }

    /// Sem o `pack.toml` ou o índice, mexer no pack pelo Warden não resolve: não é "índice
    /// desatualizado", mas o detalhe técnico diz qual falta.
    #[test]
    fn arquivo_de_controle_ausente_continua_erro_interno_com_o_nome() {
        for file in ["index.toml", "pack.toml"] {
            let temp = tempfile::tempdir().unwrap();
            fixture(temp.path());
            fs::remove_file(temp.path().join(file)).unwrap();
            let error = preview(temp.path(), &ExportSource::Current).unwrap_err();
            assert!(
                error.is_code(ExportErrorCode::Internal),
                "{file}: {error:?}"
            );
            assert!(error.to_string().contains(file), "{error}");
        }
    }

    #[test]
    fn previa_so_acusa_alteracoes_por_salvar_quando_ha() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fixture(root);
        let identity = warden_versioning::Identity::for_pack("Autor", None);
        let when = warden_versioning::Moment::now_utc();
        let repo = PackRepo::init(
            root,
            warden_versioning::InitialPoint::Created,
            &identity,
            when,
        )
        .unwrap();
        let unsaved = || {
            preview(root, &ExportSource::Current)
                .unwrap()
                .preflight
                .unsaved_changes
        };
        assert!(unsaved(), "nenhuma versão ainda");
        fs::write(root.join("config/a.txt"), b"ajuste novo").unwrap();
        repo.save_version(&warden_versioning::SaveVersion {
            version: "1.0.0",
            tag_message: "1.0.0",
            identity: &identity,
            when,
            mark_final: false,
        })
        .unwrap();
        assert!(!unsaved(), "logo depois de salvar");
        fs::write(root.join("config/a.txt"), b"outro ajuste").unwrap();
        assert!(unsaved(), "config mudada");
    }
}
