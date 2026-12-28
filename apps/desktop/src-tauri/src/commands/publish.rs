//! Comandos do domínio `publish` (SPEC T18; ARCHITECTURE §11.1): "Publicar a versão X para os
//! jogadores".
//!
//! - `publish_plan`: a árvore da versão montada pela exportação (E-01, origem "versão salva"),
//!   as conferências plugáveis (gancho 1.2, ADR-0039: [`PublishFinding`] e a lista de
//!   [`checks`]), as notas desde a última versão publicada e a situação da `main` do GitHub;
//! - `publish_run`: confere de novo o que bloqueia, publica (linha de publicação, envio
//!   protegido, Release) e devolve o link do pack, as notas e o id da Release (a E-04 anexa a
//!   instância pronta para o Prism por ele);
//! - `publish_retry_release`: "Tentar de novo" de uma versão "publicada, Release pendente".
//!
//! "Trocar pelo Modrinth" usa o `add_apply` que já existe (o mesmo arquivo, ou a versão
//! compatível do mesmo projeto mostrada antes), com `replaces` apontando o metafile da
//! CurseForge: muda o pack, e a versão precisa ser salva e publicada de novo.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tokio::task::JoinSet;
use warden_core::{AppPaths, CancellationToken, PackId};
use warden_curseforge::{CurseforgeClient, Distribution, FileRef, Mod as CurseforgeProject};
use warden_export::{ExportFormat, ExportSource};
use warden_modrinth::{HashAlgorithm, ModrinthClient};
use warden_packwiz::{Loader, Metafile, PackManifest, Value};
use warden_packwiz_cli::Packwiz;
use warden_project::add::modrinth::ModrinthAdd;
use warden_project::add::{AddSource as _, ChannelPolicy};
use warden_project::dedup::{Identity as DedupIdentity, same_project};
use warden_project::hygiene::HygieneFinding;
use warden_project::meta::{PackMeta, read_meta};
use warden_project::search::modrinth::{hit_compatible, modrinth_query};
use warden_project::search::{PackTarget, ProjectKind, SearchSort, SourceQuery};
use warden_project::side::SideChoice;
use warden_secrets::SecretString;
use warden_versioning::publish::{
    self, PublishCheck, PublishChecks, PublishContext, PublishFindingKind, PublishRequest,
    PublishTree, Published, RemoteRefs, RemoteStatus, ReplaceRemote, run_checks, scan_player_notes,
    scan_secrets,
};
use warden_versioning::{
    ChangeSet, FileNames, Identity, PackRepo, Snapshot, changelog, parse_version, tag_name,
};

use crate::commands::github::{GithubLinkView, StoredLink, client, stored_link};
use crate::commands::inventory::{self, notify_changed, pack_root};
use crate::commands::versioning::{self, moment_now};
use crate::error::AppError;
use crate::events::PackArea;
use crate::operations::{OperationHandle, OperationKind};
use crate::state::AppState;

/// "Publicar versão" (gaveta de Tarefas).
pub(crate) const PUBLISH_RUN: OperationKind = OperationKind::new("publish.run");

/// O nome do campo na tela: vai no erro no lugar do arquivo com a chave.
const PLAYER_NOTES_FIELD: &str = "Notas para os jogadores";

/// Uma troca possível pelo Modrinth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModrinthSwap {
    /// Projeto no Modrinth.
    pub(crate) project_id: String,
    /// Versão no Modrinth.
    pub(crate) version_id: String,
    /// Número da versão (`0.5.1`).
    pub(crate) version_number: String,
    /// Nome do arquivo.
    pub(crate) file_name: String,
    /// O mesmo arquivo (mesmo SHA-1); falso: a versão compatível do mesmo projeto, mostrada
    /// antes de trocar.
    pub(crate) same_file: bool,
    /// O lado do item hoje (a troca mantém).
    pub(crate) side: SideChoice,
}

/// Um mod da CurseForge citado num aviso.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublishMod {
    /// Metafile, relativo à pasta do pack.
    pub(crate) path: String,
    /// Nome.
    pub(crate) name: String,
    /// A troca pelo Modrinth, quando existe.
    pub(crate) swap: Option<ModrinthSwap>,
}

/// Qual conferência não pôde rodar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PublishCheckId {
    /// Distribuição dos mods da CurseForge.
    CurseforgeDistribution,
    /// Mods só da CurseForge (equivalentes no Modrinth).
    CurseforgeOnly,
}

/// Por que uma conferência não rodou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CheckFailure {
    /// Sem a chave da CurseForge em Configurações.
    KeyMissing,
    /// Sem conexão ou o servidor não respondeu.
    Unreachable,
}

/// Um achado das conferências antes de publicar. Os que bloqueiam são
/// [`PublishFinding::SecretFound`] e [`PublishFinding::Hygiene`]; os demais são avisos
/// ("Publicar mesmo assim"). Registro acréscimo-apenas: a W-03 acrescenta os da 1.2.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum PublishFinding {
    /// Algo com cara de chave ou token: arquivo e linha.
    SecretFound {
        /// Arquivo.
        path: String,
        /// Linha.
        line: u32,
    },
    /// Arquivo que a higiene reprova (os mesmos do T04 e do T19).
    Hygiene {
        /// O achado.
        finding: HygieneFinding,
    },
    /// Mods da CurseForge com distribuição bloqueada.
    CurseforgeBlocked {
        /// Os mods.
        mods: Vec<PublishMod>,
    },
    /// Mods que só existem na CurseForge (D35, ADR-0051).
    CurseforgeOnly {
        /// Os mods.
        mods: Vec<PublishMod>,
    },
    /// Nenhum teste que fechou normalmente usou exatamente o conteúdo da versão.
    Untested,
    /// Uma conferência não pôde rodar.
    CheckFailed {
        /// Qual.
        check: PublishCheckId,
        /// Por quê.
        reason: CheckFailure,
    },
}

impl PublishFindingKind for PublishFinding {
    fn blocks(&self) -> bool {
        matches!(self, Self::SecretFound { .. } | Self::Hygiene { .. })
    }
}

/// O que o diálogo "Publicar a versão X para os jogadores" mostra.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublishPlan {
    /// As notas da versão com a nota de cada mod, para a caixa do Publicar (SPEC T31).
    pub(crate) notes_with_mod_notes: String,
    /// Versão.
    pub(crate) version: String,
    /// Última versão publicada (base das notas).
    pub(crate) last_published: Option<String>,
    /// Notas geradas (sem o recado para os jogadores).
    pub(crate) notes: String,
    /// Avisos e bloqueios, na ordem das conferências.
    pub(crate) findings: Vec<PublishFinding>,
    /// Algum achado bloqueia.
    pub(crate) blocked: bool,
    /// Arquivos que vão para o GitHub (sem `CHANGELOG.md` e `.gitattributes`).
    pub(crate) files: u32,
    /// O repositório (`None`: primeira publicação).
    pub(crate) link: Option<GithubLinkView>,
    /// O token do GitHub está salvo.
    pub(crate) token_configured: bool,
    /// A `main` do GitHub comparada com a última publicação daqui (com repositório e token).
    pub(crate) remote: Option<RemoteStatus>,
}

/// Pedido de `publish_run`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublishRunRequest {
    /// "Incluir as notas dos mods": desmarcada a cada publicação (SPEC T31).
    pub(crate) include_mod_notes: bool,
    /// Versão final.
    pub(crate) version: String,
    /// "Notas para os jogadores" (opcional), no topo das notas.
    pub(crate) player_notes: String,
    /// "Substituir o GitHub pelo que está aqui", para o commit que a pessoa viu.
    pub(crate) replace_remote: Option<ReplaceRemote>,
    /// Fuso do computador, em minutos (data do `CHANGELOG.md`).
    pub(crate) utc_offset_minutes: i32,
}

fn domain(error: warden_versioning::Error) -> AppError {
    AppError::from_domain(&error)
}

// ---------------------------------------------------------------------------------------
// A árvore da versão
// ---------------------------------------------------------------------------------------

/// A versão montada pela exportação numa pasta temporária, e o que a higiene reprova nela.
struct VersionTree {
    files: PublishTree,
    hygiene: Vec<HygieneFinding>,
}

async fn version_tree(
    state: &AppState,
    packwiz: &Packwiz,
    root: &Path,
    version: &str,
    cancel: &CancellationToken,
) -> Result<VersionTree, AppError> {
    let staging = state.paths.cache_dir().join("staging");
    std::fs::create_dir_all(&staging)
        .map_err(|error| AppError::internal(format!("pasta temporária: {error}")))?;
    let temp = tempfile::Builder::new()
        .prefix("publish-")
        .tempdir_in(&staging)
        .map_err(|error| AppError::internal(format!("pasta temporária: {error}")))?;
    let destination = temp.path().join("versao");
    let exported = warden_export::export(
        root,
        &ExportSource::Saved {
            version: version.to_owned(),
        },
        ExportFormat::Folder,
        &destination,
        &staging,
        packwiz,
        cancel,
    )
    .await
    .map_err(|error| AppError::from_domain(&error))?;
    let mut files = PublishTree::new();
    for relative in exported.files {
        let bytes = std::fs::read(destination.join(&relative))
            .map_err(|error| AppError::internal(format!("ler {relative}: {error}")))?;
        files.insert(relative, bytes);
    }
    let hygiene = warden_project::hygiene::scan(&destination)
        .map_err(|error| AppError::from_domain(&error))?
        .into_iter()
        .filter(|finding| finding.in_index)
        .collect();
    Ok(VersionTree { files, hygiene })
}

