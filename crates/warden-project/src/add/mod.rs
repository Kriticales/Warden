//! Adicionar ao pack: o plano (o que vai entrar, com dependências e conflitos) e a gravação
//! atômica de vários itens (SPEC T08 e T09; ARCHITECTURE §6.1 e §6.5).
//!
//! Contrato usado por várias telas (busca, link, arquivo, kits, mods iniciais, modpacks,
//! trocar mod): **planejar** com [`plan::add_plan`] e **gravar** com [`add_apply`]. Quem segura a
//! trava do pack chama as etapas, cada uma só disco ou só rede (ADR-0078): [`plan::PackState::read`]
//! e [`plan::plan_from`]; [`plan::PackState::read`], [`fetch_added`] e [`write_added`].
//!
//! - O plano nunca grava nada. Ele resolve, para cada item escolhido, a versão (a pedida ou a
//!   mais nova compatível do canal), as dependências obrigatórias em cadeia (as comuns a
//!   vários itens aparecem uma vez), as opcionais, as que já estão no pack, as sem versão
//!   compatível, as incompatibilidades declaradas (com o pack e entre os próprios itens) e os
//!   itens que já estão no pack por outra fonte.
//! - A gravação recebe as versões exatas que a tela confirmou, monta um `.pw.toml` por item
//!   como o packwiz escreveria e grava tudo numa única [`crate::transaction::PackTransaction`]
//!   (um `packwiz refresh`): ou todos entram, ou nenhum.
//!
//! Cada fonte implementa [`AddSource`]: o Modrinth ([`modrinth::ModrinthAdd`]) e a CurseForge
//! ([`curseforge::CurseforgeAdd`]). O link da CurseForge está em [`link_curseforge`]; a
//! classificação dos links colados ([`url`]), os links do Modrinth e diretos ([`link`]) e o
//! arquivo do computador ([`local`]) são da P1-11.

pub mod curseforge;
pub mod link;
pub mod link_curseforge;
pub mod local;
pub mod modrinth;
pub mod plan;
pub mod url;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use warden_core::CancellationToken;
use warden_packwiz::{
    METAFILE_SUFFIX, Metafile, MetafileSource, slugify_name, unique_metafile_stem,
};
use warden_packwiz_cli::Packwiz;

use crate::annotations::{self, Replaced};
use crate::dedup::{CrossIdentity, Identity, PackItem, same_across};
use crate::search::{PackTarget, ProjectKind, SourceId};
use crate::side::SideChoice;
use crate::transaction::PackTransaction;
use crate::{Error, ProjectErrorCode as Code, Result};
use plan::PackState;

/// Consultas de versões feitas ao mesmo tempo a uma fonte ao montar o plano. O limite de
/// requisições de cada servidor continua sendo o do cliente HTTP (ARCHITECTURE §17).
pub(crate) const CONCURRENT_REQUESTS: usize = 4;

/// Um item escolhido pelo usuário.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AddChoice {
    /// A fonte escolhida.
    pub source: SourceId,
    /// ID do projeto na fonte.
    pub project_id: String,
    /// Versão escolhida no seletor; nenhuma: a mais nova compatível do canal.
    #[serde(default)]
    pub version_id: Option<String>,
}

/// Canal de uma versão.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub enum VersionChannel {
    /// Estável.
    Release,
    /// Beta.
    Beta,
    /// Alpha.
    Alpha,
}

/// Observação sobre o lado sugerido (ARCHITECTURE §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum SideNote {
    /// "Funciona em qualquer um dos lados".
    EitherSide,
    /// "Lado desconhecido — confira se é só de cliente".
    Unknown,
}

/// Quais canais entram por padrão (Configurações: "Mostrar versões beta e alpha").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChannelPolicy {
    /// Beta e alpha também contam como "mais nova".
    pub allow_prerelease: bool,
}

impl ChannelPolicy {
    /// Se o canal entra por padrão.
    #[must_use]
    pub fn allows(self, channel: VersionChannel) -> bool {
        self.allow_prerelease || channel == VersionChannel::Release
    }

