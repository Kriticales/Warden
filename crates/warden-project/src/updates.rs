//! Atualizações dos mods (SPEC T10; CA-T10-01 a CA-T10-04).
//!
//! Um único produtor ([`check`]) calcula o estado de cada item; a lista, os contadores e a
//! revisão leem desse mesmo [`ModUpdateReport`] (R4 §2.4). O Modrinth é consultado em lote para o
//! pack inteiro (`POST /version_files` e `POST /version_files/update`: duas requisições para
//! até mil mods, e mais uma do segundo tipo por conjunto de loaders dos resource packs, shaders
//! e datapacks, que não são os do pack); a CurseForge, em dois lotes (projetos e arquivos novos).
//!
//! Regras que valem para todas as fontes:
//! - falha de rede, chave ausente ou recusada nunca vira "Em dia" (CA-T10-04): o item fica em
//!   "Não foi possível verificar", com o motivo, ou em "Não verificado" quando nem foi tentado;
//! - item fixado (`pin = true`), arquivo local e link direto não são consultados;
//! - só estáveis: beta e alfa mais novos não são oferecidos (CA-T10-03). Uma versão mais antiga
//!   que a instalada também nunca é oferecida;
//! - nada é gravado por [`check`] nem por [`plan`]; [`apply`] grava tudo numa transação só
//!   (um `packwiz refresh`) e, quando pedido, cria antes um ponto de segurança.
//!
//! Cada operação é a sequência de etapas que usam **ou** o disco **ou** a rede (ADR-0078), para o
//! app só segurar a trava do pack nas de disco: [`read_check`], [`run_check`] e [`reconcile`];
//! [`read_plan`] e [`run_plan`]; [`read_updates`], [`fetch_updates`] e [`write_updates`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};
use warden_core::CancellationToken;
use warden_curseforge::{
    CurseforgeClient, File as CfFile, HashAlgo, ModLoaderType, RelationType, ReleaseType,
};
use warden_modrinth::{
    DependencyType, HashAlgorithm, ModrinthClient, UpdateFilter, Version, VersionFilter,
    VersionType,
};
use warden_packwiz::{CurseForgeFile, HashFormat, Loader, Metafile, ModrinthFile, Side, read_pack};
use warden_packwiz_cli::Packwiz;
use warden_versioning::{Identity, Moment, PackRepo, SafetyReason};

use crate::inventory::{
    InventoryItem, ItemKind, ItemSource, ItemState, Scan, modrinth_projects, readable_file_version,
    scan,
};
use crate::transaction::PackTransaction;
use crate::{Error, ProjectErrorCode as Code, Result};

/// Quantas versões "do meio" entram nas novidades de um item.
const CHANGELOG_LIMIT: usize = 10;

/// Estado de um item na verificação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum UpdateStatus {
    /// A versão instalada é a mais nova compatível com o pack.
    UpToDate,
    /// Há uma versão mais nova (em [`UpdateItem::new_version`]).
    Available,
    /// Nunca foi consultado (por exemplo, a CurseForge sem chave).
    NotChecked,
    /// A consulta falhou; o motivo está em [`UpdateItem::reason`].
    Failed,
    /// Arquivo local ou link direto: não há onde consultar.
    NotApplicable,
    /// Versão fixada: não é consultada nem entra em "Atualizar todos".
    Pinned,
}

/// Por que um item ficou sem resultado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum UpdateReason {
    /// Sem conexão, tempo esgotado, limite de requisições ou servidor fora do ar.
    Offline,
    /// Falta a chave da CurseForge (Configurações → Chaves e contas).
    KeyMissing,
    /// A CurseForge recusou a chave.
    KeyInvalid,
    /// A fonte respondeu algo que o Warden não entendeu ou recusou o pedido.
    Service,
    /// O Modrinth não conhece o arquivo exato do pack (hash desconhecido).
    FileUnknown,
    /// O projeto ou o arquivo não está mais na plataforma.
    Removed,
    /// O `.pw.toml` usa um hash que a consulta em lote não aceita (só `sha1` e `sha512`).
    HashUnsupported,
}

/// Canal de uma versão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum UpdateChannel {
    /// Estável.
    Release,
    /// Beta.
    Beta,
    /// Alfa.
    Alpha,
}

/// A versão que o item pode receber.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct NewVersion {
    /// ID da versão (Modrinth) ou do arquivo (CurseForge). Volta em [`UpdateSelection`].
    pub id: String,
    /// Número legível.
    pub number: String,
    /// Canal.
    pub channel: UpdateChannel,
    /// Data de publicação (RFC 3339), quando a fonte informa.
    pub published: Option<String>,
}

/// Uma linha do relatório.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateItem {
    /// Chave estável do item (`modrinth:<projeto>`, `curseforge:<projeto>` ou `path:<caminho>`).
    pub key: String,
    /// Caminho do `.pw.toml` (ou do arquivo) relativo à pasta do pack.
    pub path: String,
    /// Nome legível.
    pub name: String,
    /// Fonte.
    pub source: ItemSource,
    /// Estado.
    pub status: UpdateStatus,
    /// ID da versão instalada quando foi consultado; a interface só confia no resultado se ele
    /// ainda for o do item (o pack pode ter mudado depois).
    pub current_id: Option<String>,
    /// Versão instalada, legível.
    pub current: Option<String>,
    /// Publicação da versão instalada (RFC 3339), quando a verificação a conhece (o Modrinth):
    /// a nota de saúde conta o mod sem versão nova há muitos meses (D-08).
    #[specta(optional)]
    pub current_published: Option<String>,
    /// A versão nova, quando `status` é `available`.
    pub new_version: Option<NewVersion>,
    /// Motivo, quando `status` é `failed` ou `notChecked`.
    pub reason: Option<UpdateReason>,
    /// Detalhe técnico do erro, sem segredos.
    pub detail: Option<String>,
}

/// O relatório do pack inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ModUpdateReport {
    /// Quando a verificação terminou (RFC 3339).
    pub checked_at: String,
    /// Um item por linha da lista de Mods que pode ser consultada, na ordem do inventário.
    pub items: Vec<UpdateItem>,
    /// Quantos itens têm atualização disponível.
    pub available: u32,
}

impl ModUpdateReport {
    fn new(items: Vec<UpdateItem>) -> Self {
        Self {
            checked_at: Moment::now_utc().rfc3339(),
            available: count_available(&items),
            items,
        }
    }

    /// O item de um caminho.
    #[must_use]
    pub fn item(&self, path: &str) -> Option<&UpdateItem> {
        self.items.iter().find(|item| item.path == path)
    }

    /// Marca itens como atualizados, sem consultar de novo (depois de [`apply`]). Se o relatório
    /// é de uma verificação mais nova, que achou outra versão, o item continua com atualização.
    pub fn mark_applied(&mut self, applied: &[AppliedUpdate]) {
        for done in applied {
            if let Some(item) = self.items.iter_mut().find(|item| item.path == done.path) {
                item.new_version = item.new_version.take().filter(|new| new.id != done.to_id);
                item.status = if item.new_version.is_some() {
                    UpdateStatus::Available
                } else {
                    UpdateStatus::UpToDate
                };
                item.current_id = Some(done.to_id.clone());
                item.current = Some(done.to.clone());
                item.current_published = None;
                item.reason = None;
                item.detail = None;
            }
        }
        self.available = count_available(&self.items);
    }
}