// ---------------------------------------------------------------------------------------
// Conferências
// ---------------------------------------------------------------------------------------

/// Varredura de segredos (bloqueia), com os valores atuais do cofre.
struct SecretsCheck {
    stored: Vec<SecretString>,
}

#[async_trait::async_trait]
impl PublishCheck for SecretsCheck {
    type Finding = PublishFinding;
    fn id(&self) -> &'static str {
        "secrets"
    }
    async fn run(&self, context: &PublishContext<'_>) -> Vec<PublishFinding> {
        scan_secrets(context.tree, &self.stored)
            .into_iter()
            .map(|found| PublishFinding::SecretFound {
                path: found.path,
                line: found.line,
            })
            .collect()
    }
}

/// Higiene (bloqueia): o resultado da varredura da pasta exportada.
struct HygieneCheck {
    findings: Vec<HygieneFinding>,
}

#[async_trait::async_trait]
impl PublishCheck for HygieneCheck {
    type Finding = PublishFinding;
    fn id(&self) -> &'static str {
        "hygiene"
    }
    async fn run(&self, _context: &PublishContext<'_>) -> Vec<PublishFinding> {
        self.findings
            .iter()
            .cloned()
            .map(|finding| PublishFinding::Hygiene { finding })
            .collect()
    }
}

/// Um item da CurseForge na versão.
#[derive(Debug, Clone)]
struct CfItem {
    path: String,
    name: String,
    project: u32,
    file: u32,
    sha1: Option<String>,
    side: SideChoice,
}

fn side_choice(side: &warden_packwiz::Side) -> SideChoice {
    match side {
        warden_packwiz::Side::Client => SideChoice::Client,
        warden_packwiz::Side::Server => SideChoice::Server,
        _ => SideChoice::Both,
    }
}

fn curseforge_items(tree: &PublishTree) -> Vec<CfItem> {
    tree.iter()
        .filter(|(path, _)| path.ends_with(".pw.toml"))
        .filter_map(|(path, bytes)| {
            let metafile = Metafile::parse(std::str::from_utf8(bytes).ok()?)
                .ok()?
                .value;
            let (project, file) = metafile.curseforge_ids()?;
            let sha1 = metafile
                .download
                .hash_format
                .eq_ignore_ascii_case("sha1")
                .then(|| metafile.download.hash.trim().to_ascii_lowercase());
            Some(CfItem {
                path: path.clone(),
                name: metafile.name.clone(),
                project,
                file,
                sha1,
                side: side_choice(&metafile.side),
            })
        })
        .collect()
}

/// Quanto tempo vale o que o Modrinth respondeu sobre um mod da CurseForge: reabrir o diálogo é
/// imediato, e um mod recém-publicado no Modrinth não demora a aparecer.
const EQUIVALENT_TTL: Duration = Duration::from_mins(30);

/// Quantos mods o Warden procura no Modrinth ao mesmo tempo. Os pedidos de um mod vão em fila, e
/// o limite de pedidos do cliente continua valendo para todos juntos.
const EQUIVALENT_SEARCHES: usize = 4;

/// O projeto da CurseForge e o que o pack aceita: com outro Minecraft ou outro loader, a resposta
/// do Modrinth é outra.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct EquivalentKey {
    project: u32,
    minecraft: String,
    game_versions: Vec<String>,
    loaders: Vec<Loader>,
}

impl EquivalentKey {
    fn new(project: u32, target: &PackTarget) -> Self {
        Self {
            project,
            minecraft: target.minecraft.clone(),
            game_versions: target.game_versions.clone(),
            loaders: target.loaders.clone(),
        }
    }
}

/// A versão do mesmo projeto no Modrinth. O arquivo do pack e o lado são de cada item.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Equivalent {
    project_id: String,
    version_id: String,
    version_number: String,
    file_name: String,
}

impl Equivalent {
    fn swap(self, side: SideChoice) -> ModrinthSwap {
        ModrinthSwap {
            project_id: self.project_id,
            version_id: self.version_id,
            version_number: self.version_number,
            file_name: self.file_name,
            same_file: false,
            side,
        }
    }
}

/// O que o Modrinth respondeu sobre um projeto (`None`: não tem) e quando.
#[derive(Debug, Clone)]
struct EquivalentAnswer {
    equivalent: Option<Equivalent>,
    at: Instant,
}

impl EquivalentAnswer {
    fn is_fresh(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) < EQUIVALENT_TTL
    }
}

/// As respostas do Modrinth por projeto da CurseForge, na memória da sessão. São até três consultas
/// por mod, dentro do limite de pedidos do Modrinth: sem isto, cada abertura do diálogo Publicar
/// repetia todas.
#[derive(Debug, Default)]
pub(crate) struct ModrinthEquivalents {
    answers: Mutex<HashMap<EquivalentKey, EquivalentAnswer>>,
}

impl ModrinthEquivalents {
    /// A resposta guardada, se ainda vale.
    fn get(&self, key: &EquivalentKey, now: Instant) -> Option<EquivalentAnswer> {
        let answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers
            .get(key)
            .filter(|answer| answer.is_fresh(now))
            .cloned()
    }

    /// Guarda uma resposta e tira as vencidas.
    fn put(&self, key: EquivalentKey, equivalent: Option<Equivalent>, now: Instant) {
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.retain(|_, answer| answer.is_fresh(now));
        answers.insert(
            key,
            EquivalentAnswer {
                equivalent,
                at: now,
            },
        );
    }
}

/// Mods da CurseForge: bloqueados para terceiros e os que só existem na CurseForge, com a
/// troca pelo Modrinth (o mesmo arquivo pelo SHA-1; senão, a versão compatível do mesmo
/// projeto achada pela regra de deduplicação da busca combinada, ADR-0027).
struct CurseforgeCheck {
    curseforge: CurseforgeClient,
    modrinth: ModrinthClient,
    equivalents: Arc<ModrinthEquivalents>,
}

impl CurseforgeCheck {
    /// O mesmo arquivo no Modrinth, pelo SHA-1.
    async fn same_files(
        &self,
        items: &[CfItem],
        cancel: &CancellationToken,
    ) -> Result<BTreeMap<String, ModrinthSwap>, ()> {
        let hashes: Vec<String> = items.iter().filter_map(|item| item.sha1.clone()).collect();
        if hashes.is_empty() {
            return Ok(BTreeMap::new());
        }
        let found = self
            .modrinth
            .version_files(&hashes, HashAlgorithm::Sha1, Some(cancel))
            .await
            .map_err(|error| tracing::warn!(%error, "Modrinth: arquivos por SHA-1"))?;
        let mut swaps = BTreeMap::new();
        for item in items {
            let Some(hash) = &item.sha1 else { continue };
            let Some(version) = found.get(hash) else {
                continue;
            };
            let Some(file) = version
                .files
                .iter()
                .find(|file| file.hashes.sha1.eq_ignore_ascii_case(hash))
            else {
                continue;
            };
            swaps.insert(
                item.path.clone(),
                ModrinthSwap {
                    project_id: version.project_id.clone(),
                    version_id: version.id.clone(),
                    version_number: version.version_number.clone(),
                    file_name: file.filename.clone(),
                    same_file: true,
                    side: item.side,
                },
            );
        }
        Ok(swaps)
    }

    /// A versão compatível do mesmo projeto no Modrinth (precisa da chave da CurseForge para
    /// saber o autor e o slug do projeto). Só procura o que [`ModrinthEquivalents`] não guarda.
    async fn same_project(
        &self,
        items: &[&CfItem],
        target: &PackTarget,
        cancel: &CancellationToken,
    ) -> BTreeMap<String, ModrinthSwap> {
        let mut swaps = BTreeMap::new();
        if items.is_empty() || !self.curseforge.has_key() {
            return swaps;
        }
        let mut unknown = Vec::new();
        for item in items {
            let key = EquivalentKey::new(item.project, target);
            match self.equivalents.get(&key, Instant::now()) {
                Some(answer) => {
                    if let Some(equivalent) = answer.equivalent {
                        swaps.insert(item.path.clone(), equivalent.swap(item.side));
                    }
                }
                None => unknown.push((*item, key)),
            }
        }
        if unknown.is_empty() {
            return swaps;
        }
        let ids: Vec<u64> = unknown
            .iter()
            .map(|(item, _)| u64::from(item.project))
            .collect();
        let Ok(projects) = self.curseforge.projects(&ids, Some(cancel)).await else {
            return swaps;
        };
        // Alguns mods por vez: em fila, a primeira abertura de um pack grande levava minutos.
        let mut queue = unknown.into_iter().filter_map(|(item, key)| {
            let project = projects.iter().find(|p| p.id == u64::from(item.project))?;
            Some((item, key, project))
        });
        let mut running = JoinSet::new();
        loop {
            while running.len() < EQUIVALENT_SEARCHES && !cancel.is_cancelled() {
                let Some((item, key, project)) = queue.next() else {
                    break;
                };
                let (path, side) = (item.path.clone(), item.side);
                let search = find_equivalent(
                    self.modrinth.clone(),
                    project.clone(),
                    target.clone(),
                    cancel.clone(),
                );
                running.spawn(async move { (path, side, key, search.await) });
            }
            let Some(done) = running.join_next().await else {
                break;
            };
            let Ok((path, side, key, found)) = done else {
                tracing::warn!("Modrinth: a procura do mesmo projeto parou no meio");
                continue;
            };
            // Uma falha (ou o cancelamento) não diz nada sobre o mod: a próxima vez procura de novo.
            let Ok(equivalent) = found else { continue };
            if let Some(equivalent) = &equivalent {
                swaps.insert(path, equivalent.clone().swap(side));
            }
            self.equivalents.put(key, equivalent, Instant::now());
        }
        swaps
    }
}