    /// A versão padrão de uma lista (mais nova primeiro): a mais nova do canal; sem nenhuma
    /// do canal, a mais nova de qualquer canal (marcada `outside_channel` no plano).
    #[must_use]
    pub fn pick(self, versions: &[SourceVersion]) -> Option<&SourceVersion> {
        versions
            .iter()
            .find(|version| self.allows(version.channel))
            .or_else(|| versions.first())
    }
}

/// Um projeto como a fonte informa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceProject {
    /// A fonte.
    pub source: SourceId,
    /// ID na fonte.
    pub id: String,
    /// Slug (nome do `.pw.toml`).
    pub slug: String,
    /// Nome.
    pub title: String,
    /// Resumo de uma linha (o "o que faz" do diálogo de dependências).
    pub summary: String,
    /// Tipo (nenhum: um tipo que não entra pela página Adicionar, como modpack ou datapack).
    pub kind: Option<ProjectKind>,
    /// Ícone.
    pub icon_url: Option<String>,
    /// Lado informado pelo projeto (reserva para versões sem esse dado).
    pub side: Option<(SideChoice, Option<SideNote>)>,
}

/// Arquivo de uma versão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// Nome do arquivo.
    pub name: String,
    /// Link (vazio na CurseForge, que baixa pela API).
    pub url: String,
    /// SHA-1 (comparação entre fontes, ADR-0027).
    pub sha1: Option<String>,
    /// SHA-512 (o hash que o Warden grava para o Modrinth).
    pub sha512: Option<String>,
}

/// Tipo de uma dependência declarada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum DependencyKind {
    /// Obrigatória.
    Required,
    /// Opcional.
    Optional,
    /// Incompatível.
    Incompatible,
}

/// Uma dependência declarada por uma versão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDependency {
    /// Projeto (pode faltar quando só a versão é informada).
    pub project_id: Option<String>,
    /// Versão exata pedida, se houver.
    pub version_id: Option<String>,
    /// Tipo.
    pub kind: DependencyKind,
}

/// Uma versão como a fonte informa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceVersion {
    /// A fonte.
    pub source: SourceId,
    /// ID da versão (Modrinth) ou do arquivo (CurseForge).
    pub id: String,
    /// Projeto.
    pub project_id: String,
    /// Número legível ("0.6.0").
    pub number: String,
    /// Canal.
    pub channel: VersionChannel,
    /// Data de publicação (RFC 3339).
    pub published: String,
    /// Versões do Minecraft.
    pub game_versions: Vec<String>,
    /// Loaders.
    pub loaders: Vec<String>,
    /// Arquivo principal (nenhum: a versão não tem arquivo utilizável).
    pub file: Option<SourceFile>,
    /// Lado sugerido.
    pub side: SideChoice,
    /// Observação sobre o lado.
    pub side_note: Option<SideNote>,
    /// Dependências declaradas.
    pub dependencies: Vec<SourceDependency>,
}

impl SourceVersion {
    /// Se a versão serve para o pack (versão do Minecraft e, para mods, loader).
    #[must_use]
    pub fn compatible(&self, kind: Option<ProjectKind>, target: &PackTarget) -> bool {
        let game = self
            .game_versions
            .iter()
            .any(|version| target.game_versions.contains(version));
        let loaders = kind
            .map(|kind| target.loader_names(kind))
            .unwrap_or_default();
        let loader = loaders.is_empty()
            || self
                .loaders
                .iter()
                .any(|loader| loaders.contains(&loader.to_ascii_lowercase()))
            || self.forge_without_tag(&loaders, target);
        game && loader
    }

    /// Arquivo da CurseForge sem nenhuma tag de loader num pack Forge até o Minecraft 1.13.
    ///
    /// Os arquivos antigos da CurseForge (o NEI da 1.7.10, por exemplo) trazem só a versão do
    /// Minecraft em `gameVersions`, sem "Forge". O packwiz (`matchLoaderTypeFileInfo` em
    /// `curseforge/curseforge.go`) aceita para qualquer loader o arquivo que não declara
    /// nenhum. O Warden é mais estrito: aceita só quando o pack usa Forge e a versão do
    /// Minecraft em comum é 1.13 ou anterior, quando o Forge era o único loader e não há
    /// ambiguidade. Um arquivo que declara outro loader (só "Fabric", por exemplo) continua
    /// incompatível, e o Modrinth sempre informa os loaders.
    fn forge_without_tag(&self, loaders: &[String], target: &PackTarget) -> bool {
        self.source == SourceId::Curseforge
            && self.loaders.is_empty()
            && loaders
                .iter()
                .any(|loader| loader == warden_packwiz::Loader::Forge.key())
            && self.game_versions.iter().any(|version| {
                target.game_versions.contains(version) && forge_only_minecraft(version)
            })
    }
}