fn count_available(items: &[UpdateItem]) -> u32 {
    let available = items
        .iter()
        .filter(|item| item.status == UpdateStatus::Available)
        .count();
    u32::try_from(available).unwrap_or(u32::MAX)
}

/// Os clientes e as escolhas da verificação.
#[derive(Debug)]
pub struct UpdateContext<'a> {
    /// Cliente do Modrinth.
    pub modrinth: &'a ModrinthClient,
    /// Cliente da CurseForge; `None` ou sem chave deixa os itens da CurseForge "Não verificado".
    pub curseforge: Option<&'a CurseforgeClient>,
    /// Oferece beta e alfa (Configurações → "Mostrar versões beta e alfa"). Falso: só estáveis.
    pub prereleases: bool,
}

impl UpdateContext<'_> {
    fn allows(&self, channel: UpdateChannel) -> bool {
        channel == UpdateChannel::Release || self.prereleases
    }

    fn modrinth_types(&self) -> Vec<VersionType> {
        if self.prereleases {
            Vec::new()
        } else {
            vec![VersionType::Release]
        }
    }
}

/// Minecraft e loaders do pack, para filtrar as versões (`strict_loaders`, ADR-0061: uma
/// atualização nunca troca o loader do pack por outro, como NeoForge por Forge na 1.21.1).
///
/// Um relatório só vale para o alvo em que foi feito: compare com o do pack de agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckTarget {
    minecraft: String,
    loaders: Vec<Loader>,
}

impl CheckTarget {
    /// Lê o alvo do `pack.toml`. Erro [`Code::InvalidPack`] sem a versão do Minecraft.
    pub fn read(root: &Path) -> Result<Self> {
        let pack = read_pack(root).map_err(|e| Error::new(Code::InvalidPack, e.to_string()))?;
        let manifest = &pack.pack.value;
        let minecraft = manifest
            .minecraft_version()
            .ok_or_else(|| {
                Error::new(
                    Code::InvalidPack,
                    "o pack.toml não tem [versions] minecraft",
                )
            })?
            .to_owned();
        Ok(Self {
            minecraft,
            loaders: manifest.strict_loaders(),
        })
    }

    fn modrinth_loaders(&self) -> Vec<String> {
        self.loaders
            .iter()
            .map(|loader| loader.key().to_owned())
            .collect()
    }

    fn curseforge_loaders(&self) -> Vec<ModLoaderType> {
        self.loaders
            .iter()
            .filter_map(|loader| ModLoaderType::from_loader_name(loader.key()))
            .collect()
    }
}

fn channel_of_modrinth(kind: VersionType) -> UpdateChannel {
    match kind {
        VersionType::Release => UpdateChannel::Release,
        VersionType::Beta => UpdateChannel::Beta,
        VersionType::Alpha | VersionType::Unknown => UpdateChannel::Alpha,
    }
}

fn channel_of_curseforge(kind: Option<ReleaseType>) -> UpdateChannel {
    match kind {
        Some(ReleaseType::Release) => UpdateChannel::Release,
        Some(ReleaseType::Beta) => UpdateChannel::Beta,
        _ => UpdateChannel::Alpha,
    }
}

fn base_item(item: &InventoryItem) -> UpdateItem {
    UpdateItem {
        key: item.key.clone(),
        path: item.path.clone(),
        name: item.name.clone(),
        source: item.source,
        status: UpdateStatus::NotChecked,
        current_id: item.source_version_id.clone(),
        current: item.file_name.as_deref().map(readable_file_version),
        current_published: None,
        new_version: None,
        reason: None,
        detail: None,
    }
}

fn set_status(item: &mut UpdateItem, status: UpdateStatus) {
    item.status = status;
    item.reason = None;
    item.detail = None;
    item.new_version = None;
}

fn fail(item: &mut UpdateItem, reason: UpdateReason, detail: impl Into<String>) {
    item.status = UpdateStatus::Failed;
    item.reason = Some(reason);
    item.detail = Some(detail.into());
    item.new_version = None;
}

fn modrinth_reason(error: &warden_modrinth::Error) -> UpdateReason {
    if error.is_offline() {
        UpdateReason::Offline
    } else {
        UpdateReason::Service
    }
}

fn curseforge_reason(error: &warden_curseforge::Error) -> UpdateReason {
    match error {
        warden_curseforge::Error::KeyMissing => UpdateReason::KeyMissing,
        warden_curseforge::Error::KeyInvalid { .. } => UpdateReason::KeyInvalid,
        other if other.is_offline() => UpdateReason::Offline,
        _ => UpdateReason::Service,
    }
}

/// A verificação: um relatório com o estado de cada item consultável do pack. Só falha se o
/// pack não puder ser lido; qualquer problema de rede fica nos itens.
pub async fn check(
    root: &Path,
    ctx: &UpdateContext<'_>,
    cancel: Option<&CancellationToken>,
) -> Result<ModUpdateReport> {
    Ok(run_check(&read_check(root)?, ctx, cancel).await)
}

/// O que a verificação precisa do pack, já lido: os itens como estão, sem a resposta das fontes.
#[derive(Debug)]
pub struct CheckBase {
    target: CheckTarget,
    items: Vec<UpdateItem>,
    modrinth: Vec<ModrinthJob>,
    curseforge: Vec<CurseforgeJob>,
}

impl CheckBase {
    /// O Minecraft e os loaders lidos.
    #[must_use]
    pub fn target(&self) -> &CheckTarget {
        &self.target
    }
}

/// A leitura de [`check`]: só disco.
pub fn read_check(root: &Path) -> Result<CheckBase> {
    let scan = readable_scan(root)?;
    let target = CheckTarget::read(root)?;
    let mut items: Vec<UpdateItem> = Vec::new();
    let mut modrinth_jobs: Vec<ModrinthJob> = Vec::new();
    let mut curseforge_jobs: Vec<CurseforgeJob> = Vec::new();
    for entry in &scan.inventory.items {
        if entry.state != ItemState::Ok {
            continue;
        }
        let index = items.len();
        let mut item = base_item(entry);
        if entry.pinned {
            set_status(&mut item, UpdateStatus::Pinned);
        } else {
            match entry.source {
                ItemSource::Local | ItemSource::Url => {
                    set_status(&mut item, UpdateStatus::NotApplicable);
                }
                ItemSource::Modrinth => match scan.metafiles.get(&entry.path) {
                    Some(metafile) => match modrinth_job(index, entry.kind, metafile) {
                        Some(job) => modrinth_jobs.push(job),
                        None => fail(
                            &mut item,
                            UpdateReason::HashUnsupported,
                            format!("hash {}", metafile.download.hash_format),
                        ),
                    },
                    None => set_status(&mut item, UpdateStatus::NotApplicable),
                },
                ItemSource::Curseforge => {
                    match scan
                        .metafiles
                        .get(&entry.path)
                        .and_then(Metafile::curseforge_ids)
                    {
                        Some((project, file)) => curseforge_jobs.push(CurseforgeJob {
                            index,
                            project,
                            file,
                        }),
                        None => set_status(&mut item, UpdateStatus::NotApplicable),
                    }
                }
            }
        }
        items.push(item);
    }
    Ok(CheckBase {
        target,
        items,
        modrinth: modrinth_jobs,
        curseforge: curseforge_jobs,
    })
}

