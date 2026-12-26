//! Materialização do pack na instância de teste (ARCHITECTURE §8.2; ADR-0011).
//!
//! A semântica é a do packwiz-installer 0.5.14 (`UpdateManager.kt` e `DownloadTask.kt`), que o
//! teste de conformidade (`tests/conformance_installer.rs`) compara com o instalador real:
//!
//! 1. O pack é lido pela `warden-packwiz` (P1-01). Caminhos do índice são relativos à pasta do
//!    índice; o destino de um metafile é a pasta dele mais o `filename`; `alias` troca o
//!    destino.
//! 2. `side = "server"` não entra no cliente (e vice-versa); opcional desligado não entra
//!    ([`OptionalChoices`]). Os dois, se já estavam na instância, são removidos.
//! 3. `preserve = true` com o destino já existente: não toca.
//! 4. Destino com o hash esperado: não toca. Para não reler tudo a cada teste, o manifesto
//!    guarda tamanho e data de cada arquivo; iguais aos do disco e item igual no índice, o
//!    arquivo nem é lido. A segunda materialização sem mudanças não baixa nem grava nada.
//!    Num arquivo do próprio pack, o esperado é o conteúdo que está no pack, não o hash do
//!    índice: a edição feita fora do Warden (sem `packwiz refresh`) chega ao teste seguinte.
//! 5. Downloads vão para o cache por hash ([`DownloadCache`], P1-03 por baixo), no máximo
//!    [`MaterializeOptions::max_parallel_downloads`] ao mesmo tempo; a CurseForge é consultada
//!    na hora, em lote, só para o que não está no cache, e o endereço nunca é gravado. Os
//!    cabeçalhos do download são os da `warden-curseforge` (P1-04): `x-api-key` também na CDN.
//! 6. A cópia para a instância é atômica (`.warden-tmp` + renomeação) e confere o hash de novo.
//!    Um arquivo do cache que não confere sai do cache, e a falha do item é repetível: a
//!    tentativa seguinte o baixa outra vez. Quatro arquivos são copiados ao mesmo tempo.
//! 7. Some da instância o que estava no manifesto e saiu do pack (só o que o Warden instalou).
//!    O que não pôde ser apagado (um jar em uso) é uma falha ([`FailureReason::NotRemoved`]): a
//!    instância não é a do pack. Uma vez por instância, as configs desmarcadas como pessoais na
//!    versão 1.1.2 ficam ([`MaterializeOptions::unmarked`]).
//! 8. Antes de sobrescrever ou apagar um arquivo gerenciado que mudou na instância (ou um
//!    arquivo desconhecido no lugar de um item do pack), com [`OnModified::Pause`] nada é
//!    feito e o resultado é [`Outcome::NeedsReview`] (T15).
//! 9. Mods da CurseForge bloqueados para apps de terceiros não interrompem: vão para
//!    [`Report::blocked`] (T20).
//!
//! Diferenças deliberadas em relação ao packwiz-installer, todas para a instância de teste:
//! - sem janela (`-g`) o instalador liga **todos** os opcionais; o Warden usa as escolhas da
//!   instância e, sem escolha, o `default` do item (SPEC T11);
//! - o instalador confia no próprio manifesto e mantém um arquivo que o jogo alterou enquanto o
//!   item não muda no pack; o Warden confere o disco e devolve a instância ao estado do pack,
//!   depois da revisão (item 8);
//! - um arquivo do pack cujo hash no índice está desatualizado é copiado como está no pack
//!   (o instalador recusaria) e aparece em [`Report::stale_index`].
//!
//! Quem segura a trava do pack não pode usar a rede (ADR-0078). Para esses casos a operação é
//! um par, com a mesma semântica de [`materialize`]: [`materialize_cached`] copia só com o que
//! está no pack e no cache e, se faltar arquivo, devolve [`CopyOutcome::Missing`] sem mexer na
//! instância; [`fetch_missing`], sem a trava, baixa o que falta para o cache. Depois da busca,
//! [`materialize_cached`] relê o pack e confere tudo de novo.
//!
//! Cancelar ([`CancellationToken`]) para os downloads e as cópias entre pedaços; o manifesto é
//! gravado com o que já foi feito, e nenhum arquivo incompleto fica com o nome final (só os
//! `.part` no cache, retomados ou limpos depois).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use warden_core::{
    AppPaths, CancellationToken, DomainError as _, NoProgress, PackId, Progress, ProgressSink,
    TEMP_SUFFIX, resolve_inside,
};
use warden_curseforge::{CurseforgeClient, Distribution, FileRef};
use warden_http::{DownloadRequest, ExpectedHash, FileHashes, HttpClient, Url};
use warden_packwiz::hash::hash_matches;
use warden_packwiz::{
    HashFormat, IndexEntry, Loader, Metafile, PackManifest, Side, clean_path, read_pack,
};

use crate::blocked::BlockedFile;
use warden_core::{remove_file_with_retry, rename_with_retry};

use crate::downloads::{
    CheckedCopy, DownloadCache, Fetched, FileOrigin, STALE_PART_AGE, copy_checking, evict,
    hash_file, remove_if_exists,
};
use crate::error::{Error, FailedItem, FailureReason, Result};
use crate::manifest::{EntryOrigin, Manifest, ManifestEntry, ModrinthIds, PackSource, modified_ns};
use crate::optional_choices::OptionalChoices;
use crate::personal::PersonalConfigs;
use crate::player_tools::{PlayerToolsMode, excluded_paths};

/// Identificador da etapa no progresso.
pub const STAGE: &str = "syncPack";
/// Chave do texto da etapa no catálogo da interface.
pub const STAGE_LABEL: &str = "test.stage.syncPack";

/// Quantos arquivos são copiados para a instância ao mesmo tempo.
const MAX_PARALLEL_COPIES: usize = 4;

/// Pastas de uma instância.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceDirs {
    /// `gameDir` (`instances/<pack-id>/minecraft`).
    pub game_dir: PathBuf,
    /// Estado do Warden, fora do `gameDir` (`instances/<pack-id>/state`).
    pub state_dir: PathBuf,
}

impl InstanceDirs {
    /// Pastas da instância de teste de um pack (ARCHITECTURE §8.1).
    #[must_use]
    pub fn for_pack(paths: &AppPaths, pack: PackId) -> Self {
        let root = paths.instance_dir(pack);
        Self {
            game_dir: root.join("minecraft"),
            state_dir: root.join("state"),
        }
    }
}

/// Lado instalado.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum InstallSide {
    /// Cliente (a instância de teste).
    #[default]
    Client,
    /// Servidor (servidor local, T27).
    Server,
}

impl InstallSide {
    /// Texto gravado no manifesto.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Server => "server",
        }
    }

    fn wants(self, side: &Side) -> Option<bool> {
        match side {
            Side::Unset | Side::Both => Some(true),
            Side::Client => Some(self == Self::Client),
            Side::Server => Some(self == Self::Server),
            Side::Other(_) => None,
        }
    }
}

/// O que fazer quando um arquivo gerenciado mudou na instância e precisaria ser sobrescrito
/// ou apagado.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OnModified {
    /// Não mexer em nada e devolver a lista ([`Outcome::NeedsReview`]): há mudanças do teste
    /// ainda não revisadas (T15).
    #[default]
    Pause,
    /// Sobrescrever: a revisão já foi feita (ou a pessoa escolheu "Descartar e testar").
    Overwrite,
}

/// De onde vêm as escolhas dos opcionais.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum OptionalSelection {
    /// As gravadas na instância (`state/optional-choices.json`), com o padrão de cada item.
    #[default]
    Saved,
    /// As dadas.
    Explicit(OptionalChoices),
}

/// Opções da materialização.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializeOptions {
    /// Lado.
    pub side: InstallSide,
    /// Arquivos alterados na instância.
    pub on_modified: OnModified,
    /// Opcionais.
    pub optionals: OptionalSelection,
    /// Quais ferramentas do jogador (spark, Crash Assistant) entram (D16; [`crate::player_tools`]).
    pub player_tools: PlayerToolsMode,
    /// Downloads simultâneos.
    pub max_parallel_downloads: usize,
    /// Configs pessoais (ADR-0067; [`crate::PersonalConfigs`]): mesmo no pack, nunca são
    /// gravadas, apagadas nem revisadas na instância, e saem do manifesto.
    pub personal: BTreeSet<String>,
    /// As configs pessoais do pack, para a conferência única das que deixaram de ser pessoais na
    /// versão 1.1.2 (ADR-0172): o arquivo com rastro ([`PersonalConfigs::left_traces_of`]) sai do
    /// manifesto e fica na instância, em vez de ser apagado como o que saiu do pack. `None`: a
    /// conferência não é feita e continua pendente.
    pub unmarked: Option<PersonalConfigs>,
}

impl Default for MaterializeOptions {
    fn default() -> Self {
        Self {
            side: InstallSide::Client,
            on_modified: OnModified::Pause,
            optionals: OptionalSelection::Saved,
            player_tools: PlayerToolsMode::Normal,
            max_parallel_downloads: 6,
            personal: BTreeSet::new(),
            unmarked: None,
        }
    }
}

/// O que a materialização usa de fora: cliente HTTP, CurseForge (com a chave, quando houver)
/// e cache de downloads. Barato de clonar.
#[derive(Debug, Clone)]
pub struct Sources {
    /// Cliente HTTP da `warden-http`.
    pub http: HttpClient,
    /// Cliente da CurseForge; `None` quando não há chave.
    pub curseforge: Option<CurseforgeClient>,
    /// Cache de downloads.
    pub cache: Arc<DownloadCache>,
}

/// O que aconteceria com um arquivo alterado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ModifiedAction {
    /// Seria substituído pela versão do pack.
    Overwrite,
    /// Seria apagado (saiu do pack, ficou desligado ou é do outro lado).
    Remove,
}

/// Arquivo da instância que mudou desde que o Warden o colocou lá (ou que o Warden não
/// conhece) e seria sobrescrito ou apagado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ModifiedFile {
    /// Caminho relativo à pasta do jogo, com `/`.
    pub path: String,
    /// O que aconteceria.
    pub action: ModifiedAction,
    /// Se o arquivo estava no manifesto (`false`: arquivo desconhecido no lugar de um item).
    pub managed: bool,
}