/// Ordena as candidatas para o pack (ADR-0061): primeiro pelo loader, na ordem de preferência
/// do pack (num NeoForge 1.20.1, as `neoforge` antes das `forge`), depois a mais nova primeiro.
/// Assim a "mais nova" que [`ChannelPolicy::pick`] escolhe é do loader do pack sempre que ele
/// tiver uma versão.
pub fn sort_candidates(versions: &mut [SourceVersion], target: &PackTarget) {
    versions.sort_by(|a, b| {
        target
            .loader_rank(&a.loaders)
            .cmp(&target.loader_rank(&b.loaders))
            .then_with(|| b.published.cmp(&a.published))
    });
}

/// Se a versão do Minecraft é 1.13 ou anterior, quando só o Forge existia ("1.7.10", "1.12.2").
fn forge_only_minecraft(version: &str) -> bool {
    let mut parts = version.split('.');
    let major = parts.next().and_then(|part| part.parse::<u32>().ok());
    let minor = parts.next().and_then(|part| {
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>().ok()
    });
    matches!((major, minor), (Some(1), Some(minor)) if minor <= 13)
}

/// O que uma fonte precisa saber fazer para o plano e a gravação. Implementada pelo Modrinth
/// (P1-09) e pela CurseForge (P1-10).
#[async_trait::async_trait]
pub trait AddSource: Send + Sync {
    /// Qual fonte é.
    fn id(&self) -> SourceId;

    /// Projetos pelos IDs, em lote. Os que não existem ficam de fora.
    async fn projects(
        &self,
        ids: &[String],
        cancel: &CancellationToken,
    ) -> Result<Vec<SourceProject>>;

    /// Versões do projeto que servem para o pack, de todos os canais, a mais nova primeiro.
    async fn compatible_versions(
        &self,
        project: &SourceProject,
        target: &PackTarget,
        cancel: &CancellationToken,
    ) -> Result<Vec<SourceVersion>>;

    /// Versões pelos IDs, em lote. As que não existem ficam de fora.
    async fn versions(
        &self,
        ids: &[String],
        cancel: &CancellationToken,
    ) -> Result<Vec<SourceVersion>>;

    /// Versões desta fonte pelos SHA-1 de arquivos (achar o mesmo mod vindo de outra fonte, e
    /// o lado que esta fonte informa para ele): SHA-1 em minúsculas → versão. Os desconhecidos
    /// ficam de fora.
    async fn versions_by_sha1(
        &self,
        hashes: &[String],
        cancel: &CancellationToken,
    ) -> Result<HashMap<String, SourceVersion>>;

    /// O `.pw.toml` desta versão, como o packwiz escreveria, com o lado dado.
    fn metafile(
        &self,
        project: &SourceProject,
        version: &SourceVersion,
        side: SideChoice,
    ) -> Result<Metafile>;
}

/// As fontes ligadas no app, pela fonte.
#[derive(Clone, Default)]
pub struct AddSources {
    sources: Vec<std::sync::Arc<dyn AddSource>>,
}

impl AddSources {
    /// Sem fontes.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Acrescenta uma fonte.
    #[must_use]
    pub fn with(mut self, source: std::sync::Arc<dyn AddSource>) -> Self {
        self.sources.push(source);
        self
    }

    /// A fonte, se estiver ligada.
    #[must_use]
    pub fn get(&self, id: SourceId) -> Option<&dyn AddSource> {
        self.sources
            .iter()
            .find(|source| source.id() == id)
            .map(AsRef::as_ref)
    }

    /// Todas.
    pub fn all(&self) -> impl Iterator<Item = &dyn AddSource> {
        self.sources.iter().map(AsRef::as_ref)
    }
}