/// O inventário, ou [`Code::InvalidPack`] se o índice não puder ser lido.
fn readable_scan(root: &Path) -> Result<Scan> {
    let scan = scan(root)?;
    match &scan.inventory.index_error {
        Some(error) => Err(Error::new(Code::InvalidPack, error.clone())),
        None => Ok(scan),
    }
}

/// As consultas de [`check`]: só rede, sem o pack.
pub async fn run_check(
    base: &CheckBase,
    ctx: &UpdateContext<'_>,
    cancel: Option<&CancellationToken>,
) -> ModUpdateReport {
    let mut items = base.items.clone();
    check_modrinth(ctx, &base.target, &base.modrinth, &mut items, cancel).await;
    check_curseforge(ctx, &base.target, &base.curseforge, &mut items, cancel).await;
    ModUpdateReport::new(items)
}

/// Acerta o relatório de [`run_check`] com o pack relido (`now`), que pode ter mudado durante as
/// consultas: item removido sai; fixado ou que não se consulta mais fica como o pack diz; item
/// novo ou em outra versão aproveita o relatório `previous`, se ele for da versão de agora (o que
/// acabou de ser atualizado), e senão fica "Não verificado".
///
/// `report` e `previous` precisam ser do mesmo [`CheckTarget`] que `now`.
#[must_use]
pub fn reconcile(
    report: ModUpdateReport,
    now: &CheckBase,
    previous: Option<&ModUpdateReport>,
) -> ModUpdateReport {
    let result_in = |known: &ModUpdateReport, item: &UpdateItem| {
        known
            .item(&item.path)
            .filter(|found| {
                found.key == item.key
                    && found.current_id == item.current_id
                    && !matches!(
                        found.status,
                        UpdateStatus::Pinned | UpdateStatus::NotApplicable
                    )
            })
            .cloned()
    };
    let items: Vec<UpdateItem> = now
        .items
        .iter()
        .map(|item| {
            if item.status != UpdateStatus::NotChecked {
                return item.clone();
            }
            result_in(&report, item)
                .or_else(|| result_in(previous?, item))
                .map_or_else(
                    || item.clone(),
                    |found| UpdateItem {
                        name: item.name.clone(),
                        ..found
                    },
                )
        })
        .collect();
    ModUpdateReport {
        available: count_available(&items),
        items,
        ..report
    }
}

#[derive(Debug)]
struct ModrinthJob {
    index: usize,
    kind: ItemKind,
    hash: String,
    algorithm: HashAlgorithm,
    installed_id: String,
}

fn modrinth_job(index: usize, kind: ItemKind, metafile: &Metafile) -> Option<ModrinthJob> {
    let algorithm = match metafile.download.hash_format.to_ascii_lowercase().as_str() {
        "sha512" => HashAlgorithm::Sha512,
        "sha1" => HashAlgorithm::Sha1,
        _ => return None,
    };
    let hash = metafile.download.hash.trim().to_ascii_lowercase();
    if hash.is_empty() {
        return None;
    }
    let (_, installed_id) = metafile.modrinth_ids()?;
    Some(ModrinthJob {
        index,
        kind,
        hash,
        algorithm,
        installed_id: installed_id.to_owned(),
    })
}

/// `true` se a data `candidate` é depois da `installed` (RFC 3339 em UTC; compara até o
/// segundo). Sem uma das datas, vale que a versão é outra.
fn is_newer(candidate: &str, installed: &str) -> bool {
    if candidate.len() < 19 || installed.len() < 19 {
        return true;
    }
    candidate[..19] > installed[..19]
}

/// Loaders com que o Modrinth marca resource packs, shaders e datapacks (`GET /tag/loader`).
const RESOURCE_PACK_LOADERS: &[&str] = &["minecraft"];
const SHADER_LOADERS: &[&str] = &["canvas", "iris", "optifine", "vanilla"];
const DATAPACK_LOADERS: &[&str] = &["datapack"];

/// Os loaders que valem para a próxima versão de um item que não é mod: os da versão instalada
/// (`installed`), porque os do pack não servem para resource pack, shader nem datapack. Só os
/// do tipo do item: um datapack que também sai como mod (`datapack` e `fabric`) nunca é trocado
/// pelo jar. `None`: valem os loaders do pack (mods, em qualquer pasta).
fn content_loaders(kind: ItemKind, installed: &[String]) -> Option<Vec<String>> {
    let families: &[&[&str]] = match kind {
        ItemKind::Mod => &[],
        // O packwiz também grava em `resourcepacks/` os shaders `vanilla` e `canvas`.
        ItemKind::ResourcePack => &[RESOURCE_PACK_LOADERS, SHADER_LOADERS],
        ItemKind::Shader => &[SHADER_LOADERS],
        ItemKind::Other => &[DATAPACK_LOADERS, RESOURCE_PACK_LOADERS, SHADER_LOADERS],
    };
    families
        .iter()
        .map(|family| -> Vec<String> {
            family
                .iter()
                .filter(|tag| installed.iter().any(|has| has.eq_ignore_ascii_case(tag)))
                .map(|tag| (*tag).to_owned())
                .collect()
        })
        .find(|loaders| !loaders.is_empty())
}

/// Os filtros do `version_files/update` para os loaders do pack: um por loader, na ordem de
/// preferência do pack (ADR-0061). Com mais de um (NeoForge 1.20.1 aceita Forge), a mais nova
/// do loader do pack vence e o outro só vale para os arquivos sem nenhuma versão dele. Com um
/// loader, um filtro.
/// Itens que não são mods levam um filtro só, com os seus [`content_loaders`].
fn modrinth_filters(
    ctx: &UpdateContext<'_>,
    target: &CheckTarget,
    content: Option<&[String]>,
) -> Vec<UpdateFilter> {
    let groups: Vec<Vec<String>> = if let Some(loaders) = content {
        vec![loaders.to_vec()]
    } else {
        let loaders = target.modrinth_loaders();
        if loaders.len() > 1 {
            loaders.into_iter().map(|loader| vec![loader]).collect()
        } else {
            vec![loaders]
        }
    };
    groups
        .into_iter()
        .map(|loaders| UpdateFilter {
            loaders,
            game_versions: vec![target.minecraft.clone()],
            version_types: ctx.modrinth_types(),
        })
        .collect()
}