/// Resultado de uma materialização completa (com ou sem itens bloqueados).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Arquivos gravados na instância.
    pub written: u32,
    /// Arquivos baixados da internet (o resto veio do cache ou do pack).
    pub downloaded: u32,
    /// Arquivos apagados da instância.
    pub removed: u32,
    /// Configs desmarcadas como pessoais na versão 1.1.2 que ficaram na instância, fora do
    /// manifesto ([`MaterializeOptions::unmarked`]).
    pub kept_unmarked: Vec<String>,
    /// Itens que já estavam certos.
    pub unchanged: u32,
    /// Itens do outro lado (`side`).
    pub skipped_side: u32,
    /// Opcionais desligados.
    pub skipped_disabled: u32,
    /// Ferramentas do jogador deixadas de fora deste tipo de teste (D16).
    pub skipped_player_tools: u32,
    /// Itens com `preserve` que já existiam.
    pub preserved: u32,
    /// Mods da CurseForge que precisam de download manual (T20).
    pub blocked: Vec<BlockedFile>,
    /// Arquivos do pack cujo hash no índice não confere com o arquivo (índice desatualizado).
    pub stale_index: Vec<String>,
    /// Itens que não chegaram à instância (rede, CurseForge sem chave, metafile inválido…) e
    /// arquivos que saíram do pack e não puderam ser apagados dela. O resto foi feito e o
    /// manifesto, gravado.
    pub failed: Vec<FailedItem>,
    /// Se o manifesto foi regravado.
    pub manifest_written: bool,
}

impl Report {
    /// Se a instância ficou igual ao pack (nenhuma falha e nenhum item bloqueado esperando a
    /// T20).
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.failed.is_empty() && self.blocked.is_empty()
    }

    /// O erro que lista o que falhou ([`Error::Incomplete`]), se algo falhou. Os
    /// bloqueados não entram: eles vão para a T20.
    #[must_use]
    pub fn incomplete_error(&self) -> Option<Error> {
        (!self.failed.is_empty()).then(|| Error::Incomplete {
            items: self.failed.clone(),
        })
    }
}

/// Resultado da materialização.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Feita, talvez com itens bloqueados ([`Report::blocked`]) ou que falharam
    /// ([`Report::failed`]).
    Done(Report),
    /// Nada foi feito: há arquivos alterados na instância que seriam sobrescritos ou apagados.
    NeedsReview(Vec<ModifiedFile>),
}

/// Resultado de [`materialize_cached`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyOutcome {
    /// Como em [`Outcome::Done`].
    Done(Report),
    /// Como em [`Outcome::NeedsReview`]. Vem antes de [`CopyOutcome::Missing`]: a revisão não
    /// espera nenhum download.
    NeedsReview(Vec<ModifiedFile>),
    /// Faltam arquivos no cache e nada foi feito na instância: busque-os com
    /// [`fetch_missing`], sem a trava do pack, e chame [`materialize_cached`] de novo.
    Missing(MissingFiles),
}

/// Identidade de um download: o item do índice, o hash esperado e a origem. Se um deles mudou
/// no pack, o que foi buscado antes não vale mais para o item.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct FileKey {
    /// Caminho do metafile no índice.
    index_path: String,
    /// Hash esperado (`formato:valor`).
    expected: String,
    /// Origem.
    source: RemoteSource,
}

/// Origem de um download.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum RemoteSource {
    /// Link.
    Url(String),
    /// CurseForge, resolvida na hora.
    Curseforge { project: u32, file: u32 },
}

/// O que [`fetch_missing`] precisa saber de um arquivo, além da identidade.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MissingFile {
    expected: ExpectedHash,
    modrinth: Option<ModrinthIds>,
}

/// Arquivos do pack que não estão no cache de downloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingFiles {
    files: BTreeMap<FileKey, MissingFile>,
    max_parallel_downloads: usize,
}

impl MissingFiles {
    /// Caminhos dos metafiles no índice do pack, em ordem.
    pub fn index_paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(|key| key.index_path.as_str())
    }
}

/// O que as buscas de uma operação já responderam. Começa vazio ([`Default`]) e acumula as
/// respostas de cada [`fetch_missing`]. Pode servir a mais de uma instância do mesmo pack; aí o
/// arquivo que veio da rede entra em [`Report::downloaded`] de cada uma.
#[derive(Debug, Clone, Default)]
pub struct FetchedFiles {
    files: BTreeMap<FileKey, FetchedFile>,
}

/// Resposta da busca de um arquivo.
#[derive(Debug, Clone)]
enum FetchedFile {
    /// Está no cache. `from_network`: veio da rede nesta busca (`false`: outro download do
    /// mesmo arquivo terminou antes).
    Obtained { from_network: bool },
    /// Bloqueado para apps de terceiros na CurseForge (T20).
    Blocked { page_url: Option<String> },
    /// Não veio.
    Failed(FailureReason),
}

impl FetchedFiles {
    fn fail(&mut self, key: FileKey, reason: FailureReason) {
        self.files.insert(key, FetchedFile::Failed(reason));
    }
}

/// Versão do jogo e do loader que a instância precisa, lidas do `pack.toml`. A versão do
/// loader é sempre a exata do pack (D7; S-R5-3 §13): é com ela que o motor do launcher instala
/// o loader, sem consultar o meta do loader na rede.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GameRequirement {
    /// Versão do Minecraft.
    pub minecraft: String,
    /// Loader com a versão exata; `None` para vanilla.
    pub loader: Option<LoaderRequirement>,
}

/// Loader e versão exata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LoaderRequirement {
    /// Chave do loader em `[versions]` (`fabric`, `forge`, `neoforge`, `quilt`, `liteloader`).
    pub loader: String,
    /// Versão exata.
    pub version: String,
}

/// Versão do jogo e do loader do pack. Erros: sem versão do Minecraft, loader com versão não
/// exata (vazia, `latest`, `recommended`, faixa…) ou mais de um loader.
pub fn game_requirement(pack: &PackManifest) -> Result<GameRequirement> {
    let minecraft = pack
        .minecraft_version()
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .ok_or(Error::MinecraftVersionMissing)?;
    let loaders = pack.loaders();
    if loaders.len() > 1 {
        return Err(Error::LoaderAmbiguous {
            loaders: loaders
                .iter()
                .map(|(loader, _)| loader.key().to_owned())
                .collect(),
        });
    }
    let loader = match loaders.first() {
        None => None,
        Some((loader, version)) => {
            if !is_exact_version(version) {
                return Err(Error::LoaderVersionNotExact {
                    loader: loader.key().to_owned(),
                    version: (*version).to_owned(),
                });
            }
            Some(LoaderRequirement {
                loader: Loader::key(*loader).to_owned(),
                version: version.trim().to_owned(),
            })
        }
    };
    Ok(GameRequirement {
        minecraft: minecraft.to_owned(),
        loader,
    })
}

/// Versão exata: não vazia, só letras, números, `.`, `-`, `+` e `_`, e não um apelido.
fn is_exact_version(version: &str) -> bool {
    let version = version.trim();
    !version.is_empty()
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
        && !["latest", "recommended", "stable", "newest"]
            .iter()
            .any(|alias| version.eq_ignore_ascii_case(alias))
        && version.chars().any(|c| c.is_ascii_digit())
}

/// Origem do conteúdo de um item.
#[derive(Debug, Clone)]
enum ItemSource {
    /// Arquivo do próprio pack.
    Pack { file: PathBuf },
    /// Download por link.
    Url {
        url: String,
        modrinth: Option<ModrinthIds>,
    },
    /// CurseForge, resolvido na hora.
    Curseforge { project: u32, file: u32 },
}

/// Um item do pack que deve estar na instância.
#[derive(Debug, Clone)]
struct Item {
    /// Caminho no índice (relativo à pasta do índice).
    index_path: String,
    /// Hash no índice.
    index_hash: String,
    /// Nome para mostrar.
    name: String,
    /// Nome do arquivo (para a T20).
    file_name: String,
    /// Destino relativo à pasta do jogo.
    dest: String,
    /// `preserve`.
    preserve: bool,
    /// Hash esperado do conteúdo; `None` num arquivo do pack sem hash no índice.
    expected: Option<ExpectedHash>,
    /// Origem.
    source: ItemSource,
}

impl Item {
    fn expected_text(&self) -> String {
        self.expected
            .as_ref()
            .map_or_else(String::new, ToString::to_string)
    }

    fn origin(&self) -> EntryOrigin {
        match &self.source {
            ItemSource::Pack { .. } => EntryOrigin::Pack,
            ItemSource::Url { url, modrinth } => EntryOrigin::Url {
                url: url.clone(),
                modrinth: modrinth.clone(),
            },
            ItemSource::Curseforge { project, file } => EntryOrigin::Curseforge {
                project: u64::from(*project),
                file: u64::from(*file),
            },
        }
    }

    fn failed(&self, reason: FailureReason) -> FailedItem {
        FailedItem {
            path: self.index_path.clone(),
            name: self.name.clone(),
            reason,
        }
    }

    /// O download que traz o conteúdo do item; `None` num arquivo do próprio pack.
    fn remote(&self) -> Option<(FileKey, MissingFile)> {
        let (source, modrinth) = match &self.source {
            ItemSource::Pack { .. } => return None,
            ItemSource::Url { url, modrinth } => (RemoteSource::Url(url.clone()), modrinth.clone()),
            &ItemSource::Curseforge { project, file } => {
                (RemoteSource::Curseforge { project, file }, None)
            }
        };
        let expected = self.expected.clone()?;
        let key = FileKey {
            index_path: self.index_path.clone(),
            expected: expected.to_string(),
            source,
        };
        Some((key, MissingFile { expected, modrinth }))
    }
}

/// O pack lido e filtrado.
#[derive(Debug, Default)]
struct Plan {
    items: Vec<Item>,
    failed: Vec<FailedItem>,
    skipped_side: u32,
    skipped_disabled: u32,
    skipped_player_tools: u32,
}

/// Lê o pack e monta a lista do que deve estar na instância.
fn plan(
    pack_root: &Path,
    side: InstallSide,
    choices: &OptionalChoices,
    player_tools: &PlayerToolsMode,
) -> Result<Plan> {
    let warden_packwiz::PackRead {
        pack,
        index,
        metafiles,
        ..
    } = read_pack(pack_root).map_err(Error::Pack)?;
    let index = index.map_err(Error::Pack)?.value;
    let index_file = clean_path(&pack.value.index.file);
    let index_dir_rel = match index_file.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/"),
        None => String::new(),
    };
    let index_dir = pack_root.join(&index_dir_rel);
    let index_format = HashFormat::parse(&index.hash_format).ok();
    let metafiles: BTreeMap<&str, &warden_packwiz::MetafileRead> = metafiles
        .iter()
        .map(|read| (read.path.as_str(), read))
        .collect();

    let context = PlanContext {
        index_dir_rel,
        index_dir,
        index_format,
        side,
        choices,
    };
    let mut plan = Plan::default();
    let mut by_dest: BTreeMap<String, Item> = BTreeMap::new();
    // Ferramentas do jogador que este tipo de teste não leva (D16): saem da lista e, se já
    // estavam na instância, são removidas como qualquer item que saiu do pack.
    let left_out = excluded_paths(pack_root, player_tools);
    for entry in index.normalized_entries() {
        if left_out.contains(&clean_path(&format!(
            "{}{}",
            context.index_dir_rel, entry.file
        ))) {
            plan.skipped_player_tools += 1;
            continue;
        }
        match plan_entry(&context, &entry, &metafiles) {
            EntryPlan::Item(item) => {
                by_dest.insert(item.dest.clone(), *item);
            }
            EntryPlan::SkippedSide => plan.skipped_side += 1,
            EntryPlan::SkippedDisabled => plan.skipped_disabled += 1,
            EntryPlan::Failed(failed) => plan.failed.push(failed),
        }
    }
    plan.items = by_dest.into_values().collect();
    Ok(plan)
}