/// Procura no Modrinth o projeto `project` da CurseForge. `Ok(None)`: o Modrinth respondeu e
/// não tem uma versão que sirva; `Err`: não deu para saber.
async fn find_equivalent(
    modrinth: ModrinthClient,
    project: CurseforgeProject,
    target: PackTarget,
    cancel: CancellationToken,
) -> Result<Option<Equivalent>, ()> {
    let author = project
        .authors
        .first()
        .map(|a| a.name.as_str())
        .unwrap_or_default();
    let query = SourceQuery {
        query: project.name.clone(),
        kind: ProjectKind::Mod,
        sort: SearchSort::Relevance,
        environment: None,
        include_incompatible: false,
        category: None,
        target: target.clone(),
        offset: 0,
        limit: 10,
    };
    let results = modrinth
        .search(&modrinth_query(&query), Some(&cancel))
        .await
        .map_err(|error| tracing::warn!(%error, "Modrinth: busca do mesmo projeto"))?;
    let identity = DedupIdentity {
        author,
        slug: &project.slug,
        title: &project.name,
    };
    let Some(hit) = results.hits.iter().find(|hit| {
        hit_compatible(hit, ProjectKind::Mod, &target)
            && same_project(
                identity,
                DedupIdentity {
                    author: &hit.author,
                    slug: &hit.slug,
                    title: &hit.title,
                },
            )
    }) else {
        return Ok(None);
    };
    let add = ModrinthAdd::new(modrinth);
    let found = add
        .projects(std::slice::from_ref(&hit.project_id), &cancel)
        .await
        .map_err(|error| tracing::warn!(%error, "Modrinth: mesmo projeto"))?;
    let Some(source_project) = found.first() else {
        return Ok(None);
    };
    let versions = add
        .compatible_versions(source_project, &target, &cancel)
        .await
        .map_err(|error| tracing::warn!(%error, "Modrinth: versões do mesmo projeto"))?;
    Ok(ChannelPolicy::default()
        .pick(&versions)
        .map(|version| Equivalent {
            project_id: source_project.id.clone(),
            version_id: version.id.clone(),
            version_number: version.number.clone(),
            file_name: version
                .file
                .as_ref()
                .map(|file| file.name.clone())
                .unwrap_or_default(),
        }))
}

#[async_trait::async_trait]
impl PublishCheck for CurseforgeCheck {
    type Finding = PublishFinding;
    fn id(&self) -> &'static str {
        "curseforge"
    }
    async fn run(&self, context: &PublishContext<'_>) -> Vec<PublishFinding> {
        let items = curseforge_items(context.tree);
        if items.is_empty() {
            return Vec::new();
        }
        let mut findings = Vec::new();
        let Ok(mut swaps) = self.same_files(&items, context.cancel).await else {
            return vec![PublishFinding::CheckFailed {
                check: PublishCheckId::CurseforgeOnly,
                reason: CheckFailure::Unreachable,
            }];
        };
        // Bloqueados para terceiros: precisa da chave da CurseForge.
        let mut blocked_paths = Vec::new();
        if self.curseforge.has_key() {
            let refs: Vec<FileRef> = items
                .iter()
                .map(|item| FileRef::new(u64::from(item.project), u64::from(item.file)))
                .collect();
            match self
                .curseforge
                .distribution(&refs, Some(context.cancel))
                .await
            {
                Ok(answers) => {
                    for (item, answer) in items.iter().zip(answers) {
                        if !matches!(answer.distribution, Distribution::Allowed { .. }) {
                            blocked_paths.push(item.path.clone());
                        }
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, "CurseForge: distribuição");
                    findings.push(PublishFinding::CheckFailed {
                        check: PublishCheckId::CurseforgeDistribution,
                        reason: CheckFailure::Unreachable,
                    });
                }
            }
        } else {
            findings.push(PublishFinding::CheckFailed {
                check: PublishCheckId::CurseforgeDistribution,
                reason: CheckFailure::KeyMissing,
            });
        }
        let without_same: Vec<&CfItem> = items
            .iter()
            .filter(|item| !swaps.contains_key(&item.path))
            .collect();
        let manifest = context
            .tree
            .get("pack.toml")
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|text| PackManifest::parse(text).ok())
            .map(|parsed| parsed.value);
        if let Some(target) = manifest.and_then(|m| PackTarget::from_manifest(&m).ok()) {
            swaps.extend(
                self.same_project(&without_same, &target, context.cancel)
                    .await,
            );
        }
        let to_mod = |item: &CfItem| PublishMod {
            path: item.path.clone(),
            name: item.name.clone(),
            swap: swaps.get(&item.path).cloned(),
        };
        let blocked: Vec<PublishMod> = items
            .iter()
            .filter(|item| blocked_paths.contains(&item.path))
            .map(to_mod)
            .collect();
        if !blocked.is_empty() {
            findings.insert(0, PublishFinding::CurseforgeBlocked { mods: blocked });
        }
        // Só da CurseForge (D35, CA-T18-08): todo item que os jogadores baixam pela CurseForge,
        // com a troca onde o Modrinth tem o mesmo arquivo ou o mesmo projeto. Os bloqueados já
        // aparecem no aviso acima.
        let only: Vec<PublishMod> = items
            .iter()
            .filter(|item| !blocked_paths.contains(&item.path))
            .map(to_mod)
            .collect();
        if !only.is_empty() {
            findings.push(PublishFinding::CurseforgeOnly { mods: only });
        }
        findings
    }
}

/// Hashes da árvore testada nas sessões que fecharam normalmente.
fn tested_trees(paths: &AppPaths, pack_id: PackId) -> Vec<String> {
    let dir = warden_instance::InstanceDirs::for_pack(paths, pack_id)
        .state_dir
        .join("sessions");
    let Ok(sessions) = warden_launcher::session::list_sessions(&dir) else {
        return Vec::new();
    };
    sessions
        .iter()
        .filter_map(|session| session.record.as_ref())
        .filter(|record| record.outcome == warden_launcher::outcome::Outcome::ClosedNormally)
        .filter_map(|record| {
            record
                .extra
                .get("packTree")?
                .get("hash")?
                .as_str()
                .map(ToOwned::to_owned)
        })
        .collect()
}

/// O hash da árvore da versão como o Testar a vê (L-04); `None` se faltar o `pack.toml` ou o
/// índice. A trava é de quem chama.
///
/// Com `no-internal-hashes`, a exportação preenche os hashes que o pack deixa vazios, e a árvore
/// exportada nunca é a testada: nesses packs, contam os arquivos da versão salva.
async fn tested_tree_hash(
    root: &Path,
    version: &str,
    tree: &PublishTree,
) -> Result<Option<String>, AppError> {
    let hash_of = |pack: &[u8], index: &[u8]| {
        crate::test_session::pack_tree_hash_of(pack, "index.toml", index)
    };
    let (Some(pack), Some(index)) = (tree.get("pack.toml"), tree.get("index.toml")) else {
        return Ok(None);
    };
    let no_internal_hashes = std::str::from_utf8(pack)
        .ok()
        .and_then(|text| PackManifest::parse(text).ok())
        .is_some_and(|manifest| {
            manifest.value.option("no-internal-hashes") == Some(&Value::Boolean(true))
        });
    if !no_internal_hashes {
        return Ok(Some(hash_of(pack, index)));
    }
    let snapshot = Snapshot::Version(version.to_owned());
    let (pack, index) = history(root, "conteúdo da versão", move |root| {
        let repo = PackRepo::open(root)?;
        Ok((
            repo.read_file_at(&snapshot, "pack.toml")?,
            repo.read_file_at(&snapshot, "index.toml")?,
        ))
    })
    .await?;
    Ok(pack.zip(index).map(|(pack, index)| hash_of(&pack, &index)))
}

/// Versão não testada: nenhuma sessão que fechou normalmente tem a árvore da versão.
struct UntestedCheck {
    paths: AppPaths,
    pack_id: PackId,
    /// [`tested_tree_hash`] da versão.
    tree_hash: Option<String>,
}

#[async_trait::async_trait]
impl PublishCheck for UntestedCheck {
    type Finding = PublishFinding;
    fn id(&self) -> &'static str {
        "untested"
    }
    async fn run(&self, _context: &PublishContext<'_>) -> Vec<PublishFinding> {
        let Some(hash) = &self.tree_hash else {
            return vec![PublishFinding::Untested];
        };
        let (paths, pack_id) = (self.paths.clone(), self.pack_id);
        let tested = tauri::async_runtime::spawn_blocking(move || tested_trees(&paths, pack_id))
            .await
            .unwrap_or_default();
        if tested.contains(hash) {
            Vec::new()
        } else {
            vec![PublishFinding::Untested]
        }
    }
}

/// As chaves guardadas, que a varredura procura no pack. O erro do cofre interrompe a publicação,
/// mesmo numa chave sem relação com o GitHub: sem o valor dela, não dá para saber se ela está no
/// pack, e o que foi publicado não volta.
fn stored_secrets(state: &AppState) -> Result<Vec<SecretString>, AppError> {
    Ok(state.secrets.current_values()?)
}