/// A versão mais nova de cada hash, filtro a filtro: o filtro de antes vence.
async fn newest_by_loader(
    ctx: &UpdateContext<'_>,
    filters: &[UpdateFilter],
    hashes: &[String],
    algorithm: HashAlgorithm,
    cancel: Option<&CancellationToken>,
) -> std::result::Result<HashMap<String, Version>, warden_modrinth::Error> {
    let mut newest = HashMap::new();
    for filter in filters {
        let pending: Vec<String> = hashes
            .iter()
            .filter(|hash| !newest.contains_key(*hash))
            .cloned()
            .collect();
        if pending.is_empty() {
            break;
        }
        let found = ctx
            .modrinth
            .version_files_update(&pending, algorithm, filter, cancel)
            .await?;
        // O loader de antes vence, mesmo que a resposta traga outros hashes.
        for (hash, version) in found {
            newest.entry(hash).or_insert(version);
        }
    }
    Ok(newest)
}

async fn check_modrinth(
    ctx: &UpdateContext<'_>,
    target: &CheckTarget,
    jobs: &[ModrinthJob],
    items: &mut [UpdateItem],
    cancel: Option<&CancellationToken>,
) {
    for algorithm in [HashAlgorithm::Sha512, HashAlgorithm::Sha1] {
        let same_hash: Vec<&ModrinthJob> = jobs
            .iter()
            .filter(|job| job.algorithm == algorithm)
            .collect();
        if same_hash.is_empty() {
            continue;
        }
        let hashes = hashes_of(&same_hash);
        let installed = match ctx.modrinth.version_files(&hashes, algorithm, cancel).await {
            Ok(installed) => installed,
            Err(error) => {
                fail_all(items, &same_hash, &error);
                continue;
            }
        };
        // Um grupo por conjunto de loaders; os mods ficam todos no grupo `None`.
        let mut groups: BTreeMap<Option<Vec<String>>, Vec<&ModrinthJob>> = BTreeMap::new();
        for job in same_hash {
            match installed.get(&job.hash) {
                Some(current) => groups
                    .entry(content_loaders(job.kind, &current.loaders))
                    .or_default()
                    .push(job),
                None => fail(
                    &mut items[job.index],
                    UpdateReason::FileUnknown,
                    "o Modrinth não conhece o arquivo deste item",
                ),
            }
        }
        for (content, group) in groups {
            let filters = modrinth_filters(ctx, target, content.as_deref());
            let hashes = hashes_of(&group);
            let newest = match newest_by_loader(ctx, &filters, &hashes, algorithm, cancel).await {
                Ok(newest) => newest,
                Err(error) => {
                    fail_all(items, &group, &error);
                    continue;
                }
            };
            for job in group {
                if let Some(current) = installed.get(&job.hash) {
                    let candidate = newest.get(&job.hash);
                    set_modrinth_result(ctx, &mut items[job.index], job, current, candidate);
                }
            }
        }
    }
}

fn hashes_of(jobs: &[&ModrinthJob]) -> Vec<String> {
    jobs.iter().map(|job| job.hash.clone()).collect()
}

fn fail_all(items: &mut [UpdateItem], jobs: &[&ModrinthJob], error: &warden_modrinth::Error) {
    for job in jobs {
        fail(
            &mut items[job.index],
            modrinth_reason(error),
            error.to_string(),
        );
    }
}

/// Preenche a linha de um item com a versão instalada e, se couber oferecer, a nova.
fn set_modrinth_result(
    ctx: &UpdateContext<'_>,
    item: &mut UpdateItem,
    job: &ModrinthJob,
    current: &Version,
    candidate: Option<&Version>,
) {
    if !current.version_number.trim().is_empty() {
        item.current = Some(current.version_number.clone());
    }
    item.current_published =
        (!current.date_published.is_empty()).then(|| current.date_published.clone());
    let offered = candidate.filter(|candidate| {
        candidate.id != job.installed_id
            && candidate.id != current.id
            && ctx.allows(channel_of_modrinth(candidate.version_type))
            && is_newer(&candidate.date_published, &current.date_published)
    });
    match offered {
        Some(candidate) => {
            item.status = UpdateStatus::Available;
            item.reason = None;
            item.detail = None;
            item.new_version = Some(NewVersion {
                id: candidate.id.clone(),
                number: candidate.version_number.clone(),
                channel: channel_of_modrinth(candidate.version_type),
                published: (!candidate.date_published.is_empty())
                    .then(|| candidate.date_published.clone()),
            });
        }
        None => set_status(item, UpdateStatus::UpToDate),
    }
}

#[derive(Debug)]
struct CurseforgeJob {
    index: usize,
    project: u32,
    file: u32,
}

/// O arquivo mais novo de um projeto da CurseForge para o Minecraft e o loader do pack: o loader
/// do pack antes dos outros aceitos (NeoForge antes de Forge na 1.20.1, ADR-0061) e, no mesmo
/// loader, o mais novo.
fn best_curseforge_file(
    ctx: &UpdateContext<'_>,
    target: &CheckTarget,
    loaders: &[ModLoaderType],
    project: &warden_curseforge::Mod,
) -> Option<u64> {
    let rank = |loader: Option<ModLoaderType>| {
        loader
            .and_then(|loader| loaders.iter().position(|known| *known == loader))
            .unwrap_or(loaders.len())
    };
    project
        .latest_files_indexes
        .iter()
        .filter(|index| index.game_version == target.minecraft)
        .filter(|index| {
            index
                .mod_loader
                .is_none_or(|loader| loader == ModLoaderType::Any || loaders.contains(&loader))
        })
        .filter(|index| ctx.allows(channel_of_curseforge(index.release_type)))
        .min_by(|a, b| {
            rank(a.mod_loader)
                .cmp(&rank(b.mod_loader))
                .then_with(|| b.file_id.cmp(&a.file_id))
        })
        .map(|index| index.file_id)
}

async fn check_curseforge(
    ctx: &UpdateContext<'_>,
    target: &CheckTarget,
    jobs: &[CurseforgeJob],
    items: &mut [UpdateItem],
    cancel: Option<&CancellationToken>,
) {
    if jobs.is_empty() {
        return;
    }
    let Some(client) = ctx.curseforge.filter(|client| client.has_key()) else {
        for job in jobs {
            let item = &mut items[job.index];
            item.status = UpdateStatus::NotChecked;
            item.reason = Some(UpdateReason::KeyMissing);
        }
        return;
    };
    let ids: Vec<u64> = jobs.iter().map(|job| u64::from(job.project)).collect();
    let projects = match client.projects(&ids, cancel).await {
        Ok(projects) => projects,
        Err(error) => {
            for job in jobs {
                fail(
                    &mut items[job.index],
                    curseforge_reason(&error),
                    error.to_string(),
                );
            }
            return;
        }
    };
    let by_id: HashMap<u64, _> = projects
        .into_iter()
        .map(|project| (project.id, project))
        .collect();
    let loaders = target.curseforge_loaders();
    // Candidato de cada item: o arquivo mais novo para o Minecraft e o loader do pack.
    let mut wanted: Vec<(usize, u64)> = Vec::new();
    for job in jobs {
        let item = &mut items[job.index];
        let Some(project) = by_id.get(&u64::from(job.project)) else {
            fail(
                item,
                UpdateReason::Removed,
                "a CurseForge não devolveu o projeto",
            );
            continue;
        };
        let best = best_curseforge_file(ctx, target, &loaders, project);
        match best {
            Some(file_id) if file_id > u64::from(job.file) => wanted.push((job.index, file_id)),
            _ => set_status(item, UpdateStatus::UpToDate),
        }
    }
    if wanted.is_empty() {
        return;
    }
    let file_ids: Vec<u64> = wanted.iter().map(|(_, id)| *id).collect();
    let files = match client.files_by_id(&file_ids, cancel).await {
        Ok(files) => files,
        Err(error) => {
            for (index, _) in &wanted {
                fail(
                    &mut items[*index],
                    curseforge_reason(&error),
                    error.to_string(),
                );
            }
            return;
        }
    };
    let by_file: HashMap<u64, CfFile> = files.into_iter().map(|file| (file.id, file)).collect();
    for (index, file_id) in wanted {
        let item = &mut items[index];
        match by_file.get(&file_id) {
            Some(file) => {
                item.status = UpdateStatus::Available;
                item.reason = None;
                item.detail = None;
                item.new_version = Some(NewVersion {
                    id: file.id.to_string(),
                    number: readable_file_version(&file.file_name),
                    channel: channel_of_curseforge(file.release_type),
                    published: file.file_date.clone(),
                });
            }
            None => fail(
                item,
                UpdateReason::Removed,
                "a CurseForge não devolveu o arquivo novo",
            ),
        }
    }
}