/// O que não muda entre as entradas do índice.
struct PlanContext<'a> {
    /// Pasta do índice relativa ao pack, com `/` no fim (ou vazia).
    index_dir_rel: String,
    /// Pasta do índice no disco.
    index_dir: PathBuf,
    /// Formato dos hashes do índice.
    index_format: Option<HashFormat>,
    side: InstallSide,
    choices: &'a OptionalChoices,
}

/// Destino de uma entrada do índice.
enum EntryPlan {
    Item(Box<Item>),
    SkippedSide,
    SkippedDisabled,
    Failed(FailedItem),
}

fn plan_entry(
    context: &PlanContext<'_>,
    entry: &IndexEntry,
    metafiles: &BTreeMap<&str, &warden_packwiz::MetafileRead>,
) -> EntryPlan {
    let index_dir_rel = &context.index_dir_rel;
    let alias = (!entry.alias.is_empty()).then(|| clean_path(&entry.alias));
    let failed = |name: &str, reason: FailureReason| {
        EntryPlan::Failed(FailedItem {
            path: entry.file.clone(),
            name: name.to_owned(),
            reason,
        })
    };
    let item = if entry.metafile {
        let metafile = match metafiles.get(entry.file.as_str()).map(|read| &read.result) {
            Some(Ok(parsed)) => &parsed.value,
            Some(Err(error)) => {
                return failed(
                    file_name_of(&entry.file),
                    FailureReason::InvalidMetafile {
                        message: error.to_string(),
                    },
                );
            }
            None => {
                return failed(
                    file_name_of(&entry.file),
                    FailureReason::InvalidMetafile {
                        message: "o metafile não foi lido".to_owned(),
                    },
                );
            }
        };
        match context.side.wants(&metafile.side) {
            Some(true) => {}
            Some(false) => return EntryPlan::SkippedSide,
            None => {
                return failed(
                    &metafile.name,
                    FailureReason::UnknownSide {
                        side: metafile.side.as_str().to_owned(),
                    },
                );
            }
        }
        if !context
            .choices
            .is_enabled(&entry.file, metafile.option.as_ref())
        {
            return EntryPlan::SkippedDisabled;
        }
        let mut item = match metafile_item(&entry.file, &entry.hash, metafile, entry.preserve) {
            Ok(item) => item,
            Err(reason) => return failed(&metafile.name, reason),
        };
        item.dest = match (&alias, entry.file.rsplit_once('/')) {
            (Some(alias), _) => clean_path(&format!("{index_dir_rel}{alias}")),
            (None, Some((dir, _))) => {
                clean_path(&format!("{index_dir_rel}{dir}/{}", metafile.filename))
            }
            (None, None) => clean_path(&format!("{index_dir_rel}{}", metafile.filename)),
        };
        item
    } else {
        let format = if entry.hash_format.is_empty() {
            context.index_format
        } else {
            HashFormat::parse(&entry.hash_format).ok()
        };
        let expected = match (format, entry.hash.trim()) {
            (Some(format), hash) if !hash.is_empty() => Some(ExpectedHash::new(format, hash)),
            _ => None,
        };
        let dest = clean_path(&format!(
            "{index_dir_rel}{}",
            alias.as_deref().unwrap_or(&entry.file)
        ));
        Item {
            index_path: entry.file.clone(),
            index_hash: entry.hash.clone(),
            name: file_name_of(&entry.file).to_owned(),
            file_name: file_name_of(&entry.file).to_owned(),
            dest,
            preserve: entry.preserve,
            expected,
            source: ItemSource::Pack {
                file: context.index_dir.join(&entry.file),
            },
        }
    };
    if let Err(error) = warden_packwiz::check_relative_path(&item.dest) {
        return EntryPlan::Failed(item.failed(FailureReason::UnsafePath {
            message: error.to_string(),
        }));
    }
    EntryPlan::Item(Box::new(item))
}

fn metafile_item(
    path: &str,
    index_hash: &str,
    metafile: &Metafile,
    preserve: bool,
) -> std::result::Result<Item, FailureReason> {
    let format = metafile
        .hash_format()
        .map_err(|error| FailureReason::InvalidMetafile {
            message: error.to_string(),
        })?;
    let hash = metafile.download.hash.trim();
    if hash.is_empty() {
        return Err(FailureReason::InvalidMetafile {
            message: "o metafile não tem o hash do download".to_owned(),
        });
    }
    let source = if metafile.is_curseforge_mode() {
        let Some((project, file)) = metafile.curseforge_ids() else {
            return Err(FailureReason::InvalidMetafile {
                message: "metafile da CurseForge sem [update.curseforge]".to_owned(),
            });
        };
        ItemSource::Curseforge { project, file }
    } else {
        let url = metafile.download.url.trim();
        if url.is_empty() {
            return Err(FailureReason::InvalidMetafile {
                message: "o metafile não tem o endereço do download".to_owned(),
            });
        }
        ItemSource::Url {
            url: url.to_owned(),
            modrinth: metafile
                .modrinth_ids()
                .map(|(project, version)| ModrinthIds {
                    project: project.to_owned(),
                    version: version.to_owned(),
                }),
        }
    };
    Ok(Item {
        index_path: path.to_owned(),
        index_hash: index_hash.to_owned(),
        name: if metafile.name.is_empty() {
            metafile.filename.clone()
        } else {
            metafile.name.clone()
        },
        file_name: file_name_of(&metafile.filename).to_owned(),
        dest: String::new(),
        preserve,
        expected: Some(ExpectedHash::new(format, hash)),
        source,
    })
}

fn file_name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Situação de um arquivo do disco em relação ao manifesto.
#[derive(Debug, Clone)]
struct DiskState {
    exists: bool,
    /// Hashes, quando foi preciso ler o arquivo.
    sha256: Option<String>,
    /// Confere com o esperado do item.
    matches_expected: bool,
}

/// O que fazer com cada item.
#[derive(Debug, Clone)]
enum Action {
    /// Já está certo; a entrada do manifesto (nova ou a mesma).
    Keep(Box<ManifestEntry>),
    /// `preserve` com o destino existente.
    Preserve,
    /// Precisa gravar.
    Write,
}

fn manifest_entry_for(
    item: &Item,
    sha256: String,
    metadata: &fs::Metadata,
    pack_source: Option<PackSource>,
) -> ManifestEntry {
    ManifestEntry {
        sha256,
        size: metadata.len(),
        modified_ns: modified_ns(metadata),
        index_path: item.index_path.clone(),
        index_hash: item.index_hash.clone(),
        expected: item.expected_text(),
        origin: item.origin(),
        pack_source,
    }
}

/// Se os hashes de um arquivo conferem com o esperado.
fn matches_hash(expected: &ExpectedHash, hashes: &FileHashes) -> bool {
    hash_matches(
        expected.format,
        &expected.value,
        &hashes.get(expected.format).unwrap_or_default(),
    )
}

/// O arquivo do pack de um item, lido agora.
struct PackContent {
    sha256: String,
    source: PackSource,
}

/// Lê o arquivo do pack de um item. `None`: o item é um download, ou o arquivo não está no
/// pack (só o índice diz qual era o conteúdo).
fn pack_content(item: &Item) -> Result<Option<PackContent>> {
    let ItemSource::Pack { file } = &item.source else {
        return Ok(None);
    };
    // Tamanho e data de antes da leitura: uma edição no meio dela é vista na próxima vez.
    let Some(metadata) = read_metadata(file)?.filter(fs::Metadata::is_file) else {
        return Ok(None);
    };
    let (_, hashes) = hash_file(file).map_err(|e| Error::io("ler", file, e))?;
    let stale_index = item
        .expected
        .as_ref()
        .is_some_and(|expected| !matches_hash(expected, &hashes));
    Ok(Some(PackContent {
        sha256: hashes.sha256,
        source: PackSource {
            size: metadata.len(),
            modified_ns: modified_ns(&metadata),
            stale_index,
        },
    }))
}

/// Se o arquivo do pack ainda é o que foi copiado, sem ler o conteúdo. Um download não tem
/// arquivo no pack; um arquivo que sumiu do pack e continua no índice não tem o que copiar.
fn pack_source_unchanged(item: &Item, entry: &ManifestEntry) -> bool {
    let ItemSource::Pack { file } = &item.source else {
        return true;
    };
    match read_metadata(file) {
        Ok(Some(metadata)) if metadata.is_file() => entry.pack_source.is_some_and(|source| {
            metadata.len() == source.size
                && source.modified_ns != 0
                && modified_ns(&metadata) == source.modified_ns
        }),
        Ok(_) => true,
        // Quem lê o conteúdo, em seguida, trata o erro.
        Err(_) => false,
    }
}

/// Se o arquivo no disco ainda é o que o manifesto registrou, sem ler o conteúdo.
fn unchanged_since_recorded(entry: &ManifestEntry, metadata: &fs::Metadata) -> bool {
    metadata.is_file()
        && metadata.len() == entry.size
        && entry.modified_ns != 0
        && modified_ns(metadata) == entry.modified_ns
}

fn read_metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::io("ler", path, error)),
    }
}

/// Lê o destino e compara com o esperado.
fn disk_state(path: &Path, expected: Option<&ExpectedHash>) -> Result<DiskState> {
    let Some(metadata) = read_metadata(path)? else {
        return Ok(DiskState {
            exists: false,
            sha256: None,
            matches_expected: false,
        });
    };
    if !metadata.is_file() {
        return Ok(DiskState {
            exists: true,
            sha256: None,
            matches_expected: false,
        });
    }
    let (_, hashes) = hash_file(path).map_err(|e| Error::io("ler", path, e))?;
    let matches_expected = expected.is_some_and(|expected| matches_hash(expected, &hashes));
    Ok(DiskState {
        exists: true,
        sha256: Some(hashes.sha256),
        matches_expected,
    })
}