/// As conferências da v1, na ordem do diálogo. Registro acréscimo-apenas (gancho 1.2): a W-03
/// acrescenta "Segurança dos mods" e "Manutenção dos mods" aqui.
fn checks(
    state: &AppState,
    pack_id: PackId,
    hygiene: Vec<HygieneFinding>,
    tree_hash: Option<String>,
) -> Result<PublishChecks<PublishFinding>, AppError> {
    Ok(vec![
        Arc::new(SecretsCheck {
            stored: stored_secrets(state)?,
        }),
        Arc::new(HygieneCheck { findings: hygiene }),
        Arc::new(CurseforgeCheck {
            curseforge: inventory::curseforge(state)?,
            modrinth: state.modrinth.clone(),
            equivalents: Arc::clone(&state.modrinth_equivalents),
        }),
        Arc::new(UntestedCheck {
            paths: state.paths.clone(),
            pack_id,
            tree_hash,
        }),
    ])
}

/// Trabalho no histórico do pack, fora do executor. A trava é de quem chama.
async fn history<T: Send + 'static>(
    root: &Path,
    what: &str,
    work: impl FnOnce(&Path) -> warden_versioning::Result<T> + Send + 'static,
) -> Result<T, AppError> {
    let root = root.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || work(&root))
        .await
        .map_err(|error| AppError::internal(format!("{what}: {error}")))?
        .map_err(domain)
}

/// O que o histórico diz para as notas: a última versão publicada e o que mudou desde ela
/// (CA-T18-05).
struct NotesBase {
    last_published: Option<String>,
    changes: ChangeSet,
}

fn read_notes(repo: &PackRepo, version: &str) -> warden_versioning::Result<NotesBase> {
    Ok(NotesBase {
        last_published: repo.last_published()?.map(|version| version.to_string()),
        changes: repo.publication_changes(version, &FileNames)?,
    })
}

/// Põe nas mudanças os nomes das versões, que vêm do Modrinth: chamar sem a trava do pack.
async fn resolve_notes(state: &AppState, mut changes: ChangeSet) -> ChangeSet {
    let names = versioning::modrinth_names(Some(&state.modrinth), &changes).await;
    changes.resolve_version_names(&names);
    changes
}

/// As notas dos mods são texto livre do usuário e passam a ser publicadas: mesma conferência de
/// segredos dos arquivos enviados. Olha o que foi escrito, além do resumo montado, porque o escape
/// do Markdown (`ghp\_…`) esconde o formato de uma chave, e o erro diz onde o usuário a escreveu.
fn check_release_text(
    state: &AppState,
    player_notes: &str,
    changes: &ChangeSet,
    summary: &str,
) -> Result<(), AppError> {
    let stored = stored_secrets(state)?;
    let find = |text: &str| {
        let tree = PublishTree::from([("CHANGELOG.md".to_owned(), text.as_bytes().to_vec())]);
        scan_secrets(&tree, &stored).into_iter().next()
    };
    let error = if let Some(found) = find(player_notes) {
        warden_versioning::Error::PublishSecretInPlayerNotes { line: found.line }
    } else if let Some((name, _)) = changes
        .published_notes()
        .find(|(_, note)| find(note).is_some())
    {
        warden_versioning::Error::PublishSecretInModNote {
            name: name.to_owned(),
        }
    } else if let Some(found) = find(summary) {
        warden_versioning::Error::PublishSecretFound {
            path: found.path,
            line: found.line,
        }
    } else {
        return Ok(());
    };
    Err(domain(error))
}

async fn check_publishable(root: &Path, version: &str) -> Result<(), AppError> {
    let version = version.to_owned();
    history(root, "conferir a versão", move |root| {
        PackRepo::open(root)?.check_publishable(&version).map(drop)
    })
    .await
}

/// O diálogo "Publicar a versão X para os jogadores": avisos, bloqueios, notas e a situação
/// do GitHub. Não muda nada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn publish_plan(
    state: State<'_, AppState>,
    pack_id: PackId,
    version: String,
) -> Result<PublishPlan, AppError> {
    plan_impl(&state, &inventory::packwiz(&state)?, pack_id, version).await
}

/// As leituras do disco e do histórico ficam com a trava de leitura do pack; a CurseForge, o
/// Modrinth e o GitHub vêm depois, sem trava nenhuma (ADR-0078): uma resposta lenta não segura o
/// pack, a versão final nem a Lixeira.
///
/// O estado publicado é lido também com a trava de publicação, para não ver uma publicação pela
/// metade: com o envio no GitHub e ainda sem o registro daqui, pareceria que o GitHub mudou por
/// fora. Outra publicação ainda pode acontecer entre essa leitura e a consulta; por isso uma
/// divergência é conferida uma segunda vez, com o estado relido.
///
/// Se o que o GitHub tem é um envio anterior desta mesma versão, que chegou sem que a resposta
/// voltasse, não é divergência: publicar de novo só o registra. Quem decide é a mesma conferência
/// que a publicação faz ([`publish::already_sent`]).
pub(crate) async fn plan_impl(
    state: &AppState,
    packwiz: &Packwiz,
    pack_id: PackId,
    version: String,
) -> Result<PublishPlan, AppError> {
    let cancel = CancellationToken::new();
    let (root, tree, tree_hash) = {
        let _lock = state.locks.read(pack_id).await;
        let root = pack_root(state, pack_id)?;
        check_publishable(&root, &version).await?;
        let tree = version_tree(state, packwiz, &root, &version, &cancel).await?;
        let tree_hash = tested_tree_hash(&root, &version, &tree.files).await?;
        (root, tree, tree_hash)
    };
    let context = PublishContext {
        root: &root,
        version: &version,
        tree: &tree.files,
        cancel: &cancel,
    };
    let findings = run_checks(
        &checks(state, pack_id, tree.hygiene.clone(), tree_hash)?,
        &context,
    )
    .await;
    let link = stored_link(state, pack_id)?;
    let token_configured = state.secrets.status()?.github;
    let github = match &link {
        Some(link) if token_configured => Some((client(state).await?, link.repo())),
        _ => None,
    };
    let mut diverged: Option<RemoteRefs> = None;
    let (base, remote) = loop {
        let (base, line_tip, sent) = {
            let _publishing = state.locks.publishing(pack_id).await;
            let _lock = state.locks.read(pack_id).await;
            let (version, seen) = (version.clone(), diverged.clone());
            let root = pack_root(state, pack_id)?;
            history(&root, "estado da publicação", move |root| {
                let repo = PackRepo::open(root)?;
                repo.check_publishable(&version)?;
                let line_tip = repo.publish_line_tip()?;
                let sent = match seen {
                    Some(seen) if publish::already_sent(root, &seen, &version)? => {
                        Some(RemoteStatus {
                            in_sync: true,
                            ..seen.status(line_tip)
                        })
                    }
                    _ => None,
                };
                Ok((read_notes(&repo, &version)?, line_tip, sent))
            })
            .await?
        };
        if sent.is_some() {
            break (base, sent);
        }
        let Some((client, repo)) = &github else {
            break (base, None);
        };
        let refs = publish::read_remote(client, repo, &cancel)
            .await
            .map_err(domain)?;
        let remote = refs.status(line_tip);
        if remote.in_sync || diverged.is_some() {
            break (base, Some(remote));
        }
        diverged = Some(refs);
    };
    let last_published = base.last_published;
    let changes = resolve_notes(state, base.changes).await;
    let notes = changelog::render_body("", &changes);
    Ok(PublishPlan {
        notes_with_mod_notes: changelog::render_summary("", &changes, true),
        version,
        last_published,
        notes,
        blocked: findings.iter().any(PublishFindingKind::blocks),
        findings,
        files: u32::try_from(tree.files.len()).unwrap_or(u32::MAX),
        link: link.as_ref().map(crate::commands::github::view),
        token_configured,
        remote,
    })
}

/// Publica a versão final: confere de novo o que bloqueia, envia e cria a Release.
///
/// Erros: `versioning.PUBLISH_SECRET_FOUND` (e `_IN_PLAYER_NOTES` / `_IN_MOD_NOTE`), `PUBLISH_BLOCKED` e os do cofre
/// (`secrets.VAULT_UNAVAILABLE` / `VAULT_FAILED`), com nada enviado; `GITHUB_NOT_LINKED`,
/// `REMOTE_DIVERGED`, `RELEASE_PENDING` (enviado; só a Release falhou) e os do GitHub.
#[tauri::command]
#[specta::specta]
pub(crate) async fn publish_run(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    request: PublishRunRequest,
) -> Result<Published, AppError> {
    let operation = state.operations.start(PUBLISH_RUN, Some(pack_id), false);
    let result = run_impl(&state, &operation, pack_id, &request).await;
    // A versão passa a "publicada" também com a Release pendente.
    notify_changed(&app, pack_id, vec![PackArea::History]);
    operation.finish(result)
}

/// O que uma publicação lê do pack antes de ir à rede.
struct VersionToPublish {
    root: PathBuf,
    link: StoredLink,
    tree: PublishTree,
    changes: ChangeSet,
    meta: PackMeta,
}