/// Uma versão nas novidades de um item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChangelogEntry {
    /// Número da versão.
    pub version: String,
    /// Canal.
    pub channel: UpdateChannel,
    /// Data de publicação (RFC 3339).
    pub published: Option<String>,
    /// Notas (Markdown ou HTML, conforme `format`); a interface higieniza antes de mostrar.
    pub text: Option<String>,
    /// Formato das notas.
    pub format: crate::details::DescriptionFormat,
}

/// Uma dependência obrigatória que a versão nova pede e o pack ainda não tem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct NewDependency {
    /// ID do projeto na fonte do item.
    pub project_id: String,
    /// Nome do projeto (o ID, se a fonte não deu).
    pub name: String,
    /// Fonte do projeto.
    pub source: ItemSource,
    /// Nomes dos itens da revisão que a exigem (uma dependência comum aparece uma vez).
    pub needed_by: Vec<String>,
}

/// Uma incompatibilidade nova: a versão nova declara que não funciona com um item do pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct NewConflict {
    /// Item que seria atualizado.
    pub item: String,
    /// Item do pack com o qual a versão nova se declara incompatível.
    pub with: String,
}

/// Um item da revisão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    /// Chave estável.
    pub key: String,
    /// Caminho do metafile.
    pub path: String,
    /// Nome.
    pub name: String,
    /// Fonte.
    pub source: ItemSource,
    /// Versão instalada, legível.
    pub current: Option<String>,
    /// A versão nova.
    pub new_version: NewVersion,
    /// Novidades das versões do meio e da nova (Modrinth) ou da nova (CurseForge), da mais
    /// nova para a mais antiga.
    pub changelog: Vec<ChangelogEntry>,
    /// O arquivo novo não pode ser baixado pelo Warden (a CurseForge bloqueia terceiros): o
    /// jogo vai pedir o download manual.
    pub manual_download: bool,
}

/// O que a revisão mostra antes de aplicar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePlan {
    /// Itens, na ordem pedida.
    pub items: Vec<PlanItem>,
    /// Dependências obrigatórias novas que não estão no pack.
    pub new_dependencies: Vec<NewDependency>,
    /// Incompatibilidades novas com itens do pack.
    pub conflicts: Vec<NewConflict>,
}

/// Item e versão escolhidos para aplicar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSelection {
    /// Caminho do metafile.
    pub path: String,
    /// ID da versão nova que a revisão mostrou (`NewVersion::id`).
    pub to_version_id: String,
}

fn stale(path: &str) -> Error {
    Error::new(
        Code::PackChangedExternally,
        format!("{path} mudou depois da verificação"),
    )
    .param("path", path)
}

fn not_updatable(path: &str) -> Error {
    Error::new(
        Code::InvalidInput,
        format!("{path} não tem atualização disponível"),
    )
    .param("path", path)
}

/// Algo que a operação usou não está mais como foi lido antes das consultas.
fn changed_meanwhile(detail: impl Into<String>) -> Error {
    Error::new(Code::PackChangedMeanwhile, detail)
}

/// Um item escolhido: a linha do relatório e o item do inventário.
type Chosen = (UpdateItem, InventoryItem);

/// Itens do relatório que podem ser atualizados agora: com atualização disponível e ainda na
/// versão em que foram consultados.
fn selected(
    report: &ModUpdateReport,
    inventory: &[InventoryItem],
    paths: &[String],
) -> Result<Vec<Chosen>> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for path in paths {
        let cleaned = warden_packwiz::clean_path(&path.replace('\\', "/"));
        if !seen.insert(cleaned.clone()) {
            continue;
        }
        let entry = inventory
            .iter()
            .find(|item| item.path == cleaned)
            .ok_or_else(|| crate::inventory::item_not_found(path))?;
        let reported = report
            .item(&cleaned)
            .filter(|item| item.status == UpdateStatus::Available && item.new_version.is_some())
            .ok_or_else(|| not_updatable(path))?;
        if reported.current_id != entry.source_version_id || entry.pinned {
            return Err(stale(path));
        }
        result.push((reported.clone(), entry.clone()));
    }
    Ok(result)
}

/// Monta a revisão dos itens (os caminhos precisam estar "Atualização disponível" no
/// relatório): versões, novidades, dependências novas e incompatibilidades. Só lê; falha de
/// rede ao buscar novidades ou nomes nunca impede a revisão (o item aparece sem novidades).
///
/// Erros: [`Code::ItemNotFound`], [`Code::InvalidInput`] (item sem atualização) e
/// [`Code::PackChangedExternally`] (o item mudou depois da verificação).
pub async fn plan(
    root: &Path,
    report: &ModUpdateReport,
    paths: &[String],
    ctx: &UpdateContext<'_>,
    cancel: Option<&CancellationToken>,
) -> Result<UpdatePlan> {
    Ok(run_plan(&read_plan(root, report, paths)?, ctx, cancel).await)
}

/// O que a revisão precisa do pack, já lido.
#[derive(Debug)]
pub struct PlanBase {
    target: CheckTarget,
    chosen: Vec<Chosen>,
    /// Projetos do pack em cada fonte: ID → nome do item.
    in_pack_modrinth: HashMap<String, String>,
    in_pack_curseforge: HashMap<String, String>,
}

/// A leitura de [`plan`], com os erros dela: só disco.
pub fn read_plan(root: &Path, report: &ModUpdateReport, paths: &[String]) -> Result<PlanBase> {
    let scan = scan(root)?;
    let target = CheckTarget::read(root)?;
    let chosen = selected(report, &scan.inventory.items, paths)?;
    let in_pack = |source: ItemSource| -> HashMap<String, String> {
        scan.inventory
            .items
            .iter()
            .filter(|item| item.source == source)
            .filter_map(|item| Some((item.project_id.clone()?, item.name.clone())))
            .collect()
    };
    Ok(PlanBase {
        target,
        in_pack_modrinth: in_pack(ItemSource::Modrinth),
        in_pack_curseforge: in_pack(ItemSource::Curseforge),
        chosen,
    })
}