/// Materializa o pack de `pack_root` na instância `dirs`, baixando o que falta. Veja o módulo.
/// Usa a rede: quem segura a trava do pack usa [`materialize_cached`].
pub async fn materialize(
    sources: &Sources,
    pack_root: &Path,
    dirs: &InstanceDirs,
    options: &MaterializeOptions,
    progress: &dyn ProgressSink,
    cancel: &CancellationToken,
) -> Result<Outcome> {
    progress.stage(STAGE, STAGE_LABEL);
    let mut run = match prepare(pack_root, dirs, options, progress, cancel).await? {
        Preparation::NeedsReview(modified) => return Ok(Outcome::NeedsReview(modified)),
        Preparation::Ready(run) => run,
    };
    let result = run
        .download_and_copy(sources, options.max_parallel_downloads)
        .await;
    run.finish(result).map(Outcome::Done)
}

/// Materializa o pack só com o que está nele e no cache: não usa a rede, e pode rodar com a
/// trava do pack na mão.
///
/// Se algum arquivo não está no cache nem foi respondido em `fetched`, devolve
/// [`CopyOutcome::Missing`] sem apagar, copiar nem gravar o manifesto. O que `fetched` diz que
/// falhou ou está bloqueado vai para o relatório, e o resto é copiado. A cada chamada o pack e
/// a instância são lidos de novo. Não anuncia a etapa ([`STAGE`]): quem repete a chamada a
/// anuncia uma vez só.
pub async fn materialize_cached(
    cache: &DownloadCache,
    pack_root: &Path,
    dirs: &InstanceDirs,
    options: &MaterializeOptions,
    fetched: &FetchedFiles,
    progress: &dyn ProgressSink,
    cancel: &CancellationToken,
) -> Result<CopyOutcome> {
    let mut run = match prepare(pack_root, dirs, options, progress, cancel).await? {
        Preparation::NeedsReview(modified) => return Ok(CopyOutcome::NeedsReview(modified)),
        Preparation::Ready(run) => run,
    };
    let to_write = run.sort();
    let located = run.locate(&to_write, cache, fetched)?;
    if !located.missing.is_empty() {
        return Ok(CopyOutcome::Missing(
            run.missing_files(&located.missing, options.max_parallel_downloads),
        ));
    }
    let result = run.clean_and_copy(&to_write, &located.ready).await;
    run.finish(result).map(CopyOutcome::Done)
}

/// Baixa para o cache o que [`materialize_cached`] disse que falta e guarda em `fetched` uma
/// resposta para cada arquivo: baixado, bloqueado ou com a falha. Não toca no pack nem na
/// instância e usa a rede: chame **sem** a trava do pack.
///
/// O que `fetched` já respondeu não é pedido de novo. Só o cancelamento e um defeito interno
/// são erro; depois deles, `fetched` pode estar incompleto.
pub async fn fetch_missing(
    sources: &Sources,
    missing: &MissingFiles,
    fetched: &mut FetchedFiles,
    cancel: &CancellationToken,
) -> Result<()> {
    if let Err(error) = sources.cache.clean_stale_parts(STALE_PART_AGE) {
        tracing::warn!(%error, "não foi possível limpar downloads abandonados");
    }
    check_cancel(cancel)?;
    let mut downloads = Vec::new();
    let mut curseforge = Vec::new();
    for (key, file) in &missing.files {
        if fetched.files.contains_key(key) {
            continue;
        }
        match &key.source {
            RemoteSource::Url(url) => match parse_url(url) {
                Ok(parsed) => {
                    let origin = match &file.modrinth {
                        Some(ids) => FileOrigin::modrinth(&ids.project, &ids.version, url),
                        None => FileOrigin::url(url),
                    };
                    let client = sources.curseforge.as_ref();
                    downloads.push(PendingDownload::new(key, file, parsed, origin, client));
                }
                Err(reason) => fetched.fail(key.clone(), reason),
            },
            &RemoteSource::Curseforge { project, file: id } => {
                let file_ref = FileRef {
                    mod_id: u64::from(project),
                    file_id: u64::from(id),
                };
                curseforge.push((key, file, file_ref));
            }
        }
    }
    if !curseforge.is_empty() {
        resolve_curseforge(sources, &curseforge, &mut downloads, fetched, cancel).await?;
    }
    run_downloads(
        sources,
        missing.max_parallel_downloads,
        downloads,
        fetched,
        cancel,
    )
    .await
}

/// O que a leitura do pack e da instância decidiu.
enum Preparation<'a> {
    /// Pode seguir. Nada foi feito ainda.
    Ready(Box<Run<'a>>),
    /// Há arquivos alterados para revisar.
    NeedsReview(Vec<ModifiedFile>),
}

/// Lê o pack e confere a instância, sem mexer em nada (só garante que a pasta do jogo existe).
async fn prepare<'a>(
    pack_root: &Path,
    dirs: &'a InstanceDirs,
    options: &MaterializeOptions,
    progress: &'a dyn ProgressSink,
    cancel: &'a CancellationToken,
) -> Result<Preparation<'a>> {
    let choices = match &options.optionals {
        OptionalSelection::Saved => OptionalChoices::load(&dirs.state_dir)?,
        OptionalSelection::Explicit(choices) => choices.clone(),
    };
    let side = options.side;
    let root = pack_root.to_path_buf();
    let player_tools = options.player_tools.clone();
    let mut plan = blocking(move || plan(&root, side, &choices, &player_tools)).await?;
    check_cancel(cancel)?;

    fs::create_dir_all(&dirs.game_dir)
        .map_err(|e| Error::io("criar a pasta", &dirs.game_dir, e))?;
    let mut manifest = Manifest::load(&dirs.state_dir)?;
    // Configs pessoais: ficam como estão na instância, quem cuida delas é o
    // `PersonalConfigs`; o manifesto as esquece (não são mais do pack).
    plan.items
        .retain(|item| !options.personal.contains(&item.dest));
    manifest
        .files
        .retain(|path, _| !options.personal.contains(path));
    let kept_unmarked = match &options.unmarked {
        Some(personal) if !manifest.unmarked_checked => {
            manifest.unmarked_checked = true;
            release_unmarked(
                &mut manifest,
                &dirs.game_dir,
                &plan.items,
                personal,
                cfg!(windows),
            )
        }
        _ => Vec::new(),
    };

    // Situação de cada item e do que saiu do pack.
    let game_dir = dirs.game_dir.clone();
    let items = plan.items.clone();
    let old = manifest.clone();
    let checked = blocking(move || check_disk(&game_dir, &items, &old, cfg!(windows))).await?;
    check_cancel(cancel)?;
    if options.on_modified == OnModified::Pause && !checked.modified.is_empty() {
        return Ok(Preparation::NeedsReview(checked.modified));
    }

    side.as_str().clone_into(&mut manifest.side);
    Ok(Preparation::Ready(Box::new(Run {
        dirs,
        items: plan.items,
        actions: checked.actions,
        renames: checked.renames,
        removals: checked.removals,
        progress,
        cancel,
        manifest,
        report: Report {
            skipped_side: plan.skipped_side,
            skipped_disabled: plan.skipped_disabled,
            skipped_player_tools: plan.skipped_player_tools,
            kept_unmarked,
            ..Report::default()
        },
        failed: plan.failed,
    })))
}

/// Tira do manifesto, sem apagar da instância, as configs que saíram do pack ao serem marcadas
/// como pessoais e desmarcadas na versão 1.1.2 ([`MaterializeOptions::unmarked`]): o arquivo da
/// instância pode ser o último exemplar. Devolve os caminhos. `ignore_case`: como em
/// [`check_disk`]; o que só mudou de maiúsculas ainda é do pack.
fn release_unmarked(
    manifest: &mut Manifest,
    game_dir: &Path,
    items: &[Item],
    personal: &PersonalConfigs,
    ignore_case: bool,
) -> Vec<String> {
    let spelled = |path: &str| {
        if ignore_case {
            path.to_lowercase()
        } else {
            path.to_owned()
        }
    };
    let wanted: BTreeSet<String> = items.iter().map(|item| spelled(&item.dest)).collect();
    let released: Vec<String> = manifest
        .files
        .iter()
        .filter(|(path, entry)| {
            entry.origin == EntryOrigin::Pack
                && !wanted.contains(&spelled(path))
                && personal.left_traces_of(path)
                // Sem conseguir olhar, vale que está: o que fica fora do manifesto não é apagado.
                && resolve_inside(game_dir, path)
                    .is_ok_and(|full| full.try_exists().unwrap_or(true))
        })
        .map(|(path, _)| path.clone())
        .collect();
    for path in &released {
        manifest.files.remove(path);
    }
    released
}

/// Resultado da conferência do disco.
#[derive(Debug)]
struct Checked {
    /// Ação por item, na ordem de `plan.items`.
    actions: Vec<Action>,
    /// Entradas do manifesto antigo que só mudaram de maiúsculas no nome.
    renames: Vec<Rename>,
    /// Entradas do manifesto antigo a remover (caminho), com o arquivo ainda no disco ou não.
    removals: Vec<String>,
    /// Arquivos alterados que seriam sobrescritos ou apagados.
    modified: Vec<ModifiedFile>,
}

/// Um arquivo cujo nome no pack só mudou de maiúsculas, num sistema que não as diferencia: é o
/// mesmo arquivo no disco, e apagar o nome antigo apagaria o novo.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rename {
    from: String,
    to: String,
}

/// As entradas do manifesto que não são mais destino exato de nenhum item, mas só diferem de um
/// deles nas maiúsculas.
fn find_renames(wanted: &BTreeSet<&str>, old: &Manifest) -> Vec<Rename> {
    let by_lowercase: BTreeMap<String, &str> = wanted
        .iter()
        .map(|dest| (dest.to_lowercase(), *dest))
        .collect();
    old.files
        .keys()
        .filter(|from| !wanted.contains(from.as_str()))
        .filter_map(|from| {
            let to = by_lowercase.get(&from.to_lowercase())?;
            Some(Rename {
                from: from.clone(),
                to: (*to).to_owned(),
            })
        })
        .collect()
}

/// A entrada do manifesto de `dest`, mesmo que ela ainda esteja com a grafia antiga
/// ([`Run::rename`] pode rodar depois).
fn recorded_mut<'a>(
    manifest: &'a mut Manifest,
    renames: &[Rename],
    dest: &str,
) -> Option<&'a mut ManifestEntry> {
    let key = if manifest.files.contains_key(dest) {
        dest
    } else {
        &renames.iter().find(|rename| rename.to == dest)?.from
    };
    manifest.files.get_mut(key)
}