/// Erro de fonte não ligada (sem chave da CurseForge, por exemplo).
pub(crate) fn source_off(source: SourceId) -> crate::Error {
    crate::Error::new(
        crate::ProjectErrorCode::SearchSourceUnavailable,
        format!("fonte {} não está ligada", source.label()),
    )
    .param("source", source.label())
}

/// Um item confirmado na tela de dependências, com a versão exata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ApplyItem {
    /// Fonte.
    pub source: SourceId,
    /// ID do projeto.
    pub project_id: String,
    /// ID da versão (Modrinth) ou do arquivo (CurseForge), como veio no plano.
    pub version_id: String,
    /// Lado escolhido; nenhum: o sugerido pela fonte.
    #[serde(default)]
    pub side: Option<SideChoice>,
    /// Caminho do item do pack que este substitui ("Substituir pela versão do Modrinth").
    #[serde(default)]
    pub replaces: Option<String>,
}

/// O que gravar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AddApplyRequest {
    /// Os itens, na ordem da tela.
    pub items: Vec<ApplyItem>,
}

/// Um item gravado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AddedItem {
    /// Chave estável (`modrinth:<projeto>`).
    pub key: String,
    /// Nome.
    pub title: String,
    /// Caminho do `.pw.toml` criado.
    pub path: String,
}

/// Resultado da gravação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AddResult {
    /// Itens que entraram.
    pub added: Vec<AddedItem>,
    /// Chaves dos itens que já estavam no pack pela mesma fonte (nada foi feito com eles).
    pub skipped: Vec<String>,
    /// Itens substituídos (apagados).
    pub removed: Vec<String>,
}

fn metafile_source(source: SourceId) -> MetafileSource {
    match source {
        SourceId::Modrinth => MetafileSource::Modrinth,
        SourceId::Curseforge => MetafileSource::CurseForge,
    }
}

/// Nomes base dos `.pw.toml` que já existem nas pastas de conteúdo, mesmo fora do índice
/// (um arquivo novo nunca pode sobrescrever outro).
pub(crate) fn stems_on_disk(root: &Path) -> Vec<String> {
    let mut stems = Vec::new();
    for kind in [
        ProjectKind::Mod,
        ProjectKind::ResourcePack,
        ProjectKind::Shader,
    ] {
        let Ok(entries) = std::fs::read_dir(root.join(kind.folder())) else {
            continue;
        };
        for entry in entries.filter_map(std::result::Result::ok) {
            if let Some(stem) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(METAFILE_SUFFIX))
            {
                stems.push(stem.to_owned());
            }
        }
    }
    stems
}

/// Projetos e versões confirmados, em lote por fonte: chave do projeto → projeto e chave da
/// versão (`modrinth:<versão>`) → versão.
async fn fetch_chosen(
    sources: &AddSources,
    wanted: &[&ApplyItem],
    cancel: &CancellationToken,
) -> Result<(
    HashMap<String, SourceProject>,
    HashMap<String, SourceVersion>,
)> {
    let mut projects = HashMap::new();
    let mut versions = HashMap::new();
    for source_id in [SourceId::Modrinth, SourceId::Curseforge] {
        let of_source: Vec<&&ApplyItem> = wanted.iter().filter(|i| i.source == source_id).collect();
        if of_source.is_empty() {
            continue;
        }
        let source = sources
            .get(source_id)
            .ok_or_else(|| source_off(source_id))?;
        let ids: Vec<String> = of_source.iter().map(|i| i.project_id.clone()).collect();
        for project in source.projects(&ids, cancel).await? {
            projects.insert(source_id.key(&project.id), project);
        }
        let ids: Vec<String> = of_source.iter().map(|i| i.version_id.clone()).collect();
        for version in source.versions(&ids, cancel).await? {
            versions.insert(source_id.key(&version.id), version);
        }
    }
    Ok((projects, versions))
}