/// As consultas de [`plan`]: só rede, sem o pack.
pub async fn run_plan(
    base: &PlanBase,
    ctx: &UpdateContext<'_>,
    cancel: Option<&CancellationToken>,
) -> UpdatePlan {
    let new_versions = fetch_targets(&base.chosen, ctx, cancel).await;

    let mut findings = Findings::default();
    let mut items = Vec::new();
    for (reported, entry) in &base.chosen {
        let Some(new_version) = reported.new_version.clone() else {
            continue;
        };
        let mut changelog = Vec::new();
        let mut manual_download = false;
        match entry.source {
            ItemSource::Modrinth => {
                let version = new_versions.modrinth.get(&new_version.id);
                if let Some(version) = version {
                    findings.modrinth(&entry.name, version, &base.in_pack_modrinth);
                }
                changelog =
                    modrinth_changelog(entry, &new_version, version, &base.target, ctx, cancel)
                        .await;
            }
            ItemSource::Curseforge => {
                let file = new_version
                    .id
                    .parse::<u64>()
                    .ok()
                    .and_then(|id| new_versions.curseforge.get(&id));
                if let Some(file) = file {
                    manual_download = file.is_distribution_blocked();
                    findings.curseforge(&entry.name, file, &base.in_pack_curseforge);
                    changelog = curseforge_changelog(file, &new_version, ctx, cancel).await;
                }
            }
            ItemSource::Url | ItemSource::Local => {}
        }
        items.push(PlanItem {
            key: entry.key.clone(),
            path: entry.path.clone(),
            name: entry.name.clone(),
            source: entry.source,
            current: reported.current.clone(),
            new_version,
            changelog,
            manual_download,
        });
    }
    let new_dependencies = resolve_names(ctx, findings.needed, cancel).await;
    UpdatePlan {
        items,
        new_dependencies,
        conflicts: findings.conflicts,
    }
}

/// As versões novas dos itens escolhidos, buscadas em lote (Modrinth: cache primeiro).
#[derive(Debug, Default)]
struct NewVersions {
    modrinth: HashMap<String, Version>,
    curseforge: HashMap<u64, CfFile>,
    /// A consulta que falhou, para [`fetch_updates`] dizer o motivo.
    error: Option<String>,
}

/// Busca as versões novas dos itens escolhidos. Falha de rede deixa o mapa vazio e o motivo em
/// `error`: a revisão continua (sem novidades nem dependências) e [`fetch_updates`] recusa de verdade.
async fn fetch_targets(
    chosen: &[Chosen],
    ctx: &UpdateContext<'_>,
    cancel: Option<&CancellationToken>,
) -> NewVersions {
    let ids_of = |source: ItemSource| -> Vec<&str> {
        chosen
            .iter()
            .filter(|(_, entry)| entry.source == source)
            .filter_map(|(reported, _)| Some(reported.new_version.as_ref()?.id.as_str()))
            .collect()
    };
    let modrinth_ids: Vec<String> = ids_of(ItemSource::Modrinth)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let curseforge_ids: Vec<u64> = ids_of(ItemSource::Curseforge)
        .into_iter()
        .filter_map(|id| id.parse().ok())
        .collect();
    let mut found = NewVersions::default();
    if !modrinth_ids.is_empty() {
        match ctx.modrinth.versions(&modrinth_ids, cancel).await {
            Ok(versions) => {
                found.modrinth = versions.into_iter().map(|v| (v.id.clone(), v)).collect();
            }
            Err(error) => found.error = Some(error.to_string()),
        }
    }
    if let Some(client) = ctx.curseforge
        && !curseforge_ids.is_empty()
    {
        match client.files_by_id(&curseforge_ids, cancel).await {
            Ok(files) => found.curseforge = files.into_iter().map(|f| (f.id, f)).collect(),
            Err(error) => found.error = Some(error.to_string()),
        }
    }
    found
}

/// Dependências novas e incompatibilidades que as versões novas declaram.
#[derive(Default)]
struct Findings {
    /// (é da CurseForge, projeto) → nomes dos itens que exigem.
    needed: BTreeMap<(bool, String), Vec<String>>,
    conflicts: Vec<NewConflict>,
}

impl Findings {
    fn modrinth(&mut self, name: &str, version: &Version, in_pack: &HashMap<String, String>) {
        for dependency in &version.dependencies {
            let Some(project) = dependency.project_id.as_deref() else {
                continue;
            };
            match dependency.dependency_type {
                DependencyType::Required if !in_pack.contains_key(project) => {
                    self.needed
                        .entry((false, project.to_owned()))
                        .or_default()
                        .push(name.to_owned());
                }
                DependencyType::Incompatible => {
                    self.conflict(name, in_pack.get(project));
                }
                _ => {}
            }
        }
    }

    fn curseforge(&mut self, name: &str, file: &CfFile, in_pack: &HashMap<String, String>) {
        for dependency in &file.dependencies {
            let id = dependency.mod_id.to_string();
            match dependency.relation_type {
                RelationType::RequiredDependency if !in_pack.contains_key(id.as_str()) => {
                    self.needed
                        .entry((true, id))
                        .or_default()
                        .push(name.to_owned());
                }
                RelationType::Incompatible => {
                    self.conflict(name, in_pack.get(id.as_str()));
                }
                _ => {}
            }
        }
    }

    fn conflict(&mut self, name: &str, other: Option<&String>) {
        if let Some(other) = other {
            let conflict = NewConflict {
                item: name.to_owned(),
                with: other.clone(),
            };
            if !self.conflicts.contains(&conflict) {
                self.conflicts.push(conflict);
            }
        }
    }
}

/// As notas do arquivo novo da CurseForge (uma entrada só, em HTML).
async fn curseforge_changelog(
    file: &CfFile,
    new_version: &NewVersion,
    ctx: &UpdateContext<'_>,
    cancel: Option<&CancellationToken>,
) -> Vec<ChangelogEntry> {
    let Some(client) = ctx.curseforge else {
        return Vec::new();
    };
    let text = client
        .file_changelog(file.mod_id, file.id, cancel)
        .await
        .ok()
        .filter(|text| !text.trim().is_empty());
    vec![ChangelogEntry {
        version: new_version.number.clone(),
        channel: new_version.channel,
        published: new_version.published.clone(),
        text,
        format: crate::details::DescriptionFormat::Html,
    }]
}