/// Confere o disco. `ignore_case`: o sistema trata nomes que só diferem em maiúsculas como o
/// mesmo arquivo (o Windows).
fn check_disk(
    game_dir: &Path,
    items: &[Item],
    old: &Manifest,
    ignore_case: bool,
) -> Result<Checked> {
    let wanted: BTreeSet<&str> = items.iter().map(|item| item.dest.as_str()).collect();
    let renames = if ignore_case {
        find_renames(&wanted, old)
    } else {
        Vec::new()
    };
    let old_names: BTreeMap<&str, &str> = renames
        .iter()
        .map(|rename| (rename.to.as_str(), rename.from.as_str()))
        .collect();
    let mut actions = Vec::with_capacity(items.len());
    let mut modified = Vec::new();
    for item in items {
        let path = resolve_inside(game_dir, &item.dest)?;
        let recorded = old
            .files
            .get(&item.dest)
            .or_else(|| old.files.get(*old_names.get(item.dest.as_str())?));
        let metadata = read_metadata(&path)?;
        // Atalho: item igual no índice, arquivo igual ao registrado e, se ele vem do pack, a
        // origem também (com `preserve`, a origem não importa: o destino não é tocado).
        if let (Some(entry), Some(metadata)) = (recorded, &metadata)
            && entry.index_path == item.index_path
            && entry.index_hash == item.index_hash
            && entry.expected == item.expected_text()
            && unchanged_since_recorded(entry, metadata)
            && (item.preserve || pack_source_unchanged(item, entry))
        {
            actions.push(Action::Keep(Box::new(entry.clone())));
            continue;
        }
        if item.preserve && metadata.is_some() {
            actions.push(Action::Preserve);
            continue;
        }
        let state = disk_state(&path, item.expected.as_ref())?;
        if let (Some(sha256), Some(metadata)) = (state.sha256.clone(), &metadata) {
            let (matches, pack_source) = match pack_content(item) {
                Ok(Some(content)) => (content.sha256 == sha256, Some(content.source)),
                Ok(None) => (state.matches_expected, None),
                Err(error) => {
                    // A cópia tenta ler de novo e, se não der, o item vai para as falhas.
                    tracing::warn!(%error, "não foi possível conferir um arquivo do pack");
                    (false, None)
                }
            };
            if matches {
                actions.push(Action::Keep(Box::new(manifest_entry_for(
                    item,
                    sha256,
                    metadata,
                    pack_source,
                ))));
                continue;
            }
        }
        if state.exists {
            let changed = match (recorded, &state.sha256) {
                (Some(entry), Some(sha256)) => !entry.sha256.eq_ignore_ascii_case(sha256),
                _ => true,
            };
            // A mudança do jogo que já foi trazida para o pack deixa a instância igual à versão
            // do índice: não há o que revisar. Se a última cópia já não era a do índice (pack
            // editado por fora), a igualdade não prova isso: o jogo pode ter voltado o valor.
            let already_in_pack = state.matches_expected
                && recorded
                    .and_then(|entry| entry.pack_source)
                    .is_some_and(|source| !source.stale_index);
            if changed && !already_in_pack {
                modified.push(ModifiedFile {
                    path: item.dest.clone(),
                    action: ModifiedAction::Overwrite,
                    managed: recorded.is_some(),
                });
            }
        }
        actions.push(Action::Write);
    }
    let kept: BTreeSet<&str> = renames
        .iter()
        .map(|rename| rename.from.as_str())
        .chain(wanted)
        .collect();
    let removals = check_removals(game_dir, old, &kept, &mut modified)?;
    Ok(Checked {
        actions,
        renames,
        removals,
        modified,
    })
}

/// O que saiu do pack: as entradas do manifesto fora de `kept`. As que mudaram na instância
/// entram em `modified`.
fn check_removals(
    game_dir: &Path,
    old: &Manifest,
    kept: &BTreeSet<&str>,
    modified: &mut Vec<ModifiedFile>,
) -> Result<Vec<String>> {
    let mut removals = Vec::new();
    for (dest, entry) in &old.files {
        if kept.contains(dest.as_str()) {
            continue;
        }
        removals.push(dest.clone());
        let Ok(path) = resolve_inside(game_dir, dest) else {
            continue;
        };
        let Some(metadata) = read_metadata(&path)? else {
            continue;
        };
        let changed = if unchanged_since_recorded(entry, &metadata) {
            false
        } else if metadata.is_file() {
            let (_, hashes) = hash_file(&path).map_err(|e| Error::io("ler", &path, e))?;
            !entry.sha256.eq_ignore_ascii_case(&hashes.sha256)
        } else {
            true
        };
        if changed {
            modified.push(ModifiedFile {
                path: dest.clone(),
                action: ModifiedAction::Remove,
                managed: true,
            });
        }
    }
    Ok(removals)
}

/// Um download pronto para começar.
#[derive(Debug, Clone)]
struct PendingDownload {
    key: FileKey,
    request: DownloadRequest,
    origin: FileOrigin,
}

impl PendingDownload {
    /// Os cabeçalhos são os que a `warden-curseforge` pede para o endereço (item 5 do módulo).
    fn new(
        key: &FileKey,
        file: &MissingFile,
        url: Url,
        origin: FileOrigin,
        client: Option<&CurseforgeClient>,
    ) -> Self {
        let headers = client.and_then(|client| client.download_headers(&url).ok());
        let mut request = DownloadRequest::new(url, PathBuf::new());
        request.expected_hashes.push(file.expected.clone());
        request.headers = headers.unwrap_or_default();
        Self {
            key: key.clone(),
            request,
            origin,
        }
    }
}

/// Uma materialização em andamento: o que já foi feito fica em `manifest`, `report` e
/// `failed`, para o manifesto ser gravado mesmo se a operação parar no meio.
struct Run<'a> {
    dirs: &'a InstanceDirs,
    items: Vec<Item>,
    /// Ação por item, na ordem de `items`.
    actions: Vec<Action>,
    /// O que só mudou de maiúsculas no nome.
    renames: Vec<Rename>,
    /// O que saiu do pack.
    removals: Vec<String>,
    progress: &'a dyn ProgressSink,
    cancel: &'a CancellationToken,
    manifest: Manifest,
    report: Report,
    failed: Vec<FailedItem>,
}

/// Itens prontos para copiar (índice do item → arquivo de origem).
type Ready = BTreeMap<usize, PathBuf>;

/// Onde está o conteúdo dos itens a gravar.
struct Located {
    ready: Ready,
    /// Itens que ninguém buscou ainda.
    missing: Vec<usize>,
}