/// Tira do pedido o item equivalente a um anterior (o mesmo mod por outra fonte, pelo SHA-1 do
/// arquivo ou pelo nome, este só entre itens do mesmo tipo): o pack fica com um `.pw.toml` só, o
/// do primeiro.
fn without_equivalents<'a>(
    wanted: Vec<&'a ApplyItem>,
    projects: &HashMap<String, SourceProject>,
    versions: &HashMap<String, SourceVersion>,
) -> Vec<&'a ApplyItem> {
    let identity = |item: &ApplyItem| {
        let project = projects.get(&item.source.key(&item.project_id))?;
        let version = versions.get(&item.source.key(&item.version_id));
        Some(CrossIdentity {
            source: Some(item.source),
            project_id: Some(&project.id),
            kind: project.kind,
            sha1: version
                .and_then(|version| version.file.as_ref())
                .and_then(|file| file.sha1.as_deref()),
            equivalents: &[],
            slug: &project.slug,
            title: &project.title,
        })
    };
    let mut kept: Vec<&ApplyItem> = Vec::new();
    for item in wanted {
        let twin = identity(item).and_then(|mine| {
            kept.iter().find(|known| {
                identity(known).is_some_and(|other| same_across(&mine, &other).is_some())
            })
        });
        if let Some(known) = twin {
            tracing::info!(
                item = %item.source.key(&item.project_id),
                fica = %known.source.key(&known.project_id),
                "o mesmo mod veio por duas fontes; grava só um"
            );
        } else {
            kept.push(item);
        }
    }
    kept
}