async fn resolve_names(
    ctx: &UpdateContext<'_>,
    needed: BTreeMap<(bool, String), Vec<String>>,
    cancel: Option<&CancellationToken>,
) -> Vec<NewDependency> {
    let modrinth_ids: Vec<String> = needed
        .keys()
        .filter(|(curseforge, _)| !*curseforge)
        .map(|(_, id)| id.clone())
        .collect();
    let modrinth_names: HashMap<String, String> = modrinth_projects(ctx.modrinth, &modrinth_ids)
        .await
        .into_iter()
        .map(|(id, project)| (id, project.title))
        .collect();
    let curseforge_ids: Vec<u64> = needed
        .keys()
        .filter(|(curseforge, _)| *curseforge)
        .filter_map(|(_, id)| id.parse().ok())
        .collect();
    let curseforge_names: HashMap<u64, String> = match ctx.curseforge {
        Some(client) if !curseforge_ids.is_empty() => client
            .projects(&curseforge_ids, cancel)
            .await
            .map(|projects| projects.into_iter().map(|p| (p.id, p.name)).collect())
            .unwrap_or_default(),
        _ => HashMap::new(),
    };
    needed
        .into_iter()
        .map(|((curseforge, id), mut needed_by)| {
            needed_by.dedup();
            let (source, name) = if curseforge {
                (
                    ItemSource::Curseforge,
                    id.parse::<u64>()
                        .ok()
                        .and_then(|key| curseforge_names.get(&key).cloned()),
                )
            } else {
                (ItemSource::Modrinth, modrinth_names.get(&id).cloned())
            };
            let name = name
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| id.clone());
            NewDependency {
                project_id: id,
                name,
                source,
                needed_by,
            }
        })
        .collect()
}

/// Novidades das versões entre a instalada (exclusive) e a nova (inclusive). Se a lista do
/// projeto não vier, fica só a nova, com as notas que já temos.
async fn modrinth_changelog(
    entry: &InventoryItem,
    new_version: &NewVersion,
    version: Option<&Version>,
    target: &CheckTarget,
    ctx: &UpdateContext<'_>,
    cancel: Option<&CancellationToken>,
) -> Vec<ChangelogEntry> {
    let entry_of = |version: &Version| ChangelogEntry {
        version: version.version_number.clone(),
        channel: channel_of_modrinth(version.version_type),
        published: (!version.date_published.is_empty()).then(|| version.date_published.clone()),
        text: version
            .changelog
            .clone()
            .filter(|text| !text.trim().is_empty()),
        format: crate::details::DescriptionFormat::Markdown,
    };
    let fallback = || {
        version
            .map(|version| vec![entry_of(version)])
            .unwrap_or_default()
    };
    let (Some(project), Some(installed_id)) = (
        entry.project_id.as_deref(),
        entry.source_version_id.as_deref(),
    ) else {
        return fallback();
    };
    let filter = VersionFilter {
        loaders: version
            .and_then(|version| content_loaders(entry.kind, &version.loaders))
            .unwrap_or_else(|| target.modrinth_loaders()),
        game_versions: vec![target.minecraft.clone()],
        include_changelog: true,
        ..VersionFilter::default()
    };
    let Ok(versions) = ctx
        .modrinth
        .project_versions(project, &filter, cancel)
        .await
    else {
        return fallback();
    };
    let installed_date = versions
        .iter()
        .find(|version| version.id == installed_id)
        .map(|version| version.date_published.clone());
    // A versão instalada pode ser de outro Minecraft e não vir na lista: sem data, só a nova.
    let Some(installed_date) = installed_date else {
        return fallback();
    };
    let mut between: Vec<&Version> = versions
        .iter()
        .filter(|version| {
            version.id == new_version.id
                || (is_newer(&version.date_published, &installed_date)
                    && version.id != installed_id
                    && ctx.allows(channel_of_modrinth(version.version_type))
                    && new_version
                        .published
                        .as_deref()
                        .is_none_or(|new| !is_newer(&version.date_published, new)))
        })
        .collect();
    between.sort_by(|a, b| b.date_published.cmp(&a.date_published));
    between.truncate(CHANGELOG_LIMIT);
    if between.is_empty() {
        return fallback();
    }
    between.into_iter().map(entry_of).collect()
}

/// Um item que [`apply`] atualizou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppliedUpdate {
    /// Caminho do metafile.
    pub path: String,
    /// Nome do item.
    pub name: String,
    /// Versão de antes, legível.
    pub from: Option<String>,
    /// Versão de agora, legível.
    pub to: String,
    /// ID da versão (ou arquivo) de agora.
    pub to_id: String,
}

/// O resultado de [`apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppliedUpdates {
    /// Itens atualizados.
    pub updated: Vec<AppliedUpdate>,
    /// Nome do ponto de segurança criado antes (quando pedido).
    pub safety_point: Option<String>,
}