impl Run<'_> {
    /// O caminho de [`materialize`]: limpa, baixa e copia.
    async fn download_and_copy(
        &mut self,
        sources: &Sources,
        max_parallel_downloads: usize,
    ) -> Result<()> {
        // Como o packwiz-installer, remove antes dos downloads.
        self.clean().await?;
        let to_write = self.sort();
        let mut fetched = FetchedFiles::default();
        let Located { mut ready, missing } = self.locate(&to_write, &sources.cache, &fetched)?;
        let missing_files = self.missing_files(&missing, max_parallel_downloads);
        fetch_missing(sources, &missing_files, &mut fetched, self.cancel).await?;
        let after = self.locate(&missing, &sources.cache, &fetched)?;
        if !after.missing.is_empty() {
            return Err(Error::Internal("arquivo sem resposta da busca".to_owned()));
        }
        ready.extend(after.ready);
        self.copy(&to_write, &ready).await
    }

    /// O caminho de [`materialize_cached`], quando nada falta: limpa e copia.
    async fn clean_and_copy(&mut self, to_write: &[usize], ready: &Ready) -> Result<()> {
        self.clean().await?;
        self.copy(to_write, ready).await
    }

    /// Grava o manifesto, que reflete o que foi feito mesmo com cancelamento ou falhas, e
    /// fecha o relatório.
    fn finish(mut self, result: Result<()>) -> Result<Report> {
        self.report.manifest_written = self.manifest.save_if_changed(&self.dirs.state_dir)?;
        if !self.report.kept_unmarked.is_empty() {
            tracing::warn!(
                arquivos = ?self.report.kept_unmarked,
                "configs fora do pack, desmarcadas como pessoais numa versão anterior, ficam só no teste"
            );
        }
        result?;
        self.report.failed = self.failed;
        Ok(self.report)
    }

    /// Restos de uma cópia interrompida por queda do app, o que mudou de grafia e o que saiu do
    /// pack.
    async fn clean(&mut self) -> Result<()> {
        self.remove_temp_leftovers();
        self.rename();
        self.remove().await
    }

    fn remove_temp_leftovers(&self) {
        for item in &self.items {
            let Ok(path) = resolve_inside(&self.dirs.game_dir, &item.dest) else {
                continue;
            };
            let mut temp = path.into_os_string();
            temp.push(TEMP_SUFFIX);
            if let Err(error) = remove_if_exists(Path::new(&temp)) {
                tracing::warn!(%error, "não foi possível apagar um temporário da instância");
            }
        }
    }

    /// Passa para a grafia nova as entradas do manifesto e, no disco, os nomes. A entrada muda
    /// de chave numa vez só: um cancelamento depois daqui não deixa o arquivo sem dono.
    fn rename(&mut self) {
        for Rename { from, to } in &self.renames {
            if let Some(entry) = self.manifest.files.remove(from) {
                self.manifest.files.entry(to.clone()).or_insert(entry);
            }
            let game_dir = &self.dirs.game_dir;
            let (Ok(old), Ok(new)) = (resolve_inside(game_dir, from), resolve_inside(game_dir, to))
            else {
                continue;
            };
            match fs::rename(old, new) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                // O jogo acha o arquivo pelas duas grafias: não impede o teste.
                Err(error) => {
                    tracing::warn!(%error, caminho = to, "o arquivo ficou com a grafia antiga");
                }
            }
        }
    }

    /// Apaga o que saiu do pack. O que não pôde ser apagado entra nas falhas e continua no
    /// manifesto, para a próxima cópia tentar de novo.
    async fn remove(&mut self) -> Result<()> {
        for dest in &self.removals {
            check_cancel(self.cancel)?;
            let Ok(path) = resolve_inside(&self.dirs.game_dir, dest) else {
                self.manifest.files.remove(dest);
                continue;
            };
            match blocking(move || remove_file(&path)).await {
                Ok(removed) => {
                    if self.manifest.files.remove(dest).is_some() && removed {
                        self.report.removed += 1;
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, caminho = dest, "não foi possível apagar da instância");
                    self.failed.push(FailedItem {
                        path: dest.clone(),
                        name: file_name_of(dest).to_owned(),
                        reason: FailureReason::NotRemoved {
                            message: warden_core::error_chain(&error),
                        },
                    });
                }
            }
        }
        Ok(())
    }

    /// Registra os itens certos e os preservados e devolve os que precisam ser gravados. Não
    /// toca no disco.
    fn sort(&mut self) -> Vec<usize> {
        let mut to_write = Vec::new();
        for (index, (item, action)) in self.items.iter().zip(&self.actions).enumerate() {
            match action {
                Action::Keep(entry) => {
                    self.report.unchanged += 1;
                    if entry.pack_source.is_some_and(|source| source.stale_index) {
                        self.report.stale_index.push(item.index_path.clone());
                    }
                    self.manifest
                        .files
                        .insert(item.dest.clone(), entry.as_ref().clone());
                }
                Action::Preserve => {
                    self.report.preserved += 1;
                    // O conteúdo registrado continua o da última cópia; só o caminho no pack
                    // acompanha uma mudança de maiúsculas.
                    if let Some(entry) = recorded_mut(&mut self.manifest, &self.renames, &item.dest)
                        && entry.origin == item.origin()
                    {
                        entry.index_path.clone_from(&item.index_path);
                    }
                }
                Action::Write => to_write.push(index),
            }
        }
        self.progress
            .progress(Progress::items(0, Some(to_write.len() as u64)));
        to_write
    }

    /// Acha o conteúdo de cada item: no pack, no cache ou no que a busca respondeu. Só disco:
    /// o que falta buscar sai em [`Located::missing`].
    fn locate(
        &mut self,
        wanted: &[usize],
        cache: &DownloadCache,
        fetched: &FetchedFiles,
    ) -> Result<Located> {
        let mut ready = Ready::new();
        let mut missing = Vec::new();
        // Um metafile com dois destinos (`alias`) é um download só.
        let mut downloaded = BTreeSet::new();
        for &index in wanted {
            let item = &self.items[index];
            if let ItemSource::Pack { file } = &item.source {
                ready.insert(index, file.clone());
                continue;
            }
            let Some((key, file)) = item.remote() else {
                continue;
            };
            let answer = fetched.files.get(&key);
            if let Some(cached) = cache.find(&file.expected)? {
                ready.insert(index, cached.path);
                if matches!(answer, Some(FetchedFile::Obtained { from_network: true })) {
                    downloaded.insert(key);
                }
                continue;
            }
            match answer {
                None => {
                    if let RemoteSource::Url(url) = &key.source
                        && let Err(reason) = parse_url(url)
                    {
                        // Não há o que buscar: a falha não espera a rede.
                        self.failed.push(item.failed(reason));
                    } else {
                        missing.push(index);
                    }
                }
                // Buscar de novo poderia nunca acabar.
                Some(FetchedFile::Obtained { .. }) => {
                    self.failed.push(item.failed(FailureReason::DownloadFailed {
                        message: "o arquivo baixado não está mais no cache de downloads".to_owned(),
                        retryable: true,
                    }));
                }
                Some(FetchedFile::Blocked { page_url }) => {
                    if let ItemSource::Curseforge { project, file: id } = item.source {
                        self.report.blocked.push(BlockedFile {
                            metafile: item.index_path.clone(),
                            name: item.name.clone(),
                            file_name: item.file_name.clone(),
                            project_id: u64::from(project),
                            file_id: u64::from(id),
                            page_url: page_url.clone(),
                            hash_format: file.expected.format.to_string(),
                            hash: file.expected.value,
                        });
                    }
                }
                Some(FetchedFile::Failed(reason)) => {
                    self.failed.push(item.failed(reason.clone()));
                }
            }
        }
        self.report.downloaded += u32::try_from(downloaded.len()).unwrap_or(u32::MAX);
        Ok(Located { ready, missing })
    }

    /// Os itens que faltam, no formato de [`fetch_missing`].
    fn missing_files(&self, missing: &[usize], max_parallel_downloads: usize) -> MissingFiles {
        MissingFiles {
            files: missing
                .iter()
                .filter_map(|&index| self.items[index].remote())
                .collect(),
            max_parallel_downloads,
        }
    }

    /// Copia os itens prontos, até [`MAX_PARALLEL_COPIES`] ao mesmo tempo. Só volta quando
    /// nenhuma cópia está em andamento, mesmo com cancelamento ou erro: quem chama grava o
    /// manifesto em seguida, com tudo o que chegou à instância.
    async fn copy(&mut self, to_write: &[usize], ready: &Ready) -> Result<()> {
        let total = to_write.len() as u64;
        let mut done = 0_u64;
        // Com dados próprios: um iterador que empresta de `ready`, vivo durante as esperas, faz o
        // futuro deixar de ser `Send` para quem o usa em `tokio::spawn` ou num comando do Tauri.
        let queue: Vec<(usize, PathBuf)> = to_write
            .iter()
            .filter_map(|&index| Some((index, ready.get(&index)?.clone())))
            .collect();
        let mut queue = queue.into_iter().peekable();
        let mut tasks = JoinSet::new();
        // Destinos em gravação. Dois itens que só diferem nas maiúsculas são o mesmo arquivo no
        // Windows, com o mesmo temporário: um espera o outro.
        let mut busy = BTreeSet::new();
        // As cópias terminam fora de ordem; o relatório fica na ordem dos itens.
        let mut stale = BTreeSet::new();
        let mut failures = BTreeMap::new();
        let mut stopped = None;
        loop {
            while stopped.is_none() && tasks.len() < MAX_PARALLEL_COPIES {
                if self.cancel.is_cancelled() {
                    stopped = Some(Error::Cancelled);
                    break;
                }
                let free = |(index, _): &(usize, PathBuf)| {
                    !busy.contains(&self.items[*index].dest.to_lowercase())
                };
                let Some((index, source)) = queue.next_if(free) else {
                    break;
                };
                let item = self.items[index].clone();
                busy.insert(item.dest.to_lowercase());
                let game_dir = self.dirs.game_dir.clone();
                let token = self.cancel.clone();
                tasks.spawn(async move {
                    let copied =
                        blocking(move || install_file(&game_dir, &item, &source, &token)).await;
                    (index, copied)
                });
            }
            let Some(joined) = tasks.join_next().await else {
                break;
            };
            let (index, copied) = match joined {
                Ok(value) => value,
                Err(error) => {
                    stopped = Some(Error::Internal(format!("tarefa de cópia: {error}")));
                    continue;
                }
            };
            let item = &self.items[index];
            busy.remove(&item.dest.to_lowercase());
            match copied {
                Ok(entry) => {
                    if entry.pack_source.is_some_and(|source| source.stale_index) {
                        stale.insert(index);
                    }
                    self.manifest.files.insert(item.dest.clone(), entry);
                    self.report.written += 1;
                }
                Err(Error::Cancelled) => {
                    stopped = Some(Error::Cancelled);
                    continue;
                }
                Err(error) => {
                    failures.insert(index, item.failed(io_reason(&error)));
                }
            }
            done += 1;
            self.progress.progress(Progress::items(done, Some(total)));
        }
        self.failed.extend(failures.into_values());
        self.report.stale_index.extend(
            stale
                .into_iter()
                .map(|index| self.items[index].index_path.clone()),
        );
        stopped.map_or(Ok(()), Err)
    }
}

/// Apaga um arquivo que saiu do pack, com novas tentativas se outro programa o segura. Ausente
/// conta como apagado. `false`: há uma pasta no lugar; ela não é do Warden e fica.
fn remove_file(path: &Path) -> Result<bool> {
    match remove_file_with_retry(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(_) if path.is_dir() => Ok(false),
        Err(error) => Err(Error::io("apagar", path, error)),
    }
}

/// Lê o endereço de um metafile.
fn parse_url(url: &str) -> std::result::Result<Url, FailureReason> {
    Url::parse(url).map_err(|error| FailureReason::InvalidMetafile {
        message: format!("endereço inválido: {error}"),
    })
}

/// Resolve os arquivos da CurseForge que não estão no cache: em lote, sem gravar o endereço.
async fn resolve_curseforge(
    sources: &Sources,
    wanted: &[(&FileKey, &MissingFile, FileRef)],
    downloads: &mut Vec<PendingDownload>,
    fetched: &mut FetchedFiles,
    cancel: &CancellationToken,
) -> Result<()> {
    let Some(client) = sources
        .curseforge
        .as_ref()
        .filter(|client| client.has_key())
    else {
        for (key, ..) in wanted {
            fetched.fail((*key).clone(), FailureReason::CurseforgeKeyMissing);
        }
        return Ok(());
    };
    let refs: Vec<FileRef> = wanted.iter().map(|&(.., file_ref)| file_ref).collect();
    let distributions = match client.distribution(&refs, Some(cancel)).await {
        Ok(distributions) => distributions,
        Err(warden_curseforge::Error::Http(warden_http::Error::Cancelled)) => {
            return Err(Error::Cancelled);
        }
        Err(error) => {
            let reason = curseforge_reason(&error);
            for (key, ..) in wanted {
                fetched.fail((*key).clone(), reason.clone());
            }
            return Ok(());
        }
    };
    for (&(key, file, file_ref), distribution) in wanted.iter().zip(distributions) {
        match distribution.distribution {
            Distribution::Allowed { url } => {
                let Ok(parsed) = Url::parse(&url) else {
                    let reason = FailureReason::CurseforgeUnavailable {
                        message: "a CurseForge devolveu um endereço inválido".to_owned(),
                        retryable: false,
                    };
                    fetched.fail(key.clone(), reason);
                    continue;
                };
                let origin = FileOrigin::curseforge(file_ref.mod_id, file_ref.file_id);
                downloads.push(PendingDownload::new(
                    key,
                    file,
                    parsed,
                    origin,
                    Some(client),
                ));
            }
            Distribution::Blocked { page_url } => {
                fetched
                    .files
                    .insert(key.clone(), FetchedFile::Blocked { page_url });
            }
            Distribution::Missing => {
                fetched.fail(key.clone(), FailureReason::CurseforgeFileMissing);
            }
        }
    }
    Ok(())
}

fn curseforge_reason(error: &warden_curseforge::Error) -> FailureReason {
    match error {
        warden_curseforge::Error::KeyMissing => FailureReason::CurseforgeKeyMissing,
        warden_curseforge::Error::KeyInvalid { .. } => FailureReason::CurseforgeKeyInvalid,
        warden_curseforge::Error::FileNotFound { .. }
        | warden_curseforge::Error::ModNotFound { .. } => FailureReason::CurseforgeFileMissing,
        other => FailureReason::CurseforgeUnavailable {
            message: other.to_string(),
            retryable: other.retryable(),
        },
    }
}