/// Grava os itens confirmados: um `.pw.toml` por item, como o packwiz escreveria, e os
/// substituídos apagados, numa única transação com um só `packwiz refresh`. Ou todos entram,
/// ou nenhum (CA-T08-11, CA-T09-03).
///
/// Itens que já estão no pack pela mesma fonte são pulados (vão em `skipped`). Dois itens
/// equivalentes no pedido (o mesmo mod por duas fontes) gravam um `.pw.toml` só, o do
/// primeiro.
///
/// São as três etapas em sequência ([`PackState::read`], [`fetch_added`] e [`write_added`]); quem
/// segura a trava do pack chama uma por uma e a solta durante a rede (ADR-0078).
///
/// Erros: [`Code::InvalidInput`] (sem itens, versão que não é do projeto, item a substituir
/// que não está no pack); [`Code::SearchSourceUnavailable`] se a fonte não responder (nada é
/// gravado); [`Code::PackChangedMeanwhile`] se o que a operação usou mudou durante as consultas;
/// os da transação (refresh com falha: tudo volta como estava).
pub async fn add_apply(
    root: &Path,
    sources: &AddSources,
    request: &AddApplyRequest,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<AddResult> {
    let ready = fetch_added(PackState::read(root)?, sources, request, cancel).await?;
    write_added(root, &ready, packwiz, cancel).await
}

/// Os itens confirmados, prontos para gravar, com o pack como estava antes das consultas.
#[derive(Debug)]
pub struct ReadyAdd {
    base: PackState,
    /// Itens que já estavam no pack.
    skipped: Vec<PackItem>,
    items: Vec<ReadyItem>,
}

/// Um item pronto para gravar.
#[derive(Debug)]
struct ReadyItem {
    source: SourceId,
    project: SourceProject,
    kind: ProjectKind,
    sha1: Option<String>,
    metafile: Metafile,
    replaces: Option<PackItem>,
}

/// As consultas de [`add_apply`]: só rede, sem o pack. `base` é o pack lido antes.
pub async fn fetch_added(
    base: PackState,
    sources: &AddSources,
    request: &AddApplyRequest,
    cancel: &CancellationToken,
) -> Result<ReadyAdd> {
    if request.items.is_empty() {
        return Err(
            Error::new(Code::InvalidInput, "nenhum item para gravar").param("field", "items")
        );
    }
    let mut seen = HashSet::new();
    let mut skipped = Vec::new();
    let mut wanted = Vec::new();
    for item in &request.items {
        if !seen.insert(item.source.key(&item.project_id)) {
            continue;
        }
        match base.items.same_source(item.source, &item.project_id) {
            Some(known) => skipped.push(known.clone()),
            None => wanted.push(item),
        }
    }
    let (projects, versions) = fetch_chosen(sources, &wanted, cancel).await?;
    let items = without_equivalents(wanted, &projects, &versions)
        .into_iter()
        .map(|item| ready_item(item, &base, sources, &projects, &versions))
        .collect::<Result<_>>()?;
    Ok(ReadyAdd {
        base,
        skipped,
        items,
    })
}

fn ready_item(
    item: &ApplyItem,
    base: &PackState,
    sources: &AddSources,
    projects: &HashMap<String, SourceProject>,
    versions: &HashMap<String, SourceVersion>,
) -> Result<ReadyItem> {
    let key = item.source.key(&item.project_id);
    let project = projects.get(&key).ok_or_else(|| {
        Error::new(Code::InvalidInput, format!("projeto {key} não encontrado"))
            .param("field", "projectId")
    })?;
    let version = versions
        .get(&item.source.key(&item.version_id))
        .filter(|version| version.project_id == project.id)
        .ok_or_else(|| {
            Error::new(
                Code::InvalidInput,
                format!("a versão {} não é de {}", item.version_id, project.title),
            )
            .param("field", "versionId")
        })?;
    let kind = project.kind.ok_or_else(|| {
        Error::new(
            Code::InvalidInput,
            format!("{} não é mod, resource pack nem shader", project.title),
        )
        .param("field", "kind")
    })?;
    let source = sources
        .get(item.source)
        .ok_or_else(|| source_off(item.source))?;
    let side = item
        .side
        .unwrap_or(match (version.side_note, project.side) {
            (Some(SideNote::Unknown), Some((side, _))) => side,
            _ => version.side,
        });
    let replaces = item
        .replaces
        .as_ref()
        .map(|old| {
            let old = old.replace('\\', "/");
            base.items.by_path(&old).cloned().ok_or_else(|| {
                Error::new(Code::InvalidInput, format!("{old} não é um item do pack"))
                    .param("path", &old)
            })
        })
        .transpose()?;
    Ok(ReadyItem {
        source: item.source,
        project: project.clone(),
        kind,
        sha1: version.file.as_ref().and_then(|file| file.sha1.clone()),
        metafile: source.metafile(project, version, side)?,
        replaces,
    })
}

/// A gravação de [`add_apply`]: só disco ([`check_added`] e [`CheckedAdd::commit`]).
pub async fn write_added(
    root: &Path,
    ready: &ReadyAdd,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<AddResult> {
    check_added(root, ready)?.commit(packwiz, cancel).await
}

/// Os itens conferidos contra o pack de agora. Nada foi gravado ainda: quem precisa de um ponto de
/// segurança o cria aqui, antes de [`CheckedAdd::commit`] e com a mesma trava de escrita.
pub struct CheckedAdd {
    tx: PackTransaction,
    result: AddResult,
}

impl CheckedAdd {
    /// Se não há o que gravar (todos os itens já estão no pack).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.result.added.is_empty()
    }

    /// Grava tudo numa transação.
    pub async fn commit(self, packwiz: &Packwiz, cancel: &CancellationToken) -> Result<AddResult> {
        if !self.is_empty() {
            self.tx.commit(packwiz, cancel).await?;
        }
        Ok(self.result)
    }
}

/// Relê o pack e confere o que a operação usou; se algo mudou durante as consultas, recusa com
/// [`Code::PackChangedMeanwhile`]. O mesmo item que entrou nesse meio-tempo é pulado, e o
/// duplicado por outra fonte que já estava no pack não é conflito: o plano o mostrou.
///
/// Um item que o `.packwizignore` deixaria fora do pack é recusado antes de gravar
/// ([`Code::InvalidInput`] com `reason` `ignored` e a linha em `rule`).
pub fn check_added(root: &Path, ready: &ReadyAdd) -> Result<CheckedAdd> {
    let changed = |path: &str, detail: String| {
        Error::new(Code::PackChangedMeanwhile, detail).param("path", path)
    };
    let ReadyAdd { base, .. } = ready;
    let now = PackState::read(root)?;
    if now.target != base.target {
        return Err(Error::new(
            Code::PackChangedMeanwhile,
            "o Minecraft ou o loader do pack mudou durante a consulta",
        ));
    }
    let mut skipped = Vec::new();
    for item in &ready.skipped {
        let Some(key) = item.key().filter(|key| now.items.by_key(key).is_some()) else {
            return Err(changed(
                &item.path,
                format!("{} saiu do pack durante a consulta", item.path),
            ));
        };
        skipped.push(key);
    }
    let arrived = now.arrived_since(base);
    let rules = local::IndexRules::read(root)?;
    let mut taken = now.stems.clone();
    taken.extend(stems_on_disk(root));
    let mut tx = PackTransaction::new(root.to_path_buf());
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut replaced = Vec::new();
    for item in &ready.items {
        let project = &item.project;
        let key = item.source.key(&project.id);
        if let Some(known) = now.items.same_source(item.source, &project.id) {
            // Pular uma troca deixaria o item antigo no pack como se ela tivesse sido feita.
            if item.replaces.is_some() {
                return Err(changed(
                    &known.path,
                    format!("{key} entrou no pack durante a consulta"),
                ));
            }
            skipped.push(key);
            continue;
        }
        let identity = Identity {
            author: "",
            slug: &project.slug,
            title: &project.title,
        };
        if let Some((twin, _)) = arrived.equivalent(
            item.source,
            &project.id,
            Some(item.kind),
            identity,
            item.sha1.as_deref(),
        ) {
            return Err(changed(
                &twin.path,
                format!("{key} entrou no pack por outra fonte durante a consulta"),
            ));
        }
        let slug = if project.slug.trim().is_empty() {
            slugify_name(&project.title)
        } else {
            project.slug.trim().to_lowercase()
        };
        let stem = unique_metafile_stem(
            &slug,
            metafile_source(item.source),
            taken.iter().map(String::as_str),
        );
        taken.push(stem.clone());
        let path = format!("{}/{stem}{METAFILE_SUFFIX}", item.kind.folder());
        rules.check(&path, &project.title)?;
        tx.write(&path, item.metafile.to_toml_string().into_bytes())?;
        if let Some(old) = &item.replaces {
            if !now.still_has(base, old) {
                return Err(changed(
                    &old.path,
                    format!("{} mudou durante a consulta", old.path),
                ));
            }
            tx.delete(&old.path)?;
            removed.push(old.path.clone());
            replaced.push(Replaced::new(&old.path, &path, &key));
        }
        added.push(AddedItem {
            key,
            title: project.title.clone(),
            path,
        });
    }
    // O mod trocado de fonte continua no pack: a nota e os grupos vão com ele.
    annotations::follow_replaced(root, &mut tx, &replaced)?;
    Ok(CheckedAdd {
        tx,
        result: AddResult {
            added,
            skipped,
            removed,
        },
    })
}

#[cfg(test)]
mod race_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn version(id: &str, channel: VersionChannel) -> SourceVersion {
        SourceVersion {
            source: SourceId::Modrinth,
            id: id.into(),
            project_id: "p".into(),
            number: id.into(),
            channel,
            published: String::new(),
            game_versions: vec!["1.20.1".into()],
            loaders: vec!["Forge".into()],
            file: None,
            side: SideChoice::Both,
            side_note: None,
            dependencies: Vec::new(),
        }
    }

    #[test]
    fn pedido_com_o_mesmo_mod_pelas_duas_fontes_grava_um_so_mas_nao_mistura_tipos() {
        let project = |source: SourceId, id: &str, title: &str, kind: ProjectKind| SourceProject {
            source,
            id: id.into(),
            slug: title.to_ascii_lowercase(),
            title: title.into(),
            summary: String::new(),
            kind: Some(kind),
            icon_url: None,
            side: None,
        };
        let item = |source: SourceId, id: &str| ApplyItem {
            source,
            project_id: id.into(),
            version_id: format!("{id}-v"),
            side: None,
            replaces: None,
        };
        let projects: HashMap<String, SourceProject> = [
            project(SourceId::Modrinth, "mr1", "Fresh", ProjectKind::Mod),
            project(SourceId::Curseforge, "1", "Fresh", ProjectKind::Mod),
            project(
                SourceId::Curseforge,
                "2",
                "Fresh",
                ProjectKind::ResourcePack,
            ),
        ]
        .into_iter()
        .map(|project| (project.source.key(&project.id), project))
        .collect();
        let modrinth = item(SourceId::Modrinth, "mr1");
        let same_mod = item(SourceId::Curseforge, "1");
        let resource_pack = item(SourceId::Curseforge, "2");
        let kept = without_equivalents(
            vec![&modrinth, &same_mod, &resource_pack],
            &projects,
            &HashMap::new(),
        );
        let ids: Vec<&str> = kept.iter().map(|item| item.project_id.as_str()).collect();
        assert_eq!(ids, ["mr1", "2"]);
    }

    #[test]
    fn versao_padrao_respeita_o_canal() {
        let versions = [
            version("3-beta", VersionChannel::Beta),
            version("2", VersionChannel::Release),
        ];
        assert_eq!(ChannelPolicy::default().pick(&versions).unwrap().id, "2");
        let prerelease = ChannelPolicy {
            allow_prerelease: true,
        };
        assert_eq!(prerelease.pick(&versions).unwrap().id, "3-beta");
        // Sem nenhuma estável, a mais nova de qualquer canal.
        assert_eq!(
            ChannelPolicy::default().pick(&versions[..1]).unwrap().id,
            "3-beta"
        );
        assert!(ChannelPolicy::default().pick(&[]).is_none());
    }

    #[test]
    fn compatibilidade_pela_versao_e_pelo_loader() {
        let target = PackTarget {
            minecraft: "1.20.1".into(),
            game_versions: vec!["1.20.1".into()],
            loaders: vec![
                warden_packwiz::Loader::NeoForge,
                warden_packwiz::Loader::Forge,
            ],
        };
        let forge = version("1", VersionChannel::Release);
        assert!(forge.compatible(Some(ProjectKind::Mod), &target));
        let mut fabric = version("2", VersionChannel::Release);
        fabric.loaders = vec!["fabric".into()];
        assert!(!fabric.compatible(Some(ProjectKind::Mod), &target));
        // Resource pack não depende do loader.
        assert!(fabric.compatible(Some(ProjectKind::ResourcePack), &target));
        let mut old = version("3", VersionChannel::Release);
        old.game_versions = vec!["1.19.2".into()];
        assert!(!old.compatible(Some(ProjectKind::Mod), &target));
    }

    #[test]
    fn arquivo_da_curseforge_sem_loader_serve_para_forge_ate_1_13() {
        let target = |minecraft: &str, loader| PackTarget {
            minecraft: minecraft.into(),
            game_versions: vec![minecraft.into()],
            loaders: vec![loader],
        };
        let untagged = |minecraft: &str| SourceVersion {
            source: SourceId::Curseforge,
            game_versions: vec![minecraft.into()],
            loaders: Vec::new(),
            ..version("1", VersionChannel::Release)
        };
        let forge = warden_packwiz::Loader::Forge;
        let mod_kind = Some(ProjectKind::Mod);
        // Antes da 1.14 só havia o Forge: o arquivo sem tag é dele.
        for minecraft in ["1.7.10", "1.12.2", "1.13", "1.13.2"] {
            assert!(
                untagged(minecraft).compatible(mod_kind, &target(minecraft, forge)),
                "{minecraft}"
            );
        }
        // Da 1.14 em diante há Fabric: sem tag, não dá para saber.
        assert!(!untagged("1.14.4").compatible(mod_kind, &target("1.14.4", forge)));
        assert!(!untagged("1.20.1").compatible(mod_kind, &target("1.20.1", forge)));
        // Só para o Forge.
        let fabric = warden_packwiz::Loader::Fabric;
        assert!(!untagged("1.7.10").compatible(mod_kind, &target("1.7.10", fabric)));
        // A versão do Minecraft continua tendo de bater.
        assert!(!untagged("1.7.2").compatible(mod_kind, &target("1.7.10", forge)));
        // Um arquivo que declara outro loader continua incompatível.
        let mut fabric_only = untagged("1.7.10");
        fabric_only.loaders = vec!["fabric".into()];
        assert!(!fabric_only.compatible(mod_kind, &target("1.7.10", forge)));
        // O Modrinth sempre informa os loaders: a regra é só da CurseForge.
        let mut modrinth = untagged("1.7.10");
        modrinth.source = SourceId::Modrinth;
        assert!(!modrinth.compatible(mod_kind, &target("1.7.10", forge)));
    }
}