/// Lê e confere a versão e as notas para os jogadores, com a trava de leitura. Nada bloqueado
/// passa daqui.
async fn read_version(
    state: &AppState,
    operation: &OperationHandle,
    pack_id: PackId,
    version: &str,
    player_notes: &str,
) -> Result<VersionToPublish, AppError> {
    let _lock = state.locks.read_for(pack_id, operation).await;
    let root = pack_root(state, pack_id)?;
    let link = linked(state, pack_id)?;
    check_publishable(&root, version).await?;
    let packwiz = inventory::packwiz(state)?;
    let tree = version_tree(state, &packwiz, &root, version, operation.token()).await?;
    let stored = stored_secrets(state)?;
    let secret = scan_secrets(&tree.files, &stored)
        .into_iter()
        .next()
        .map(|found| (found.path, found.line))
        .or_else(|| {
            scan_player_notes(player_notes, &stored)
                .map(|line| (PLAYER_NOTES_FIELD.to_owned(), line))
        });
    if let Some((path, line)) = secret {
        return Err(domain(warden_versioning::Error::PublishSecretFound {
            path,
            line,
        }));
    }
    if !tree.hygiene.is_empty() {
        return Err(domain(warden_versioning::Error::PublishBlocked {
            count: tree.hygiene.len(),
        }));
    }
    let meta = read_meta(&root).map_err(|error| AppError::from_domain(&error))?;
    let version = version.to_owned();
    let base = history(&root, "notas da versão", move |root| {
        read_notes(&PackRepo::open(root)?, &version)
    })
    .await?;
    Ok(VersionToPublish {
        root,
        link,
        tree: tree.files,
        changes: base.changes,
        meta,
    })
}

/// As etapas de uma publicação (ADR-0078). A trava de publicação fica do começo ao fim, para
/// duas publicações do mesmo pack não correrem juntas; a do pack, só nas etapas locais.
///
/// A pasta e o repositório são os da primeira etapa: pedidos de novo depois do envio, o registro
/// falharia se a pessoa tivesse retirado o pack da lista, com a versão já no ar.
pub(crate) async fn run_impl(
    state: &AppState,
    operation: &OperationHandle,
    pack_id: PackId,
    request: &PublishRunRequest,
) -> Result<Published, AppError> {
    let _publishing = state.locks.publishing_for(pack_id, operation).await;
    let cancel = operation.token();
    let when = moment_now(request.utc_offset_minutes)?;
    let VersionToPublish {
        root,
        link,
        tree,
        changes,
        meta,
    } = read_version(
        state,
        operation,
        pack_id,
        &request.version,
        &request.player_notes,
    )
    .await?;

    let changes = resolve_notes(state, changes).await;
    let notes =
        changelog::render_summary(&request.player_notes, &changes, request.include_mod_notes);
    if request.include_mod_notes {
        check_release_text(state, &request.player_notes, &changes, &notes)?;
    }
    let client = client(state).await?;
    let login = client.user(Some(cancel)).await.map_err(domain)?;
    let remote = publish::read_remote(&client, &link.repo(), cancel)
        .await
        .map_err(domain)?;

    let ready = {
        let _lock = state.locks.read_for(pack_id, operation).await;
        let version = request.version.clone();
        let replace = request.replace_remote.clone();
        // Só grava objetos soltos: nenhuma referência muda até o registro.
        history(&root, "montar a publicação", move |root| {
            let publish_request = PublishRequest {
                version: &version,
                tree: &tree,
                notes: &notes,
                pack_name: &meta.name,
                identity: &Identity::for_pack(&meta.author, Some(&login)),
                when,
            };
            publish::prepare(root, &remote, &publish_request, replace.as_ref())
        })
        .await?
    };

    publish::send(&client, &ready, cancel)
        .await
        .map_err(domain)?;

    // Daqui em diante a versão está no ar.
    let ready = {
        let _lock = state.locks.write_for(pack_id, operation).await;
        history(&root, "registrar a publicação", move |root| {
            publish::record_publication(root, &ready)?;
            Ok(ready)
        })
        .await?
    };

    let release = publish::create_release(&client, &ready)
        .await
        .map_err(domain)?;

    let _lock = state.locks.write_for(pack_id, operation).await;
    let version = ready.publication().version.clone();
    history(&root, "registrar a Release", move |root| {
        publish::record_release(root, &version)
    })
    .await?;
    Ok(ready.into_published(&client, release))
}

/// O repositório do pack. Erro `GITHUB_NOT_LINKED` se não houver.
fn linked(state: &AppState, pack_id: PackId) -> Result<StoredLink, AppError> {
    stored_link(state, pack_id)?.ok_or_else(|| domain(warden_versioning::Error::GithubNotLinked))
}

/// "Tentar de novo" de uma versão publicada com a Release pendente: cria só a Release.
#[tauri::command]
#[specta::specta]
pub(crate) async fn publish_retry_release(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    version: String,
) -> Result<Published, AppError> {
    let result = retry_release_impl(&state, pack_id, &version).await;
    notify_changed(&app, pack_id, vec![PackArea::History]);
    result
}