/// Roda os downloads com no máximo `max_parallel` ao mesmo tempo e guarda a resposta de cada
/// um em `fetched`.
async fn run_downloads(
    sources: &Sources,
    max_parallel: usize,
    downloads: Vec<PendingDownload>,
    fetched: &mut FetchedFiles,
    cancel: &CancellationToken,
) -> Result<()> {
    // Os downloads rodam em tarefas filhas, que não têm a trava do pack de quem as cria
    // (ADR-0078): o aviso sai daqui. Com tudo no cache não há rede.
    if !downloads.is_empty() {
        warden_core::lock_watch::waiting(
            warden_core::lock_watch::Wait::Network,
            "instance.downloads",
        );
    }
    let semaphore = Arc::new(Semaphore::new(max_parallel.max(1)));
    let mut tasks = JoinSet::<DownloadOutcome>::new();
    for pending in downloads {
        let semaphore = Arc::clone(&semaphore);
        let http = sources.http.clone();
        let cache = Arc::clone(&sources.cache);
        let token = cancel.clone();
        tasks.spawn(async move {
            let _permit = semaphore.acquire_owned().await;
            let url = pending.request.url.to_string();
            let result = cache
                .download(
                    &http,
                    pending.request,
                    &pending.origin,
                    &NoProgress,
                    Some(&token),
                )
                .await;
            (pending.key, url, result)
        });
    }
    collect_downloads(tasks, fetched, cancel).await
}

/// Resultado de uma tarefa de download: arquivo, endereço e resultado.
type DownloadOutcome = (FileKey, String, Result<Fetched>);

/// Recolhe os downloads conforme terminam. Ao ver o cancelamento, aborta os que faltam e
/// devolve [`Error::Cancelled`].
async fn collect_downloads(
    mut tasks: JoinSet<DownloadOutcome>,
    fetched: &mut FetchedFiles,
    cancel: &CancellationToken,
) -> Result<()> {
    let mut cancelled = false;
    let mut aborted = false;
    while let Some(joined) = tasks.join_next().await {
        let (key, url, result) = match joined {
            Ok(value) => value,
            // Abortada por nós depois do cancelamento: é cancelamento. Pânico segue interno.
            Err(error) if error.is_cancelled() && aborted => continue,
            Err(error) => return Err(Error::Internal(format!("tarefa de download: {error}"))),
        };
        match result {
            Ok(file) => {
                let from_network = file.from_network;
                fetched
                    .files
                    .insert(key, FetchedFile::Obtained { from_network });
            }
            Err(Error::Http(warden_http::Error::Cancelled) | Error::Cancelled) => cancelled = true,
            Err(error) => {
                let mut message = error.to_string();
                if matches!(key.source, RemoteSource::Curseforge { .. }) {
                    // O endereço da CurseForge não vai para mensagens (termos da API).
                    message = message.replace(&url, "[endereço da CurseForge]");
                }
                let retryable = error.retryable();
                fetched.fail(key, FailureReason::DownloadFailed { message, retryable });
            }
        }
        if cancel.is_cancelled() && !aborted {
            cancelled = true;
            aborted = true;
            tasks.abort_all();
        }
    }
    if cancelled {
        return Err(Error::Cancelled);
    }
    Ok(())
}

fn io_reason(error: &Error) -> FailureReason {
    match error {
        Error::Core(warden_core::CoreError::PathOutsideRoot { .. }) => FailureReason::UnsafePath {
            message: error.to_string(),
        },
        Error::CachedFileUnusable { .. } => FailureReason::DownloadFailed {
            message: error.to_string(),
            retryable: true,
        },
        other => FailureReason::Io {
            message: warden_core::error_chain(other),
        },
    }
}

/// Copia `source` para o destino do item, atomicamente, conferindo o hash. Devolve a entrada
/// do manifesto.
fn install_file(
    game_dir: &Path,
    item: &Item,
    source: &Path,
    cancel: &CancellationToken,
) -> Result<ManifestEntry> {
    let destination = resolve_inside(game_dir, &item.dest)?;
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io("criar a pasta", parent, e))?;
    }
    let mut temp = destination.clone().into_os_string();
    temp.push(TEMP_SUFFIX);
    let temp = PathBuf::from(temp);
    let from_cache = !matches!(item.source, ItemSource::Pack { .. });
    let unusable = |problem| Error::CachedFileUnusable {
        problem,
        expected: item.expected_text(),
    };
    // De antes da cópia: uma edição no meio dela é vista na próxima materialização.
    let copied = fs::metadata(source)
        .map_err(|e| Error::io("ler", source, e))
        .and_then(|metadata| {
            let copy = copy_checking(source, &temp, item.expected.as_ref(), cancel)?;
            Ok((metadata, copy))
        });
    let (source_metadata, CheckedCopy { sha256, matches }) = match copied {
        // Outro item com o mesmo arquivo viu que ele estava estragado e o tirou do cache.
        Err(Error::Io {
            path,
            source: error,
            ..
        }) if from_cache && path == source && error.kind() == io::ErrorKind::NotFound => {
            return Err(unusable("não está mais lá"));
        }
        other => other?,
    };
    let pack_source = match (&item.source, matches) {
        (ItemSource::Pack { .. }, _) => Some(PackSource {
            size: source_metadata.len(),
            modified_ns: modified_ns(&source_metadata),
            stale_index: !matches,
        }),
        (_, true) => None,
        (_, false) => {
            remove_if_exists(&temp)?;
            if let Err(error) = evict(source) {
                tracing::warn!(%error, "não foi possível tirar um arquivo estragado do cache");
            }
            return Err(unusable("não confere com o hash esperado"));
        }
    };
    if let Err(error) = rename_with_retry(&temp, &destination) {
        let _ = remove_if_exists(&temp);
        return Err(Error::io("renomear para", destination, error));
    }
    let metadata = fs::metadata(&destination).map_err(|e| Error::io("ler", &destination, e))?;
    Ok(manifest_entry_for(item, sha256, &metadata, pack_source))
}