/// Grava as novas referências: o `.pw.toml` de cada item passa a apontar para a versão nova
/// (lado, opcional e nome ficam como estavam) e o índice é atualizado, tudo numa transação
/// (um só `packwiz refresh`). Com `safety_author`, cria antes um ponto de segurança "Atualizar
/// todos" (ARCHITECTURE §11).
///
/// Erros: os de [`plan`] para um caminho; [`Code::InvalidInput`] se a versão pedida não é a
/// que a revisão mostrou ou a fonte não entrega o arquivo; [`Code::PackChangedMeanwhile`] se o que
/// a operação usou mudou durante as consultas.
pub async fn apply(
    root: &Path,
    report: &ModUpdateReport,
    selections: &[UpdateSelection],
    ctx: &UpdateContext<'_>,
    safety_author: Option<&str>,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<AppliedUpdates> {
    let target = CheckTarget::read(root)?;
    let base = read_updates(root, report, &target, selections)?;
    let ready = fetch_updates(base, ctx, cancel).await?;
    write_updates(root, &ready, safety_author, packwiz, cancel).await
}

/// O que o Atualizar leu do pack antes das consultas.
#[derive(Debug)]
pub struct UpdatesBase {
    target: CheckTarget,
    chosen: Vec<Chosen>,
}

/// A leitura de [`apply`]: só disco. `target` é o alvo com que o relatório foi feito; se o pack já
/// tem outro, recusa com [`Code::PackChangedExternally`] sem esperar a internet.
pub fn read_updates(
    root: &Path,
    report: &ModUpdateReport,
    target: &CheckTarget,
    selections: &[UpdateSelection],
) -> Result<UpdatesBase> {
    let scan = readable_scan(root)?;
    let paths: Vec<String> = selections.iter().map(|s| s.path.clone()).collect();
    let chosen = selected(report, &scan.inventory.items, &paths)?;
    check_versions(&chosen, selections)?;
    if CheckTarget::read(root)? != *target {
        return Err(Error::new(
            Code::PackChangedExternally,
            "o Minecraft ou o loader do pack mudou depois da verificação",
        ));
    }
    Ok(UpdatesBase {
        target: target.clone(),
        chosen,
    })
}

/// As versões novas dos itens escolhidos, prontas para gravar. Só o que veio da fonte: o
/// `.pw.toml` sai do arquivo relido em [`write_updates`].
#[derive(Debug)]
pub struct ReadyUpdates {
    base: UpdatesBase,
    versions: NewVersions,
}

/// As consultas de [`apply`]: só rede, sem o pack.
pub async fn fetch_updates(
    base: UpdatesBase,
    ctx: &UpdateContext<'_>,
    cancel: &CancellationToken,
) -> Result<ReadyUpdates> {
    let versions = fetch_targets(&base.chosen, ctx, Some(cancel)).await;
    if let Some(error) = &versions.error {
        return Err(Error::new(
            Code::Internal,
            format!("consulta da versão nova: {error}"),
        ));
    }
    Ok(ReadyUpdates { base, versions })
}

/// A gravação de [`apply`]: relê o pack, confere o que a operação usou e só então cria o ponto de
/// segurança e grava. Se algo usado mudou, nada é gravado ([`Code::PackChangedMeanwhile`]).
pub async fn write_updates(
    root: &Path,
    ready: &ReadyUpdates,
    safety_author: Option<&str>,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<AppliedUpdates> {
    let scan = readable_scan(root)?;
    if CheckTarget::read(root)? != ready.base.target {
        return Err(changed_meanwhile(
            "o Minecraft ou o loader do pack mudou durante a consulta",
        ));
    }
    let mut tx = PackTransaction::new(root.to_path_buf());
    let mut updated = Vec::new();
    for (reported, before) in &ready.base.chosen {
        let Some(new_version) = reported.new_version.as_ref() else {
            continue;
        };
        let (entry, old) = same_item(&scan, before)?;
        let mut metafile = new_metafile(entry, old, new_version, &ready.versions)?;
        metafile.option.clone_from(&old.option);
        tx.write(&entry.path, metafile.to_toml_string().into_bytes())?;
        updated.push(AppliedUpdate {
            path: entry.path.clone(),
            name: entry.name.clone(),
            from: reported.current.clone(),
            to: new_version.number.clone(),
            to_id: new_version.id.clone(),
        });
    }
    if updated.is_empty() {
        return Ok(AppliedUpdates {
            updated,
            safety_point: None,
        });
    }
    let safety_point = safety_author
        .map(|author| create_safety_point(root, &SafetyReason::UpdateAll, author))
        .transpose()?;
    tx.commit(packwiz, cancel).await?;
    Ok(AppliedUpdates {
        updated,
        safety_point,
    })
}

/// O item relido, se ainda é o que foi escolhido: mesma fonte, projeto e versão, sem fixar.
fn same_item<'a>(
    scan: &'a Scan,
    before: &InventoryItem,
) -> Result<(&'a InventoryItem, &'a Metafile)> {
    scan.item(&before.path)
        .filter(|now| {
            now.source == before.source
                && now.project_id == before.project_id
                && now.source_version_id == before.source_version_id
                && !now.pinned
        })
        .and_then(|now| Some((now, scan.metafiles.get(&now.path)?)))
        .ok_or_else(|| {
            changed_meanwhile(format!("{} mudou durante a consulta", before.path))
                .param("path", &before.path)
        })
}

/// Cada item escolhido precisa pedir a versão que a revisão mostrou.
fn check_versions(chosen: &[Chosen], selections: &[UpdateSelection]) -> Result<()> {
    let wanted: HashMap<String, &str> = selections
        .iter()
        .map(|selection| {
            (
                warden_packwiz::clean_path(&selection.path.replace('\\', "/")),
                selection.to_version_id.as_str(),
            )
        })
        .collect();
    for (reported, entry) in chosen {
        let expected = reported.new_version.as_ref().map(|v| v.id.as_str());
        if expected != wanted.get(&entry.path).copied() {
            return Err(Error::new(
                Code::InvalidInput,
                format!(
                    "{}: a versão pedida não é a que a revisão mostrou",
                    entry.path
                ),
            )
            .param("path", &entry.path));
        }
    }
    Ok(())
}

/// O `.pw.toml` novo de um item, a partir do antigo e da versão buscada na fonte.
fn new_metafile(
    entry: &InventoryItem,
    old: &Metafile,
    new_version: &NewVersion,
    versions: &NewVersions,
) -> Result<Metafile> {
    match entry.source {
        ItemSource::Modrinth => {
            let version = versions
                .modrinth
                .get(&new_version.id)
                .ok_or_else(|| missing_target(&entry.path))?;
            modrinth_metafile(old, version, &entry.path)
        }
        ItemSource::Curseforge => {
            let file = new_version
                .id
                .parse::<u64>()
                .ok()
                .and_then(|id| versions.curseforge.get(&id))
                .ok_or_else(|| missing_target(&entry.path))?;
            curseforge_metafile(old, file, &entry.path)
        }
        ItemSource::Url | ItemSource::Local => Err(not_updatable(&entry.path)),
    }
}

/// Grava um ponto de segurança do pack (ARCHITECTURE §11) e devolve o nome. Recusa com
/// [`Code::ReadOnly`] se o repositório está em estado especial.
pub(crate) fn create_safety_point(
    root: &Path,
    reason: &SafetyReason,
    author: &str,
) -> Result<String> {
    let repo = PackRepo::open(root).map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    repo.check_writable()
        .map_err(|e| Error::new(Code::ReadOnly, e.to_string()))?;
    let point = repo
        .create_safety_point(reason, &Identity::for_pack(author, None), Moment::now_utc())
        .map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    Ok(point.name)
}

fn missing_target(path: &str) -> Error {
    Error::new(
        Code::InvalidInput,
        format!("{path}: a fonte não devolveu a versão nova"),
    )
    .param("path", path)
}

fn modrinth_metafile(old: &Metafile, version: &Version, path: &str) -> Result<Metafile> {
    let file = version.primary_file().ok_or_else(|| missing_target(path))?;
    let (hash_format, hash) = if file.hashes.sha512.is_empty() {
        (HashFormat::Sha1, file.hashes.sha1.clone())
    } else {
        (HashFormat::Sha512, file.hashes.sha512.clone())
    };
    if hash.is_empty() {
        return Err(missing_target(path));
    }
    let side = old.side.clone();
    let mut metafile = Metafile::modrinth(
        &ModrinthFile {
            title: old.name.clone(),
            project_id: version.project_id.clone(),
            version_id: version.id.clone(),
            filename: file.filename.clone(),
            url: file.url.clone(),
            hash_format,
            hash,
        },
        side,
    );
    metafile.pin = old.pin;
    Ok(metafile)
}

fn curseforge_metafile(old: &Metafile, file: &CfFile, path: &str) -> Result<Metafile> {
    let (hash_format, hash) = if let Some(sha1) = file.hash(HashAlgo::Sha1) {
        (HashFormat::Sha1, sha1)
    } else if let Some(md5) = file.hash(HashAlgo::Md5) {
        (HashFormat::Md5, md5)
    } else {
        return Err(missing_target(path));
    };
    let project_id = u32::try_from(file.mod_id).map_err(|_| missing_target(path))?;
    let file_id = u32::try_from(file.id).map_err(|_| missing_target(path))?;
    let side: Side = old.side.clone();
    let mut metafile = Metafile::curseforge(
        &CurseForgeFile {
            name: old.name.clone(),
            project_id,
            file_id,
            filename: file.file_name.clone(),
            hash_format,
            hash,
        },
        side,
    );
    metafile.pin = old.pin;
    Ok(metafile)
}

#[cfg(test)]
mod tests;