/// Como [`run_impl`]: a trava de publicação do começo ao fim, e a do pack só para ler as notas
/// gravadas na publicação e para registrar a Release.
pub(crate) async fn retry_release_impl(
    state: &AppState,
    pack_id: PackId,
    version: &str,
) -> Result<Published, AppError> {
    let _publishing = state.locks.publishing(pack_id).await;
    let version = parse_version(version).map_err(domain)?;
    let (root, repo, (name, notes)) = {
        let _lock = state.locks.read(pack_id).await;
        let root = pack_root(state, pack_id)?;
        let repo = linked(state, pack_id)?.repo();
        let version = version.clone();
        let text = history(&root, "ler a publicação", move |root| {
            PackRepo::open(root)?.published_release_text(&version)
        })
        .await?;
        (root, repo, text)
    };

    let client = client(state).await?;
    let release = client
        .create_release(&repo, &tag_name(&version), &name, &notes)
        .await
        .map_err(domain)?;

    let published = Published {
        version: version.to_string(),
        pack_link: client.endpoints().pack_link(&repo),
        release,
        notes,
    };
    let _lock = state.locks.write(pack_id).await;
    history(&root, "registrar a Release", move |root| {
        publish::record_release(root, &version)
    })
    .await?;
    Ok(published)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::UNIX_EPOCH;

    use serde_json::json;
    use sha1::{Digest as _, Sha1};
    use warden_http::{HttpClient, HttpConfig};
    use warden_launcher::outcome::{CrashArtifacts, Outcome};
    use warden_launcher::process::GameExit;
    use warden_launcher::session::{SessionDir, SessionRecord};
    use warden_launcher::{GameSpec, LoaderSpec};
    use warden_packwiz::{CurseForgeFile, HashFormat, Side};
    use warden_project::transaction::PackTransaction;
    use warden_secrets::SecretKind;
    use warden_versioning::{InitialPoint, SaveVersion};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::commands::inventory::tests::{packwiz_binary, registered_pack, test_packwiz};
    use crate::state::tests::test_state;

    const GHP: &str = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";

    fn sha1_hex(bytes: &[u8]) -> String {
        hex::encode(Sha1::digest(bytes))
    }

    fn cf_metafile(name: &str, project: u32, file: u32, bytes: &[u8]) -> String {
        Metafile::curseforge(
            &CurseForgeFile {
                name: name.into(),
                project_id: project,
                file_id: file,
                filename: format!("{name}.jar"),
                hash_format: HashFormat::Sha1,
                hash: sha1_hex(bytes),
            },
            Side::Client,
        )
        .to_toml_string()
    }

    fn when() -> warden_versioning::Moment {
        warden_versioning::Moment::new(1_790_866_800, -180)
    }

    /// Pack registrado, com histórico e a versão final 1.0.0 com `files` (relativos).
    async fn final_version(
        state: &AppState,
        dir: &std::path::Path,
        files: &[(&str, &[u8])],
    ) -> Option<(PackId, PathBuf, Packwiz)> {
        let cli = test_packwiz(state, packwiz_binary()?);
        let (pack_id, root) = registered_pack(state, dir, &cli, 0).await;
        let identity = Identity::for_pack("Autor", None);
        let repo = PackRepo::init(&root, InitialPoint::Created, &identity, when()).unwrap();
        for (relative, bytes) in files {
            let path = root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        PackTransaction::new(root.clone())
            .commit(&cli, &CancellationToken::new())
            .await
            .unwrap();
        repo.save_version(&SaveVersion {
            version: "1.0.0",
            tag_message: "## 1.0.0\n",
            identity: &identity,
            when: when(),
            mark_final: true,
        })
        .unwrap();
        Some((pack_id, root, cli))
    }

    fn record_closed_session(state: &AppState, pack_id: PackId, hash: &str, outcome: Outcome) {
        let dir = warden_instance::InstanceDirs::for_pack(&state.paths, pack_id)
            .state_dir
            .join("sessions");
        fs::create_dir_all(&dir).unwrap();
        let started = UNIX_EPOCH + Duration::from_secs(1_790_874_309);
        let session = SessionDir::create(&dir, started).unwrap();
        let spec = GameSpec::new(
            "1.20.1",
            LoaderSpec::Fabric {
                version: "0.16.9".into(),
            },
        )
        .unwrap();
        let exit = GameExit {
            outcome,
            exit_code: Some(0),
            stop_requested: false,
            duration_ms: 1000,
            artifacts: CrashArtifacts::default(),
        };
        let mut record = SessionRecord::from_exit(
            started,
            &exit,
            &spec,
            17,
            None,
            std::path::Path::new("jogo"),
        );
        record.extra.insert(
            "packTree".into(),
            json!({ "hash": hash, "head": null, "unsavedFiles": 0 }),
        );
        session.write_record(&record).unwrap();
    }

    #[tokio::test]
    async fn ca_t18_06_token_no_config_bloqueia_com_arquivo_e_linha_e_versao_nao_testada_avisa() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let token = format!("[geral]\nchave = \"{GHP}\"\n");
        let Some((pack_id, _root, cli)) = final_version(
            &state,
            dir.path(),
            &[
                ("config/x.toml", token.as_bytes()),
                ("config/ok.toml", b"a = 1\n"),
            ],
        )
        .await
        else {
            return;
        };
        let plan = plan_impl(&state, &cli, pack_id, "1.0.0".into())
            .await
            .unwrap();
        assert!(plan.blocked);
        assert!(plan.findings.iter().any(|finding| matches!(
            finding,
            PublishFinding::SecretFound { path, line } if path == "config/x.toml" && *line == 2
        )));
        assert!(
            plan.findings
                .iter()
                .any(|f| matches!(f, PublishFinding::Untested))
        );
        assert_eq!(plan.files, 4, "pack.toml, index.toml e as duas configs");
        assert!(plan.notes.contains("config/ok.toml"), "{}", plan.notes);
        assert_eq!(plan.last_published, None);
        assert!(plan.link.is_none() && !plan.token_configured && plan.remote.is_none());
        let json = serde_json::to_value(&plan.findings[0]).unwrap();
        assert_eq!(json["kind"], "secretFound");
        assert!(
            !serde_json::to_string(&plan).unwrap().contains(GHP),
            "o valor nunca vai à interface"
        );
    }

    #[tokio::test]
    async fn ca_t18_06_teste_que_fechou_normalmente_com_o_mesmo_conteudo_tira_o_aviso() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let Some((pack_id, root, cli)) =
            final_version(&state, dir.path(), &[("config/ok.toml", b"a = 1\n")]).await
        else {
            return;
        };
        let pack = fs::read(root.join("pack.toml")).unwrap();
        let index = fs::read(root.join("index.toml")).unwrap();
        let hash = crate::test_session::pack_tree_hash_of(&pack, "index.toml", &index);
        // Um teste que travou com o mesmo conteúdo não conta.
        record_closed_session(&state, pack_id, &hash, Outcome::Crashed);
        let plan = plan_impl(&state, &cli, pack_id, "1.0.0".into())
            .await
            .unwrap();
        assert!(
            plan.findings
                .iter()
                .any(|f| matches!(f, PublishFinding::Untested))
        );
        record_closed_session(&state, pack_id, &hash, Outcome::ClosedNormally);
        let plan = plan_impl(&state, &cli, pack_id, "1.0.0".into())
            .await
            .unwrap();
        assert!(
            !plan
                .findings
                .iter()
                .any(|f| matches!(f, PublishFinding::Untested)),
            "{:?}",
            plan.findings
        );
        assert!(!plan.blocked);
    }

    #[tokio::test]
    async fn versao_que_nao_e_final_nem_chega_a_exportar() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let Some((pack_id, root, cli)) =
            final_version(&state, dir.path(), &[("config/ok.toml", b"a = 1\n")]).await
        else {
            return;
        };
        PackRepo::open(&root)
            .unwrap()
            .set_final("1.0.0", false)
            .unwrap();
        let error = plan_impl(&state, &cli, pack_id, "1.0.0".into())
            .await
            .unwrap_err();
        assert_eq!(
            serde_json::to_value(error.code).unwrap(),
            json!({ "domain": "versioning", "code": "NOT_FINAL" })
        );
    }

    /// Modrinth e CurseForge simulados: `bloqueado` (CurseForge recusa terceiros, o mesmo
    /// arquivo existe no Modrinth), `jei` (permitido, o mesmo arquivo no Modrinth) e `xaero`
    /// (permitido, só na CurseForge).
    async fn servers(blocked: bool) -> (MockServer, CurseforgeCheck) {
        let server = MockServer::start().await;
        let files = json!({"data": [
            {"id": 1, "modId": 10, "fileName": "bloqueado.jar", "downloadUrl": serde_json::Value::Null, "fileLength": 1, "hashes": []},
            {"id": 2, "modId": 20, "fileName": "jei.jar", "downloadUrl": "https://edge.forgecdn.net/files/0/2/jei.jar", "fileLength": 1, "hashes": []},
            {"id": 3, "modId": 30, "fileName": "xaero.jar", "downloadUrl": "https://edge.forgecdn.net/files/0/3/xaero.jar", "fileLength": 1, "hashes": []},
        ]});
        let mut files = files;
        if !blocked {
            files["data"].as_array_mut().unwrap().remove(0);
        }
        Mock::given(method("POST"))
            .and(path("/v1/mods/files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(files))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/v1/mods"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [
                {"id": 10, "links": {"websiteUrl": "https://www.curseforge.com/minecraft/mc-mods/b"}, "allowModDistribution": false}
            ]})))
            .mount(&server)
            .await;
        let version = |id: &str, project: &str, bytes: &[u8], name: &str| {
            json!({
                "id": id, "project_id": project, "name": name, "version_number": "1.0.0",
                "version_type": "release",
                "files": [{"hashes": {"sha1": sha1_hex(bytes), "sha512": "00"},
                           "url": format!("https://cdn.modrinth.com/data/{project}/{name}.jar"),
                           "filename": format!("{name}.jar"), "primary": true, "size": 1}]
            })
        };
        Mock::given(method("POST"))
            .and(path("/v2/version_files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                sha1_hex(b"BLOQUEADO"): version("vB", "PB", b"BLOQUEADO", "bloqueado"),
                sha1_hex(b"JEI"): version("vJ", "PJ", b"JEI", "jei"),
            })))
            .mount(&server)
            .await;
        let http = HttpClient::new(HttpConfig::for_version("1")).unwrap();
        // Sem chave: a busca pelo mesmo projeto (precisa do autor na CurseForge) não roda;
        // com chave, a distribuição é conferida.
        let key = Some(SecretString::from("chave".to_owned()));
        let check = CurseforgeCheck {
            curseforge: CurseforgeClient::with_base_url(
                http.clone(),
                &format!("{}/v1", server.uri()),
                key,
            )
            .unwrap(),
            modrinth: ModrinthClient::with_base_url(http, &format!("{}/v2", server.uri()), None)
                .unwrap(),
            equivalents: Arc::default(),
        };
        (server, check)
    }

    fn tree(items: &[(&str, &str, u32, u32, &[u8])]) -> PublishTree {
        let mut tree = PublishTree::new();
        for (file, name, project, id, bytes) in items {
            tree.insert(
                format!("mods/{file}.pw.toml"),
                cf_metafile(name, *project, *id, bytes).into_bytes(),
            );
        }
        tree
    }

    async fn run(check: &CurseforgeCheck, tree: &PublishTree) -> Vec<PublishFinding> {
        let cancel = CancellationToken::new();
        check
            .run(&PublishContext {
                root: std::path::Path::new("."),
                version: "1.0.0",
                tree,
                cancel: &cancel,
            })
            .await
    }

    #[tokio::test]
    async fn ca_t18_06_mod_bloqueado_avisa_com_a_troca_pelo_mesmo_arquivo() {
        let (_server, check) = servers(true).await;
        let tree = tree(&[("bloqueado", "Bloqueado", 10, 1, b"BLOQUEADO")]);
        let findings = run(&check, &tree).await;
        let [PublishFinding::CurseforgeBlocked { mods }] = findings.as_slice() else {
            panic!("{findings:?}");
        };
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].name, "Bloqueado");
        let swap = mods[0].swap.as_ref().unwrap();
        assert!(swap.same_file);
        assert_eq!(swap.project_id, "PB");
        assert_eq!(swap.version_id, "vB");
        assert_eq!(swap.side, SideChoice::Client, "a troca mantém o lado");
        assert!(!findings[0].blocks(), "aviso, nunca bloqueio");
    }

    #[tokio::test]
    async fn ca_t18_08_dois_mods_so_da_curseforge_e_a_troca_so_no_que_existe_no_modrinth() {
        let (_server, check) = servers(false).await;
        let tree = tree(&[
            ("jei", "Just Enough Items", 20, 2, b"JEI"),
            ("xaero", "Xaero's Minimap", 30, 3, b"XAERO"),
        ]);
        let findings = run(&check, &tree).await;
        let [PublishFinding::CurseforgeOnly { mods }] = findings.as_slice() else {
            panic!("{findings:?}");
        };
        let names: Vec<&str> = mods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["Just Enough Items", "Xaero's Minimap"]);
        assert!(mods[0].swap.as_ref().is_some_and(|swap| swap.same_file));
        assert!(mods[1].swap.is_none());
        assert!(
            !findings.iter().any(PublishFindingKind::blocks),
            "não bloqueia"
        );
    }

    #[tokio::test]
    async fn ca_t18_08_a_troca_grava_o_modrinth_e_deixa_a_versao_para_salvar_de_novo() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let jei = cf_metafile("Just Enough Items", 20, 2, b"JEI");
        let Some((_, root, cli)) =
            final_version(&state, dir.path(), &[("mods/jei.pw.toml", jei.as_bytes())]).await
        else {
            return;
        };
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/projects"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
                "id": "PJ", "slug": "jei", "title": "Just Enough Items", "project_type": "mod",
                "description": "", "client_side": "required", "server_side": "optional",
                "categories": [], "versions": ["vJ"], "downloads": 1, "followers": 1,
                "updated": "2026-01-01T00:00:00Z", "published": "2026-01-01T00:00:00Z",
                "team": "t", "license": {"id": "MIT"}, "status": "approved",
                "game_versions": ["1.20.1"], "loaders": ["fabric"]
            }])))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v2/versions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
                "id": "vJ", "project_id": "PJ", "author_id": "a", "name": "JEI",
                "version_number": "1.0.0", "version_type": "release",
                "game_versions": ["1.20.1"], "loaders": ["fabric"], "featured": true,
                "date_published": "2026-01-01T00:00:00Z", "downloads": 1,
                "files": [{"hashes": {"sha1": sha1_hex(b"JEI"), "sha512": "ab".repeat(64)},
                           "url": "https://cdn.modrinth.com/data/PJ/versions/vJ/jei.jar",
                           "filename": "jei.jar", "primary": true, "size": 3}],
                "dependencies": []
            }])))
            .mount(&server)
            .await;
        let http = HttpClient::new(HttpConfig::for_version("1")).unwrap();
        let modrinth =
            ModrinthClient::with_base_url(http, &format!("{}/v2", server.uri()), None).unwrap();
        let sources =
            warden_project::add::AddSources::new().with(Arc::new(ModrinthAdd::new(modrinth)));
        // O que a interface manda no "Trocar pelo Modrinth" (o mesmo `add_apply` do Adicionar).
        let request: warden_project::add::AddApplyRequest = serde_json::from_value(json!({
            "items": [{"source": "modrinth", "projectId": "PJ", "versionId": "vJ",
                       "side": "client", "replaces": "mods/jei.pw.toml"}]
        }))
        .unwrap();
        let result = warden_project::add::add_apply(
            &root,
            &sources,
            &request,
            &cli,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(result.removed, vec!["mods/jei.pw.toml"]);
        let added = &result.added[0].path;
        let metafile = Metafile::parse(&fs::read_to_string(root.join(added)).unwrap())
            .unwrap()
            .value;
        assert_eq!(metafile.modrinth_ids(), Some(("PJ", "vJ")));
        assert_eq!(metafile.side, Side::Client);
        let unsaved = PackRepo::open(&root).unwrap().unsaved_changes().unwrap();
        assert!(!unsaved.is_empty(), "a versão precisa ser salva de novo");
    }

    /// Com `no-internal-hashes`, a árvore exportada tem os hashes que o Testar não viu.
    #[tokio::test]
    async fn versao_testada_com_no_internal_hashes_nao_recebe_o_aviso() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let mut manifest = PackManifest::new("Externo", "1.20.1");
        manifest.set_option("no-internal-hashes", Value::Boolean(true));
        let manifest = manifest.to_toml_string();
        let Some((pack_id, root, cli)) = final_version(
            &state,
            dir.path(),
            &[
                ("pack.toml", manifest.as_bytes()),
                ("config/ok.toml", b"a = 1\n"),
            ],
        )
        .await
        else {
            return;
        };
        let untested = |plan: &PublishPlan| {
            plan.findings
                .iter()
                .any(|f| matches!(f, PublishFinding::Untested))
        };
        let plan = plan_impl(&state, &cli, pack_id, "1.0.0".into())
            .await
            .unwrap();
        assert!(untested(&plan), "nenhum teste ainda");
        let hash = crate::test_session::pack_tree_hash(&root, "index.toml").unwrap();
        record_closed_session(&state, pack_id, &hash, Outcome::ClosedNormally);
        let plan = plan_impl(&state, &cli, pack_id, "1.0.0".into())
            .await
            .unwrap();
        assert!(!untested(&plan), "{:?}", plan.findings);
    }

    /// A CurseForge com `files` e `projects`, e um Modrinth que não reconhece nenhum arquivo pelo
    /// SHA-1: sobra procurar o mesmo projeto.
    async fn curseforge_only_server(
        files: Vec<serde_json::Value>,
        projects: Vec<serde_json::Value>,
    ) -> MockServer {
        let server = MockServer::start().await;
        for (route, data) in [("/v1/mods/files", files), ("/v1/mods", projects)] {
            Mock::given(method("POST"))
                .and(path(route))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": data})))
                .mount(&server)
                .await;
        }
        Mock::given(method("POST"))
            .and(path("/v2/version_files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
            .mount(&server)
            .await;
        server
    }

    /// Cinco mods sem o mesmo arquivo no Modrinth, de projetos 40 a 44 da CurseForge. O 40
    /// ("Create") tem o mesmo projeto no Modrinth; os outros, não. `search_failures` buscas
    /// falham antes de o Modrinth responder.
    async fn equivalents_server(search_failures: u64) -> MockServer {
        let ids = 40..45_u32;
        let files: Vec<_> = ids
            .clone()
            .map(|id| {
                json!({"id": id, "modId": id, "fileName": format!("m{id}.jar"),
                       "downloadUrl": format!("https://edge.forgecdn.net/files/0/{id}/m{id}.jar"),
                       "fileLength": 1, "hashes": []})
            })
            .collect();
        let projects: Vec<_> = ids
            .map(|id| {
                let name = if id == 40 {
                    "Create".to_owned()
                } else {
                    format!("Mod {id}")
                };
                json!({"id": id, "name": name, "slug": name.to_lowercase().replace(' ', "-"),
                       "authors": [{"id": 1, "name": "simibubi"}], "allowModDistribution": true})
            })
            .collect();
        let server = curseforge_only_server(files, projects).await;
        if search_failures > 0 {
            // 400: o cliente não tenta de novo sozinho.
            Mock::given(method("GET"))
                .and(path("/v2/search"))
                .respond_with(ResponseTemplate::new(400))
                .up_to_n_times(search_failures)
                .mount(&server)
                .await;
        }
        Mock::given(method("GET"))
            .and(path("/v2/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "hits": [{"project_id": "PC", "project_type": "mod", "slug": "create",
                          "author": "simibubi", "title": "Create", "categories": ["fabric"],
                          "versions": ["1.20.1", "1.21.1"]}],
                "offset": 0, "limit": 10, "total_hits": 1
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v2/projects"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
                "id": "PC", "slug": "create", "title": "Create", "project_type": "mod",
                "description": "", "client_side": "required", "server_side": "required",
                "categories": [], "versions": ["vC"], "downloads": 1, "followers": 1,
                "updated": "2026-01-01T00:00:00Z", "published": "2026-01-01T00:00:00Z",
                "team": "t", "license": {"id": "MIT"}, "status": "approved",
                "game_versions": ["1.20.1", "1.21.1"], "loaders": ["fabric"]
            }])))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v2/project/PC/version"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
                "id": "vC", "project_id": "PC", "author_id": "a", "name": "Create",
                "version_number": "6.0.0", "version_type": "release",
                "game_versions": ["1.20.1", "1.21.1"], "loaders": ["fabric"], "featured": true,
                "date_published": "2026-01-01T00:00:00Z", "downloads": 1,
                "files": [{"hashes": {"sha1": sha1_hex(b"C"), "sha512": "ab".repeat(64)},
                           "url": "https://cdn.modrinth.com/data/PC/versions/vC/create.jar",
                           "filename": "create.jar", "primary": true, "size": 3}],
                "dependencies": []
            }])))
            .mount(&server)
            .await;
        server
    }

    /// Uma conferência nova, como em cada abertura do diálogo, com as respostas da sessão.
    fn equivalents_check(
        server: &MockServer,
        equivalents: &Arc<ModrinthEquivalents>,
    ) -> CurseforgeCheck {
        let http = HttpClient::new(HttpConfig::for_version("1")).unwrap();
        CurseforgeCheck {
            curseforge: CurseforgeClient::with_base_url(
                http.clone(),
                &format!("{}/v1", server.uri()),
                Some(SecretString::from("chave".to_owned())),
            )
            .unwrap(),
            modrinth: ModrinthClient::with_base_url(http, &format!("{}/v2", server.uri()), None)
                .unwrap(),
            equivalents: Arc::clone(equivalents),
        }
    }

    /// Os cinco mods de [`equivalents_server`] num pack Fabric.
    fn equivalents_tree(minecraft: &str) -> PublishTree {
        let mut tree = tree(&[
            ("create", "Create", 40, 40, b"M40"),
            ("m41", "Mod 41", 41, 41, b"M41"),
            ("m42", "Mod 42", 42, 42, b"M42"),
            ("m43", "Mod 43", 43, 43, b"M43"),
            ("m44", "Mod 44", 44, 44, b"M44"),
        ]);
        let mut manifest = PackManifest::new("Vale", minecraft);
        manifest
            .versions
            .get_or_insert_with(BTreeMap::new)
            .insert("fabric".into(), "0.16.0".into());
        tree.insert("pack.toml".into(), manifest.to_toml_string().into_bytes());
        tree
    }

    fn swaps(findings: &[PublishFinding]) -> Vec<(&str, &ModrinthSwap)> {
        let [PublishFinding::CurseforgeOnly { mods }] = findings else {
            panic!("{findings:?}");
        };
        assert_eq!(mods.len(), 5);
        mods.iter()
            .filter_map(|m| Some((m.path.as_str(), m.swap.as_ref()?)))
            .collect()
    }

    async fn searches(server: &MockServer) -> usize {
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|request| request.url.path() == "/v2/search")
            .count()
    }

    const SLOW_ANSWER: Duration = Duration::from_millis(200);

    /// Oito mods (projetos 50 a 57) que o Modrinth tem com outro arquivo. Cada resposta da
    /// procura pelo mesmo projeto demora [`SLOW_ANSWER`]; a chegada de cada pedido fica anotada.
    async fn slow_equivalents_server() -> (MockServer, Arc<Mutex<Vec<Instant>>>) {
        let files: Vec<_> = (50..58_u32)
            .map(|id| {
                json!({"id": id, "modId": id, "fileName": format!("m{id}.jar"),
                       "downloadUrl": format!("https://edge.forgecdn.net/files/0/{id}/m{id}.jar"),
                       "fileLength": 1, "hashes": []})
            })
            .collect();
        let projects: Vec<_> = (50..58_u32)
            .map(|id| {
                json!({"id": id, "name": format!("Mod {id}"), "slug": format!("mod-{id}"),
                       "authors": [{"id": 1, "name": "autor"}], "allowModDistribution": true})
            })
            .collect();
        let server = curseforge_only_server(files, projects).await;
        let arrivals = Arc::new(Mutex::new(Vec::new()));
        let slow = {
            let arrivals = Arc::clone(&arrivals);
            move |body: serde_json::Value| {
                arrivals.lock().unwrap().push(Instant::now());
                ResponseTemplate::new(200)
                    .set_delay(SLOW_ANSWER)
                    .set_body_json(body)
            }
        };
        let answer = slow.clone();
        Mock::given(method("GET"))
            .and(path("/v2/search"))
            .respond_with(move |request: &wiremock::Request| {
                let name = request
                    .url
                    .query_pairs()
                    .find(|(key, _)| key == "query")
                    .unwrap()
                    .1
                    .into_owned();
                let id = name.trim_start_matches("Mod ");
                answer(json!({
                    "hits": [{"project_id": format!("P{id}"), "project_type": "mod",
                              "slug": format!("mod-{id}"), "author": "autor", "title": name,
                              "categories": ["fabric"], "versions": ["1.20.1"]}],
                    "offset": 0, "limit": 10, "total_hits": 1
                }))
            })
            .mount(&server)
            .await;
        let answer = slow.clone();
        Mock::given(method("GET"))
            .and(path("/v2/projects"))
            .respond_with(move |request: &wiremock::Request| {
                let ids = request
                    .url
                    .query_pairs()
                    .find(|(key, _)| key == "ids")
                    .unwrap()
                    .1
                    .into_owned();
                let ids: Vec<String> = serde_json::from_str(&ids).unwrap();
                let id = ids[0].trim_start_matches('P');
                answer(json!([{
                    "id": ids[0], "slug": format!("mod-{id}"), "title": format!("Mod {id}"),
                    "project_type": "mod", "description": "", "client_side": "required",
                    "server_side": "required", "categories": [], "versions": [format!("v{id}")],
                    "downloads": 1, "followers": 1, "updated": "2026-01-01T00:00:00Z",
                    "published": "2026-01-01T00:00:00Z", "team": "t", "license": {"id": "MIT"},
                    "status": "approved", "game_versions": ["1.20.1"], "loaders": ["fabric"]
                }]))
            })
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(wiremock::matchers::path_regex("^/v2/project/P[0-9]+/version$"))
            .respond_with(move |request: &wiremock::Request| {
                let project = request.url.path_segments().unwrap().nth(2).unwrap();
                let id = project.trim_start_matches('P');
                slow(json!([{
                    "id": format!("v{id}"), "project_id": project, "author_id": "a",
                    "name": "Mod", "version_number": "2.0.0", "version_type": "release",
                    "game_versions": ["1.20.1"], "loaders": ["fabric"], "featured": true,
                    "date_published": "2026-01-01T00:00:00Z", "downloads": 1,
                    "files": [{"hashes": {"sha1": sha1_hex(b"X"), "sha512": "ab".repeat(64)},
                               "url": format!("https://cdn.modrinth.com/data/{project}/x.jar"),
                               "filename": format!("mod-{id}.jar"), "primary": true, "size": 3}],
                    "dependencies": []
                }]))
            })
            .mount(&server)
            .await;
        (server, arrivals)
    }

    /// pa-41: a primeira abertura procura alguns mods ao mesmo tempo, e não um por vez.
    #[tokio::test]
    async fn a_primeira_abertura_procura_alguns_mods_ao_mesmo_tempo() {
        let (server, arrivals) = slow_equivalents_server().await;
        let mods: Vec<(String, String, u32, Vec<u8>)> = (50..58_u32)
            .map(|id| {
                let bytes = format!("M{id}").into_bytes();
                (format!("m{id}"), format!("Mod {id}"), id, bytes)
            })
            .collect();
        let items: Vec<(&str, &str, u32, u32, &[u8])> = mods
            .iter()
            .map(|(file, name, id, bytes)| {
                (file.as_str(), name.as_str(), *id, *id, bytes.as_slice())
            })
            .collect();
        let mut tree = tree(&items);
        let mut manifest = PackManifest::new("Vale", "1.20.1");
        manifest
            .versions
            .get_or_insert_with(BTreeMap::new)
            .insert("fabric".into(), "0.16.0".into());
        tree.insert("pack.toml".into(), manifest.to_toml_string().into_bytes());

        let findings = run(&equivalents_check(&server, &Arc::default()), &tree).await;
        let [PublishFinding::CurseforgeOnly { mods }] = findings.as_slice() else {
            panic!("{findings:?}");
        };
        let found: Vec<(String, String)> = mods
            .iter()
            .map(|m| (m.path.clone(), m.swap.as_ref().unwrap().version_id.clone()))
            .collect();
        let expected: Vec<(String, String)> = (50..58)
            .map(|id| (format!("mods/m{id}.pw.toml"), format!("v{id}")))
            .collect();
        assert_eq!(found, expected, "cada mod com a sua resposta, na mesma ordem");

        let arrivals = arrivals.lock().unwrap().clone();
        assert_eq!(arrivals.len(), 24, "três pedidos por mod");
        // Quem chegou menos de uma demora depois de `start` ainda estava sem resposta junto.
        let peak = arrivals
            .iter()
            .map(|start| {
                arrivals
                    .iter()
                    .filter(|at| *at >= start && at.duration_since(*start) < SLOW_ANSWER)
                    .count()
            })
            .max()
            .unwrap();
        assert!((2..=4).contains(&peak), "pedidos simultâneos: {peak}");
    }

    #[tokio::test]
    async fn reabrir_o_plano_nao_repete_as_buscas_no_modrinth() {
        let server = equivalents_server(0).await;
        let known = Arc::default();
        let tree = equivalents_tree("1.20.1");
        let first = run(&equivalents_check(&server, &known), &tree).await;
        let found = swaps(&first);
        assert_eq!(found.len(), 1, "{found:?}");
        let (path, swap) = found[0];
        assert_eq!(path, "mods/create.pw.toml");
        assert_eq!((swap.version_id.as_str(), swap.same_file), ("vC", false));
        assert_eq!(swap.side, SideChoice::Client);
        assert_eq!(searches(&server).await, 5);

        let second = run(&equivalents_check(&server, &known), &tree).await;
        assert_eq!(swaps(&second), found);
        assert_eq!(
            searches(&server).await,
            5,
            "inclusive as que não acharam nada"
        );

        // O arquivo e o lado são os do pack de agora, e não os da resposta guardada.
        let mut moved = tree;
        let metafile = moved.remove("mods/create.pw.toml").unwrap();
        let metafile = String::from_utf8(metafile)
            .unwrap()
            .replace("side = \"client\"", "side = \"server\"");
        moved.insert("mods/create-novo.pw.toml".into(), metafile.into_bytes());
        let third = run(&equivalents_check(&server, &known), &moved).await;
        let (path, swap) = swaps(&third)[0];
        assert_eq!(path, "mods/create-novo.pw.toml");
        assert_eq!(swap.side, SideChoice::Server);
        assert_eq!(searches(&server).await, 5);

        // Com outro Minecraft a resposta pode ser outra: procura de novo.
        run(
            &equivalents_check(&server, &known),
            &equivalents_tree("1.21.1"),
        )
        .await;
        assert_eq!(searches(&server).await, 10);
    }

    #[tokio::test]
    async fn busca_que_falhou_no_modrinth_e_refeita_na_reabertura() {
        let server = equivalents_server(5).await;
        let known = Arc::default();
        let tree = equivalents_tree("1.20.1");
        let first = run(&equivalents_check(&server, &known), &tree).await;
        assert!(swaps(&first).is_empty());
        assert_eq!(searches(&server).await, 5);

        let second = run(&equivalents_check(&server, &known), &tree).await;
        assert_eq!(swaps(&second).len(), 1, "a falha não vira \"não achou\"");
        assert_eq!(searches(&server).await, 10);
    }

    #[test]
    fn resposta_do_modrinth_vale_trinta_minutos() {
        let target = PackTarget {
            minecraft: "1.20.1".into(),
            game_versions: vec!["1.20.1".into()],
            loaders: vec![Loader::Fabric],
        };
        let known = ModrinthEquivalents::default();
        let (key, other) = (
            EquivalentKey::new(40, &target),
            EquivalentKey::new(41, &target),
        );
        let start = Instant::now();
        known.put(key.clone(), None, start);
        let almost = start + Duration::from_mins(29);
        assert!(
            known
                .get(&key, almost)
                .is_some_and(|a| a.equivalent.is_none())
        );
        assert!(known.get(&other, almost).is_none());
        let expired = start + EQUIVALENT_TTL;
        assert!(known.get(&key, expired).is_none());
        known.put(other, None, expired);
        assert_eq!(
            known.answers.lock().unwrap().len(),
            1,
            "a vencida sai da memória"
        );
    }

    /// Sem o valor de uma chave guardada, a busca por segredos não vale: as conferências param em
    /// vez de seguir sem ela.
    #[test]
    fn chave_que_o_cofre_nao_le_para_as_conferencias() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let token = SecretString::from(GHP.to_owned());
        state.secrets.set(SecretKind::Github, &token).unwrap();
        // O cofre de teste recusa o que não é texto.
        fs::write(dir.path().join("cofre-de-teste/gemini-api-key"), [0xff]).unwrap();
        let error = checks(&state, PackId::new(), Vec::new(), None)
            .err()
            .expect("as conferências seguiram sem a chave do Gemini");
        assert_eq!(
            serde_json::to_value(error.code).unwrap(),
            json!({ "domain": "secrets", "code": "VAULT_FAILED" })
        );
        assert_eq!(error.params["secret"], "gemini");
    }
}