fn check_cancel(cancel: &CancellationToken) -> Result<()> {
    if cancel.is_cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

/// Roda trabalho de disco fora do executor assíncrono.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| Error::Internal(format!("tarefa de disco: {error}")))?
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    fn pack(versions: &[(&str, &str)]) -> PackManifest {
        let mut text = String::from(
            "name = \"T\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"\"\n\n[versions]\n",
        );
        for (key, value) in versions {
            let _ = writeln!(text, "{key} = \"{value}\"");
        }
        PackManifest::parse(&text).unwrap().value
    }

    #[test]
    fn requisito_com_versao_exata_do_loader() {
        let requirement =
            game_requirement(&pack(&[("minecraft", "1.20.1"), ("fabric", "0.16.5")])).unwrap();
        assert_eq!(requirement.minecraft, "1.20.1");
        assert_eq!(
            requirement.loader,
            Some(LoaderRequirement {
                loader: "fabric".to_owned(),
                version: "0.16.5".to_owned()
            })
        );
        let forge =
            game_requirement(&pack(&[("minecraft", "1.7.10"), ("forge", "10.13.4.1614")])).unwrap();
        assert_eq!(forge.loader.unwrap().version, "10.13.4.1614");
        let vanilla = game_requirement(&pack(&[("minecraft", "26.1")])).unwrap();
        assert_eq!(vanilla.loader, None);
    }

    #[test]
    fn requisito_recusa_versao_nao_exata_e_dois_loaders() {
        for version in [
            "",
            " ",
            "latest",
            "Recommended",
            "[47,)",
            "47.*",
            "stable",
            "x",
        ] {
            let error = game_requirement(&pack(&[("minecraft", "1.20.1"), ("forge", version)]))
                .unwrap_err();
            assert!(
                matches!(error, Error::LoaderVersionNotExact { .. }),
                "{version:?}: {error:?}"
            );
        }
        let error = game_requirement(&pack(&[
            ("minecraft", "1.20.1"),
            ("forge", "47.3.0"),
            ("fabric", "0.16.5"),
        ]))
        .unwrap_err();
        assert!(
            matches!(error, Error::LoaderAmbiguous { loaders } if loaders == ["fabric", "forge"])
        );
        let error = game_requirement(&pack(&[("fabric", "0.16.5")])).unwrap_err();
        assert!(matches!(error, Error::MinecraftVersionMissing));
    }

    #[test]
    fn lado_do_item() {
        assert_eq!(InstallSide::Client.wants(&Side::Unset), Some(true));
        assert_eq!(InstallSide::Client.wants(&Side::Both), Some(true));
        assert_eq!(InstallSide::Client.wants(&Side::Client), Some(true));
        assert_eq!(InstallSide::Client.wants(&Side::Server), Some(false));
        assert_eq!(InstallSide::Server.wants(&Side::Client), Some(false));
        assert_eq!(InstallSide::Server.wants(&Side::Server), Some(true));
        assert_eq!(InstallSide::Client.wants(&Side::Other("x".into())), None);
    }

    /// Um item do próprio pack, com o conteúdo dado, e a entrada que ele teria no manifesto.
    fn pack_item(root: &Path, dest: &str, contents: &str) -> Item {
        let file = root.join("pack").join(dest);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, contents).unwrap();
        let hash = warden_packwiz::hash::hash_bytes(HashFormat::Sha256, contents.as_bytes());
        Item {
            index_path: dest.to_owned(),
            index_hash: hash.clone(),
            name: dest.to_owned(),
            file_name: file_name_of(dest).to_owned(),
            dest: dest.to_owned(),
            preserve: false,
            expected: Some(ExpectedHash::new(HashFormat::Sha256, &hash)),
            source: ItemSource::Pack { file },
        }
    }

    /// Instância com `config/JEI.toml` copiado do pack. No Linux, um link físico faz o papel do
    /// Windows: `config/jei.toml` é o mesmo arquivo.
    fn respelled_instance(root: &Path) -> (PathBuf, Manifest) {
        let game_dir = root.join("minecraft");
        fs::create_dir_all(game_dir.join("config")).unwrap();
        let old = pack_item(root, "config/JEI.toml", "a = 1\n");
        let cancel = CancellationToken::new();
        let ItemSource::Pack { file } = &old.source else {
            unreachable!()
        };
        let entry = install_file(&game_dir, &old, file, &cancel).unwrap();
        #[cfg(not(windows))]
        fs::hard_link(
            game_dir.join("config/JEI.toml"),
            game_dir.join("config/jei.toml"),
        )
        .unwrap();
        let mut manifest = Manifest::default();
        manifest.files.insert(old.dest, entry);
        (game_dir, manifest)
    }

    /// instance-5: a mudança só de maiúsculas não apaga o arquivo nem pede revisão, com o mesmo
    /// conteúdo ou com outro; o que o jogo mudou continua pedindo.
    #[test]
    fn mudanca_so_de_maiusculas_nao_apaga_nem_pede_revisao() {
        let root = crate::test_support::temp_dir();
        let (game_dir, manifest) = respelled_instance(root.path());
        let rename = Rename {
            from: "config/JEI.toml".to_owned(),
            to: "config/jei.toml".to_owned(),
        };
        let same = pack_item(root.path(), "config/jei.toml", "a = 1\n");
        let checked = check_disk(&game_dir, &[same], &manifest, true).unwrap();
        assert!(matches!(checked.actions[..], [Action::Keep(_)]));
        assert_eq!(checked.renames, std::slice::from_ref(&rename));
        assert!(checked.removals.is_empty() && checked.modified.is_empty());

        let edited = pack_item(root.path(), "config/jei.toml", "a = 2\n");
        let items = [edited];
        let checked = check_disk(&game_dir, &items, &manifest, true).unwrap();
        assert!(matches!(checked.actions[..], [Action::Write]));
        assert_eq!(checked.renames, [rename]);
        assert!(checked.removals.is_empty() && checked.modified.is_empty());

        fs::write(game_dir.join("config/jei.toml"), "a = 3 # jogo\n").unwrap();
        let checked = check_disk(&game_dir, &items, &manifest, true).unwrap();
        assert_eq!(checked.modified.len(), 1);
        assert_eq!(checked.modified[0].path, "config/jei.toml");
        assert_eq!(checked.modified[0].action, ModifiedAction::Overwrite);
        assert!(checked.modified[0].managed);
    }

    /// Onde maiúsculas diferenciam arquivos (Linux), o nome antigo sai como qualquer outro; e um
    /// destino que continua no pack nunca vira renomeação.
    /// pa-28: no Windows, a config que só mudou de maiúsculas no pack ainda é dele.
    #[test]
    fn config_desmarcada_compara_as_maiusculas_como_o_sistema() {
        let dir = crate::test_support::temp_dir();
        let (game_dir, manifest) = respelled_instance(dir.path());
        let item = pack_item(dir.path(), "config/jei.toml", "a = 1\n");
        let old: Vec<String> = manifest.files.keys().cloned().collect();
        let mut personal = PersonalConfigs::load(&dir.path().join("personal")).unwrap();
        personal.mark(&old[0]).unwrap();
        personal.store(&old[0], b"a = 1").unwrap();
        personal.unmark(&old[0]).unwrap();
        for (ignore_case, expected) in [(true, Vec::new()), (false, old)] {
            let mut manifest = manifest.clone();
            let items = std::slice::from_ref(&item);
            let released =
                release_unmarked(&mut manifest, &game_dir, items, &personal, ignore_case);
            assert_eq!(released, expected);
            assert_eq!(manifest.files.is_empty(), !ignore_case);
        }
    }

    #[test]
    fn nomes_diferentes_continuam_diferentes() {
        let root = crate::test_support::temp_dir();
        let (game_dir, manifest) = respelled_instance(root.path());
        let new = pack_item(root.path(), "config/jei.toml", "a = 1\n");
        let checked = check_disk(&game_dir, std::slice::from_ref(&new), &manifest, false).unwrap();
        assert_eq!(checked.removals, ["config/JEI.toml"]);
        assert!(checked.renames.is_empty());

        let old = pack_item(root.path(), "config/JEI.toml", "a = 1\n");
        let checked = check_disk(&game_dir, &[old, new], &manifest, true).unwrap();
        assert!(checked.renames.is_empty() && checked.removals.is_empty());
    }

    /// Cancelar logo depois da renomeação deixa a entrada na grafia nova: o arquivo continua
    /// sendo do Warden.
    #[tokio::test]
    async fn renomeacao_cancelada_nao_perde_a_entrada() {
        let root = crate::test_support::temp_dir();
        let (game_dir, manifest) = respelled_instance(root.path());
        let items = vec![pack_item(root.path(), "config/jei.toml", "a = 2\n")];
        let mut checked = check_disk(&game_dir, &items, &manifest, true).unwrap();
        checked.removals.push("config/outro.toml".to_owned());
        let entry = manifest.files["config/JEI.toml"].clone();
        let dirs = InstanceDirs {
            game_dir,
            state_dir: root.path().join("state"),
        };
        let cancel = CancellationToken::new();
        cancel.cancel();
        let mut run = Run {
            dirs: &dirs,
            items,
            actions: checked.actions,
            renames: checked.renames,
            removals: checked.removals,
            progress: &NoProgress,
            cancel: &cancel,
            manifest,
            report: Report::default(),
            failed: Vec::new(),
        };
        let result = run.clean().await;
        assert!(matches!(result, Err(Error::Cancelled)));
        assert!(run.finish(result).is_err());
        let saved = Manifest::load(&dirs.state_dir).unwrap();
        assert_eq!(
            saved.files,
            BTreeMap::from([("config/jei.toml".to_owned(), entry)])
        );
        assert!(dirs.game_dir.join("config/jei.toml").is_file());
    }

    fn key() -> FileKey {
        FileKey {
            index_path: "mods/a.pw.toml".to_owned(),
            expected: "sha1:00".to_owned(),
            source: RemoteSource::Url("https://exemplo.invalid/a.jar".to_owned()),
        }
    }

    /// A corrida de CA-T22-01: um download termina depois do cancelamento enquanto outro ainda
    /// não terminou (esperando a vez no semáforo, ou acordado pelo cancelamento mas ainda não
    /// executado). A coleta vê o cancelamento e aborta o outro; o `JoinError` dessa tarefa
    /// abortada é cancelamento, não erro interno.
    #[tokio::test]
    async fn cancelar_com_download_pendente_devolve_cancelado() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let mut tasks = JoinSet::<DownloadOutcome>::new();
        tasks.spawn(async { (key(), String::new(), Err(Error::Cancelled)) });
        tasks.spawn(async {
            std::future::pending::<()>().await;
            unreachable!()
        });
        let mut fetched = FetchedFiles::default();
        let error = collect_downloads(tasks, &mut fetched, &cancel)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Cancelled), "{error:?}");
        assert!(fetched.files.is_empty());
    }

    /// Uma tarefa que entra em pânico continua sendo erro interno, mesmo com o cancelamento.
    #[tokio::test]
    async fn panico_de_download_continua_erro_interno() {
        for cancelled in [false, true] {
            let cancel = CancellationToken::new();
            if cancelled {
                cancel.cancel();
            }
            let mut tasks = JoinSet::<DownloadOutcome>::new();
            tasks.spawn(async { panic!("download quebrou") });
            let error = collect_downloads(tasks, &mut FetchedFiles::default(), &cancel)
                .await
                .unwrap_err();
            assert!(matches!(error, Error::Internal(_)), "{error:?}");
        }
    }

    /// instance-9: a cópia só relê o arquivo gravado quando o hash esperado é o murmur2, e
    /// continua conferindo todos os formatos.
    #[test]
    fn copia_so_rele_o_arquivo_para_o_murmur2() {
        use crate::downloads::COPIES_REREAD;

        let root = crate::test_support::temp_dir();
        let game_dir = root.path().join("minecraft");
        let cancel = CancellationToken::new();
        let contents = "conteudo de um jar\n";
        let sha256 = warden_packwiz::hash::hash_bytes(HashFormat::Sha256, contents.as_bytes());
        let mut item = pack_item(root.path(), "mods/a.jar", contents);
        let ItemSource::Pack { file } = item.source.clone() else {
            unreachable!()
        };
        let formats = HashFormat::ALL.into_iter().map(Some).chain([None]);
        for format in formats {
            let hash = |data: &str| {
                format.map(|format| {
                    let value = warden_packwiz::hash::hash_bytes(format, data.as_bytes());
                    ExpectedHash::new(format, value)
                })
            };
            COPIES_REREAD.set(0);
            item.expected = hash(contents);
            let entry = install_file(&game_dir, &item, &file, &cancel).unwrap();
            assert_eq!(entry.sha256, sha256, "{format:?}");
            assert_eq!(
                entry.pack_source.map(|source| source.stale_index),
                Some(false)
            );
            let rereads = usize::from(format == Some(HashFormat::Murmur2));
            assert_eq!(COPIES_REREAD.get(), rereads, "{format:?}");

            item.expected = hash("outro conteudo");
            let entry = install_file(&game_dir, &item, &file, &cancel).unwrap();
            let stale = entry.pack_source.map(|source| source.stale_index);
            assert_eq!(stale, Some(format.is_some()), "{format:?}");
        }
    }

    /// `pb-25`: a config "Não substituir se o jogador já tiver" que só mudou de maiúsculas fica
    /// registrada com o caminho novo do pack, nas duas ordens em que a cópia trabalha, e também
    /// quando uma versão anterior já tinha trocado só a chave.
    #[tokio::test]
    async fn preservado_que_mudou_de_maiusculas_fica_com_o_caminho_novo() {
        const OLD: &str = "config/JEI.toml";
        const NEW: &str = "config/jei.toml";
        for (sort_first, key) in [(false, OLD), (true, OLD), (true, NEW)] {
            let root = crate::test_support::temp_dir();
            let (game_dir, mut manifest) = respelled_instance(root.path());
            let entry = manifest.files.remove(OLD).unwrap();
            manifest.files.insert(key.to_owned(), entry.clone());
            fs::write(game_dir.join(NEW), "a = 3 # jogo\n").unwrap();
            let mut item = pack_item(root.path(), NEW, "a = 2\n");
            item.preserve = true;
            let items = vec![item];
            let checked = check_disk(&game_dir, &items, &manifest, true).unwrap();
            assert!(matches!(checked.actions[..], [Action::Preserve]));
            let dirs = InstanceDirs {
                game_dir,
                state_dir: root.path().join("state"),
            };
            let mut run = Run {
                dirs: &dirs,
                items,
                actions: checked.actions,
                renames: checked.renames,
                removals: checked.removals,
                progress: &NoProgress,
                cancel: &CancellationToken::new(),
                manifest,
                report: Report::default(),
                failed: Vec::new(),
            };
            if sort_first {
                assert!(run.sort().is_empty());
                run.clean().await.unwrap();
            } else {
                run.clean().await.unwrap();
                assert!(run.sort().is_empty());
            }
            let report = run.finish(Ok(())).unwrap();
            assert_eq!(report.preserved, 1);
            // Só o caminho no pack muda: o conteúdo registrado continua o da última cópia.
            let expected = ManifestEntry {
                index_path: NEW.to_owned(),
                ..entry
            };
            let saved = Manifest::load(&dirs.state_dir).unwrap();
            assert_eq!(
                saved.files,
                BTreeMap::from([(NEW.to_owned(), expected)]),
                "sort antes: {sort_first}, chave: {key}"
            );
            assert_eq!(
                fs::read_to_string(dirs.game_dir.join(NEW)).unwrap(),
                "a = 3 # jogo\n"
            );
        }
    }
}
