//! A entrada do pré-teste (`warden_diagnostics::pretest::Input`) montada com o que o app tem
//! (ARCHITECTURE §9.2): o `pack.toml`, o inventário, os metafiles, o Java do teste, os
//! metadados das APIs (Modrinth pelo cache; CurseForge na hora, quando há chave) e, na passagem
//! completa, os jars da instância de teste (e os arquivos guardados no próprio pack).
//!
//! Tudo aqui é tolerante: API fora do ar, metafile ilegível ou jar que não abre deixam o item
//! sem aquela parte, e as regras que dependem dela simplesmente não valem para ele. Nada aqui
//! altera o pack.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use warden_core::PackId;
use warden_diagnostics::Source;
use warden_diagnostics::pretest::{
    ApiMetadata, ApiRelation, ApiRelationKind, Input, PackContext, PackItem, Pass, ReleaseChannel,
};
use warden_instance::{InstanceDirs, OptionalChoices, PlayerToolsMode};
use warden_jarmeta::{JarMetadata, Loader};
use warden_java::{JavaChoiceRequest, LoaderKind, MinecraftVersion, RuntimeId};
use warden_packwiz::{ModOption, Side};
use warden_project::dedup::{CrossIdentity, kind_of_path, same_across};
use warden_project::inventory::{InventoryItem, ItemKind, ItemSource, ItemState};
use warden_project::search::{ProjectKind, SourceId};

use super::report::CheckSetup;
use crate::commands::graph::{existing, jar_locations, read_jars};
use crate::commands::inventory::pack_root;
use crate::error::AppError;
use crate::operations::OperationHandle;
use crate::state::AppState;
use crate::test_profiles::{ProfileFields, TestProfile};
use crate::test_session::TestMode;

/// O pack lido para uma passagem.
pub(crate) struct PackSnapshot {
    /// A pasta do pack.
    pub(crate) root: PathBuf,
    /// Resumo do `pack.toml` e do índice, para saber se o relatório ficou velho.
    pub(crate) pack_hash: Option<String>,
    /// Versão do Minecraft.
    pub(crate) minecraft: Option<String>,
    /// Loader do pack (`None`: vanilla ou um que o diagnóstico não conhece).
    pub(crate) loader: Option<Loader>,
    /// Versão do loader.
    pub(crate) loader_version: Option<String>,
    /// Outras versões do Minecraft que o pack aceita (`acceptable-game-versions`).
    acceptable_game_versions: Vec<String>,
    /// Itens do inventário (todos, inclusive os inválidos, para os nomes).
    pub(crate) items: Vec<InventoryItem>,
    /// O que o diagnóstico usa de cada metafile válido, pelo caminho do item.
    metafiles: HashMap<String, MetafileInfo>,
}

/// O que o diagnóstico usa de um metafile.
struct MetafileInfo {
    /// Caminho relativo ao índice: a chave das escolhas dos opcionais.
    index_path: String,
    /// Lado.
    side: Side,
    /// Hash do arquivo baixado (`<formato>:<hash>`).
    file_hash: Option<String>,
    /// `[option]`, se for opcional.
    option: Option<ModOption>,
}

/// O teste que a verificação confere: a instância que vai abrir, como ela é montada e o perfil.
pub(crate) struct CheckTarget {
    dirs: InstanceDirs,
    mode: TestMode,
    profile: ProfileFields,
}

impl CheckTarget {
    /// O teste em andamento.
    pub(crate) fn of_test(dirs: &InstanceDirs, mode: TestMode, profile: &TestProfile) -> Self {
        Self {
            dirs: dirs.clone(),
            mode,
            profile: profile.fields.clone(),
        }
    }

    /// O próximo teste do pack num modo, com o perfil ativo ("Verificar agora": o normal).
    pub(crate) fn next_test(
        state: &AppState,
        pack_id: PackId,
        mode: TestMode,
    ) -> Result<Self, AppError> {
        Ok(Self::of_test(
            &InstanceDirs::for_pack(&state.paths, pack_id),
            mode,
            &crate::test_profiles::resolve(state, pack_id, None)?,
        ))
    }

    /// A pasta do jogo que vai abrir.
    pub(crate) fn game_dir(&self) -> &Path {
        &self.dirs.game_dir
    }

    /// Se é a instância limpa do "Testar como o jogador recebe", montada pelo packwiz-installer.
    fn as_player(&self) -> bool {
        self.mode == TestMode::AsPlayer
    }

    /// As escolhas dos opcionais: as do perfil ou, sem elas, as gravadas na instância. `None`: o
    /// packwiz-installer sem janela (`-g`) liga todos.
    fn choices(&self) -> Result<Option<OptionalChoices>, AppError> {
        if self.as_player() {
            return Ok(None);
        }
        if let Some(choices) = &self.profile.optionals {
            return Ok(Some(OptionalChoices {
                choices: choices.clone(),
            }));
        }
        OptionalChoices::load(&self.dirs.state_dir)
            .map(Some)
            .map_err(|error| AppError::from_domain(&error))
    }

    /// Os opcionais ligados neste teste.
    fn optionals(&self, snapshot: &PackSnapshot) -> Result<OptionalChoices, AppError> {
        Ok(self.choices()?.unwrap_or_else(|| {
            let paths = snapshot.metafiles.values();
            OptionalChoices::all_enabled(paths.map(|meta| meta.index_path.as_str()))
        }))
    }

    /// O que o resultado usa deste teste e fica fora do pack, para saber se o relatório ficou
    /// velho.
    pub(crate) fn setup(&self) -> Result<CheckSetup, AppError> {
        Ok(CheckSetup {
            mode: self.mode,
            java: self.profile.java.clone(),
            optionals: self.choices()?.map(|optionals| optionals.choices),
        })
    }

    /// As ferramentas do jogador que este teste deixa de fora (o Crash Assistant no teste
    /// normal; D16).
    fn left_out_tools(&self, root: &Path) -> BTreeSet<String> {
        let mode = if self.as_player() {
            PlayerToolsMode::AsPlayer
        } else {
            PlayerToolsMode::Normal
        };
        warden_instance::player_tools::excluded_paths(root, &mode)
    }
}

impl PackSnapshot {
    /// Se a instância do teste recebe este item: do lado do cliente, sem ser opcional desligado
    /// nem ferramenta que o teste deixa de fora. O mesmo filtro da materialização.
    fn goes_to_test(
        &self,
        item: &InventoryItem,
        choices: &OptionalChoices,
        left_out_tools: &BTreeSet<String>,
    ) -> bool {
        if left_out_tools.contains(&item.path) {
            return false;
        }
        // Arquivo guardado no pack: sem lado nem `[option]`, vai sempre.
        self.metafiles.get(&item.path).is_none_or(|meta| {
            meta.side.on_client() && choices.is_enabled(&meta.index_path, meta.option.as_ref())
        })
    }
}

/// Lê o pack (com a trava de leitura, solta antes de qualquer rede).
pub(crate) async fn read_snapshot(
    state: &AppState,
    pack_id: PackId,
    operation: Option<&OperationHandle>,
) -> Result<PackSnapshot, AppError> {
    let _lock = match operation {
        Some(handle) => state.locks.read_for(pack_id, handle).await,
        None => state.locks.read(pack_id).await,
    };
    let root = pack_root(state, pack_id)?;
    // Sem o cliente do Modrinth: só o disco (nomes, versões e lados vêm dos metafiles).
    let inventory = warden_project::inventory::inventory(&root, None)
        .await
        .map_err(|error| AppError::from_domain(&error))?;
    let read_root = root.clone();
    tokio::task::spawn_blocking(move || snapshot_of(read_root, inventory.items))
        .await
        .map_err(|error| AppError::internal(format!("ler o pack para o diagnóstico: {error}")))?
}

fn snapshot_of(root: PathBuf, items: Vec<InventoryItem>) -> Result<PackSnapshot, AppError> {
    let domain = |error: warden_project::Error| AppError::from_domain(&error);
    let meta = warden_project::meta::read_meta(&root).map_err(domain)?;
    let read = warden_packwiz::read_pack(&root).map_err(|error| AppError::from_domain(&error))?;
    let index_file = read.pack.value.index.file.clone();
    let index_dir = Path::new(&index_file)
        .parent()
        .map(|parent| parent.to_string_lossy().replace('\\', "/"))
        .filter(|parent| !parent.is_empty());
    let metafiles = read
        .metafiles
        .iter()
        .filter_map(|entry| {
            let parsed = entry.result.as_ref().ok()?;
            let path = match &index_dir {
                Some(dir) => format!("{dir}/{}", entry.path),
                None => entry.path.clone(),
            };
            let download = &parsed.value.download;
            let hash = (!download.hash.is_empty())
                .then(|| format!("{}:{}", download.hash_format, download.hash.to_lowercase()));
            let info = MetafileInfo {
                index_path: entry.path.clone(),
                side: parsed.value.side.clone(),
                file_hash: hash,
                option: parsed.value.option.clone(),
            };
            Some((path, info))
        })
        .collect();
    let pack_hash = crate::test_session::pack_tree_hash(&root, &index_file)
        .inspect_err(|error| tracing::warn!(%error, "resumo do pack não calculado"))
        .ok();
    Ok(PackSnapshot {
        root,
        pack_hash,
        minecraft: meta.minecraft,
        loader: meta.loader.as_deref().and_then(diagnostics_loader),
        loader_version: meta.loader_version,
        acceptable_game_versions: read
            .pack
            .value
            .acceptable_game_versions()
            .into_iter()
            .map(str::to_owned)
            .collect(),
        items,
        metafiles,
    })
}

/// O loader do diagnóstico pela chave do `pack.toml`.
pub(crate) fn diagnostics_loader(key: &str) -> Option<Loader> {
    match key {
        "fabric" => Some(Loader::Fabric),
        "quilt" => Some(Loader::Quilt),
        "forge" => Some(Loader::Forge),
        "neoforge" => Some(Loader::NeoForge),
        _ => None,
    }
}

fn java_loader(loader: Loader) -> LoaderKind {
    match loader {
        Loader::Fabric => LoaderKind::Fabric,
        Loader::Quilt => LoaderKind::Quilt,
        Loader::Forge => LoaderKind::Forge,
        Loader::NeoForge => LoaderKind::NeoForge,
    }
}

/// Itens que entram no diagnóstico: mods, resource packs e shaders com o arquivo legível.
pub(super) fn checked(item: &InventoryItem) -> bool {
    item.state == ItemState::Ok
        && matches!(
            item.kind,
            ItemKind::Mod | ItemKind::ResourcePack | ItemKind::Shader
        )
}

/// A entrada montada e o que ela ajuda a mostrar.
pub(crate) struct Built {
    /// A entrada das regras.
    pub(crate) input: Input,
    /// Mod id (dos jars lidos) → caminho do item.
    pub(crate) mod_paths: HashMap<String, String>,
    /// Mod id → nome declarado no jar.
    pub(crate) mod_names: HashMap<String, String>,
    /// Os mods que a instância do teste recebe (vazio na passagem rápida).
    pub(crate) test_mods: Vec<InventoryItem>,
}

impl Built {
    /// A passagem que valeu (a completa vira rápida quando falta o jar de algum mod do teste).
    pub(crate) fn pass(&self) -> Pass {
        self.input.pass
    }
}

/// Monta a entrada de uma passagem para o teste `target`. `None` quando o pack não tem loader conhecido ou versão
/// do Minecraft (vanilla: não há regras de mods para conferir).
pub(crate) async fn build_input(
    state: &AppState,
    target: &CheckTarget,
    snapshot: &PackSnapshot,
    pass: Pass,
) -> Result<Option<Built>, AppError> {
    let (Some(loader), Some(minecraft)) = (snapshot.loader, snapshot.minecraft.clone()) else {
        return Ok(None);
    };
    let loader_version = snapshot.loader_version.clone().unwrap_or_default();
    let user_java = target.profile.java.clone();
    let (java_major, minimum_java_major) =
        java_for(state, user_java, &minecraft, loader, &loader_version);

    let candidates: Vec<&InventoryItem> =
        snapshot.items.iter().filter(|item| checked(item)).collect();
    let mut stores = api_metadata(state, &candidates, &snapshot.metafiles).await;

    let mut pass = pass;
    let mut jars = HashMap::new();
    let mut test_mods = Vec::new();
    if pass == Pass::Complete {
        // Só os mods que a instância do teste recebe: os só de servidor e, no teste normal, os
        // opcionais desligados e o Crash Assistant nunca têm jar lá, e a cópia que sobrou de um
        // deles não vale.
        let choices = target.optionals(snapshot)?;
        let left_out = target.left_out_tools(&snapshot.root);
        let expected: Vec<&InventoryItem> = candidates
            .iter()
            .copied()
            .filter(|item| {
                item.kind == ItemKind::Mod && snapshot.goes_to_test(item, &choices, &left_out)
            })
            .collect();
        jars = read_pack_jars(target, snapshot, &expected).await?;

        // Sem o jar de algum deles (pack nunca testado, mod novo que ainda não foi baixado), a
        // passagem completa daria aquele mod como ausente e acusaria dependências que estão no
        // pack: vale a rápida, e a completa fica para a "Verificação final" do Testar.
        let missing: Vec<&str> = expected
            .iter()
            .map(|item| item.path.as_str())
            .filter(|path| !jars.contains_key(*path))
            .collect();
        if missing.is_empty() {
            test_mods = expected.into_iter().cloned().collect();
        } else {
            tracing::info!(
                mods = expected.len(),
                ?missing,
                "faltam jars de mods; verificação rápida no lugar da completa"
            );
            pass = Pass::Quick;
        }
    }

    let (mod_paths, mod_names) = mod_maps(loader, &candidates, &jars);

    let items = candidates
        .iter()
        .map(|item| {
            let meta = snapshot.metafiles.get(&item.path);
            PackItem {
                path: item.path.clone(),
                filename: item
                    .file_name
                    .clone()
                    .unwrap_or_else(|| file_name_of(&item.path)),
                side: meta.map_or(Side::Unset, |meta| meta.side.clone()),
                file_hash: meta.and_then(|meta| meta.file_hash.clone()),
                projects: stores.projects.remove(&item.path).unwrap_or_default(),
                api: stores.api.remove(&item.path),
                jar: jars.remove(&item.path),
                accepted_minecraft_versions: Vec::new(),
                resource_pack_format: None,
            }
        })
        .collect();

    Ok(Some(Built {
        input: Input {
            pack: PackContext {
                minecraft,
                minecraft_release_target: None,
                loader,
                loader_version,
                language_loader_versions: HashMap::new(),
                java_major,
                minimum_java_major,
                resource_pack_format: None,
                acceptable_game_versions: snapshot.acceptable_game_versions.clone(),
            },
            items,
            pass,
        },
        mod_paths,
        mod_names,
        test_mods,
    }))
}

/// Os jars dos mods dados: o arquivo guardado no pack ou, para os baixados, a cópia da instância do
/// teste com o nome do metafile (um mod atualizado tem outro nome e fica sem jar). No "como o
/// jogador recebe", só o que chegou à instância limpa: o link pode entregar outra versão do pack.
async fn read_pack_jars(
    target: &CheckTarget,
    snapshot: &PackSnapshot,
    mods: &[&InventoryItem],
) -> Result<HashMap<String, JarMetadata>, AppError> {
    let game_dir = target.game_dir();
    let paths: Vec<(usize, PathBuf)> = mods
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let mut places = jar_locations(item, &snapshot.root, game_dir);
            if target.as_player() {
                places.retain(|path| path.starts_with(game_dir));
            } else {
                // O arquivo guardado no pack é a verdade; a cópia da instância pode ser velha.
                places.reverse();
            }
            existing(&places).map(|(path, _, _)| (index, path.clone()))
        })
        .collect();
    let read = tokio::task::spawn_blocking(move || read_jars(paths))
        .await
        .map_err(|error| AppError::internal(format!("ler os jars do pack: {error}")))?;
    Ok(read
        .into_iter()
        .filter_map(|(index, meta)| Some((mods.get(index)?.path.clone(), meta)))
        .collect())
}

/// Mod id → caminho do item e mod id → nome declarado, pelos jars lidos.
fn mod_maps(
    loader: Loader,
    candidates: &[&InventoryItem],
    jars: &HashMap<String, JarMetadata>,
) -> (HashMap<String, String>, HashMap<String, String>) {
    let mut mod_paths = HashMap::new();
    let mut mod_names = HashMap::new();
    for item in candidates {
        let Some(jar) = jars.get(&item.path) else {
            continue;
        };
        for meta in jar.effective_mods_for_loader(loader) {
            mod_paths
                .entry(meta.id.clone())
                .or_insert_with(|| item.path.clone());
            if let Some(name) = meta.name.as_ref().filter(|name| !name.trim().is_empty()) {
                mod_names
                    .entry(meta.id.clone())
                    .or_insert_with(|| name.clone());
            }
        }
    }
    (mod_paths, mod_names)
}

fn file_name_of(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_owned()
}

/// O Java do teste (a mesma escolha do Testar, com o Java do perfil) e o mais antigo que a faixa
/// do Minecraft aceita.
///
/// Sem decisão possível (versão que a tabela não conhece e sem o JSON da versão), as regras de
/// Java ficam de fora: `u16::MAX` não acusa nenhuma classe e não há mínimo.
fn java_for(
    state: &AppState,
    user_choice: Option<RuntimeId>,
    minecraft: &str,
    loader: Loader,
    loader_version: &str,
) -> (u16, Option<u16>) {
    let kind = java_loader(loader);
    let request = JavaChoiceRequest {
        user_choice,
        ..JavaChoiceRequest::automatic(
            minecraft,
            kind,
            Some(loader_version).filter(|version| !version.is_empty()),
        )
    };
    let chosen = match state.java.choose(&request) {
        Ok(choice) => u16::try_from(choice.major).unwrap_or(u16::MAX),
        Err(error) => {
            tracing::info!(%error, "Java do teste indefinido; regras de Java ficam de fora");
            return (u16::MAX, None);
        }
    };
    let minimum = MinecraftVersion::parse(minecraft)
        .and_then(|version| {
            state
                .java
                .table()
                .range_for(&version, kind)
                .and_then(|range| range.java.first().copied())
        })
        .and_then(|major| u16::try_from(major).ok());
    (chosen, minimum)
}

/// O que se sabe de cada item (pelo caminho) nas lojas.
struct StoreData {
    /// Os metadados que a loja do item devolveu.
    api: HashMap<String, ApiMetadata>,
    /// Os projetos conhecidos sem ela ([`PackItem::projects`]).
    projects: HashMap<String, Vec<(Source, String)>>,
}

impl StoreData {
    /// Se algum item é o projeto `id` de `source`, por ali ou por outra fonte.
    fn has(&self, source: Source, id: &str) -> bool {
        let listed = |projects: &[(Source, String)]| {
            projects
                .iter()
                .any(|(known, known_id)| *known == source && known_id == id)
        };
        self.projects.values().any(|projects| listed(projects))
            || self.api.values().any(|api| {
                (api.source == source && api.project_id == id) || listed(&api.equivalents)
            })
    }

    /// O item `path` é também o projeto `id` de `source`. Sem os metadados da loja dele, isso só
    /// serve para atender dependências.
    fn add_equivalent(&mut self, path: &str, source: Source, id: &str) {
        let known = match self.api.get_mut(path) {
            Some(api) if api.source == source => return,
            Some(api) => &mut api.equivalents,
            None => self.projects.entry(path.to_owned()).or_default(),
        };
        if !known
            .iter()
            .any(|(known, known_id)| *known == source && known_id == id)
        {
            known.push((source, id.to_owned()));
        }
    }
}

/// A loja de um item, se ele vem de uma.
pub(super) fn store_of(item: &InventoryItem) -> Option<Source> {
    match item.source {
        ItemSource::Modrinth => Some(Source::Modrinth),
        ItemSource::Curseforge => Some(Source::CurseForge),
        ItemSource::Url | ItemSource::Local => None,
    }
}

/// Metadados das APIs por caminho do item, com o mesmo projeto noutra fonte. Falha de rede: o
/// item fica só com o projeto que o `.pw.toml` grava.
async fn api_metadata(
    state: &AppState,
    items: &[&InventoryItem],
    metafiles: &HashMap<String, MetafileInfo>,
) -> StoreData {
    let projects = items
        .iter()
        .filter_map(|item| {
            let project = (store_of(item)?, item.project_id.clone()?);
            Some((item.path.clone(), vec![project]))
        })
        .collect();
    let mut api = modrinth_metadata(state, items).await;
    api.extend(curseforge_metadata(state, items).await);
    let mut found = StoreData { api, projects };
    link_equivalents(state, items, metafiles, &mut found).await;
    found
}

/// Liga cada item ao mesmo projeto noutra fonte (o `MezzConfig` da CurseForge atende a quem pede
/// o do Modrinth), com a peça de identidade entre fontes (`warden_project::dedup`):
///
/// - pelo SHA-1 que o `.pw.toml` da CurseForge guarda, conferido no Modrinth (uma requisição);
/// - para as dependências que nenhum item atende pela mesma fonte, pelo slug ou nome
///   normalizado do projeto pedido, do mesmo tipo (uma requisição por fonte, com o cache de
///   cada uma).
///
/// A impressão digital da CurseForge (murmur2) pediria os bytes dos jars, que a passagem
/// rápida não tem; o nome cobre o caminho do Modrinth para a CurseForge. Vale também para o item
/// sem os metadados da loja dele (fora do ar, arquivo do computador, link direto): o SHA-1 e o
/// nome são do pack. Falha de rede: o item fica sem equivalentes.
async fn link_equivalents(
    state: &AppState,
    items: &[&InventoryItem],
    metafiles: &HashMap<String, MetafileInfo>,
    found: &mut StoreData,
) {
    let by_path: Vec<(String, String)> = items
        .iter()
        .filter(|item| item.source == ItemSource::Curseforge)
        .filter_map(|item| {
            let hash = metafiles.get(&item.path)?.file_hash.as_deref();
            let sha1 = hash?.strip_prefix("sha1:")?;
            Some((item.path.clone(), sha1.to_ascii_lowercase()))
        })
        .collect();
    if !by_path.is_empty() {
        let hashes: Vec<String> = by_path.iter().map(|(_, sha1)| sha1.clone()).collect();
        match state
            .modrinth
            .version_files(&hashes, warden_modrinth::HashAlgorithm::Sha1, None)
            .await
        {
            Ok(versions) => {
                for (path, sha1) in &by_path {
                    if let Some(version) = versions.get(sha1) {
                        found.add_equivalent(path, Source::Modrinth, &version.project_id);
                    }
                }
            }
            Err(error) => {
                tracing::info!(%error, "hashes da CurseForge não conferidos no Modrinth");
            }
        }
    }
    for target in unmet_targets(state, found).await {
        let wanted = target.identity();
        for item in items {
            let identity = CrossIdentity {
                source: store_of(item).map(source_id),
                project_id: item.project_id.as_deref(),
                kind: kind_of_path(&item.path),
                sha1: None,
                equivalents: &[],
                slug: found
                    .api
                    .get(&item.path)
                    .and_then(|api| api.project_slug.as_deref())
                    .or_else(|| warden_packwiz::metafile_stem(&item.path))
                    .or_else(|| Path::new(&item.path).file_stem()?.to_str())
                    .unwrap_or_default(),
                title: &item.name,
            };
            if same_across(&wanted, &identity).is_some() {
                found.add_equivalent(&item.path, target.source, &target.id);
            }
        }
    }
}

/// Um projeto pedido por algum item (obrigatório ou incompatível) que nenhum item atende pela
/// mesma fonte, com o tipo, o slug e o nome que a fonte informa.
struct Target {
    source: Source,
    id: String,
    kind: Option<ProjectKind>,
    slug: String,
    title: String,
}

impl Target {
    fn identity(&self) -> CrossIdentity<'_> {
        CrossIdentity {
            source: Some(source_id(self.source)),
            project_id: Some(&self.id),
            kind: self.kind,
            sha1: None,
            equivalents: &[],
            slug: &self.slug,
            title: &self.title,
        }
    }
}

async fn unmet_targets(state: &AppState, found: &StoreData) -> Vec<Target> {
    let mut modrinth = Vec::new();
    let mut curseforge = Vec::new();
    for api in found.api.values() {
        for relation in &api.relations {
            if found.has(api.source, &relation.project_id) {
                continue;
            }
            match api.source {
                Source::Modrinth => modrinth.push(relation.project_id.clone()),
                Source::CurseForge => curseforge.extend(relation.project_id.parse::<u64>().ok()),
            }
        }
    }
    modrinth.sort();
    modrinth.dedup();
    curseforge.sort_unstable();
    curseforge.dedup();
    let mut targets = Vec::new();
    if !modrinth.is_empty() {
        match state.modrinth.projects(&modrinth, None).await {
            Ok(projects) => targets.extend(projects.into_iter().map(|project| Target {
                source: Source::Modrinth,
                kind: warden_project::add::modrinth::kind_of(project.project_type),
                id: project.id,
                slug: project.slug,
                title: project.title,
            })),
            Err(error) => tracing::info!(%error, "dependências do Modrinth sem nome para conferir"),
        }
    }
    if !curseforge.is_empty()
        && let Ok(client) = crate::commands::inventory::curseforge_cached(state)
    {
        match client.projects(&curseforge, None).await {
            Ok(projects) => targets.extend(projects.into_iter().map(|project| Target {
                source: Source::CurseForge,
                id: project.id.to_string(),
                kind: warden_project::add::curseforge::kind_of(project.class_id),
                slug: project.slug,
                title: project.name,
            })),
            Err(error) => {
                tracing::info!(%error, "dependências da CurseForge sem nome para conferir");
            }
        }
    }
    targets
}

fn source_id(source: Source) -> SourceId {
    match source {
        Source::Modrinth => SourceId::Modrinth,
        Source::CurseForge => SourceId::Curseforge,
    }
}

async fn modrinth_metadata(
    state: &AppState,
    items: &[&InventoryItem],
) -> HashMap<String, ApiMetadata> {
    let wanted: Vec<(&InventoryItem, String)> = items
        .iter()
        .filter(|item| item.source == ItemSource::Modrinth)
        .filter_map(|item| Some((*item, item.source_version_id.clone()?)))
        .collect();
    if wanted.is_empty() {
        return HashMap::new();
    }
    let ids: Vec<String> = wanted.iter().map(|(_, id)| id.clone()).collect();
    let versions = match state.modrinth.versions(&ids, None).await {
        Ok(versions) => versions,
        Err(error) => {
            tracing::warn!(%error, "versões do Modrinth indisponíveis para o diagnóstico");
            return HashMap::new();
        }
    };
    let project_ids: Vec<String> = versions
        .iter()
        .map(|version| version.project_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let projects: HashMap<String, warden_modrinth::Project> =
        match state.modrinth.projects(&project_ids, None).await {
            Ok(projects) => projects
                .into_iter()
                .map(|project| (project.id.clone(), project))
                .collect(),
            Err(error) => {
                tracing::warn!(%error, "projetos do Modrinth indisponíveis para o diagnóstico");
                HashMap::new()
            }
        };
    let by_id: HashMap<&str, &warden_modrinth::Version> = versions
        .iter()
        .map(|version| (version.id.as_str(), version))
        .collect();
    wanted
        .into_iter()
        .filter_map(|(item, id)| {
            let version = by_id.get(id.as_str())?;
            let project = projects.get(&version.project_id);
            Some((item.path.clone(), modrinth_api(version, project)))
        })
        .collect()
}

fn side_supported(support: warden_modrinth::SideSupport) -> Option<bool> {
    match support {
        warden_modrinth::SideSupport::Required | warden_modrinth::SideSupport::Optional => {
            Some(true)
        }
        warden_modrinth::SideSupport::Unsupported => Some(false),
        warden_modrinth::SideSupport::Unknown => None,
    }
}

fn modrinth_api(
    version: &warden_modrinth::Version,
    project: Option<&warden_modrinth::Project>,
) -> ApiMetadata {
    use warden_modrinth::{DependencyType, ProjectStatus, VersionType};
    let relations = version
        .dependencies
        .iter()
        .filter_map(|dependency| {
            let kind = match dependency.dependency_type {
                DependencyType::Required => ApiRelationKind::Required,
                DependencyType::Incompatible => ApiRelationKind::Incompatible,
                _ => return None,
            };
            Some(ApiRelation {
                project_id: dependency.project_id.clone()?,
                kind,
                field: "dependencies".into(),
            })
        })
        .collect();
    ApiMetadata {
        source: Source::Modrinth,
        url: format!("https://api.modrinth.com/v2/version/{}", version.id),
        project_id: version.project_id.clone(),
        project_slug: project.map(|project| project.slug.clone()),
        game_versions: version.game_versions.clone(),
        loaders: version
            .loaders
            .iter()
            .filter_map(|loader| diagnostics_loader(loader))
            .collect(),
        release: match version.version_type {
            VersionType::Beta => ReleaseChannel::Beta,
            VersionType::Alpha => ReleaseChannel::Alpha,
            _ => ReleaseChannel::Release,
        },
        relations,
        archived: project.is_some_and(|project| project.status == ProjectStatus::Archived),
        download_blocked: false,
        client_side: project.and_then(|project| side_supported(project.client_side)),
        server_side: project.and_then(|project| side_supported(project.server_side)),
        equivalents: Vec::new(),
    }
}

async fn curseforge_metadata(
    state: &AppState,
    items: &[&InventoryItem],
) -> HashMap<String, ApiMetadata> {
    let wanted: Vec<(&InventoryItem, u64)> = items
        .iter()
        .filter(|item| item.source == ItemSource::Curseforge)
        .filter_map(|item| Some((*item, item.source_version_id.as_deref()?.parse().ok()?)))
        .collect();
    if wanted.is_empty() {
        return HashMap::new();
    }
    let client = match crate::commands::inventory::curseforge_cached(state) {
        Ok(client) => client,
        Err(error) => {
            tracing::warn!(code = %error.code, "CurseForge indisponível para o diagnóstico");
            return HashMap::new();
        }
    };
    let ids: Vec<u64> = wanted.iter().map(|(_, id)| *id).collect();
    let files = match client.files_by_id(&ids, None).await {
        Ok(files) => files,
        Err(error) => {
            // Sem chave da CurseForge, também cai aqui: o item fica sem os metadados.
            tracing::info!(%error, "arquivos da CurseForge indisponíveis para o diagnóstico");
            return HashMap::new();
        }
    };
    // O slug do projeto, para achar o mesmo mod vindo do Modrinth.
    let mut mod_ids: Vec<u64> = files.iter().map(|file| file.mod_id).collect();
    mod_ids.sort_unstable();
    mod_ids.dedup();
    let projects: HashMap<u64, warden_curseforge::Mod> = match client.projects(&mod_ids, None).await
    {
        Ok(projects) => projects
            .into_iter()
            .map(|project| (project.id, project))
            .collect(),
        Err(error) => {
            tracing::info!(%error, "projetos da CurseForge indisponíveis para o diagnóstico");
            HashMap::new()
        }
    };
    let by_id: HashMap<u64, &warden_curseforge::File> =
        files.iter().map(|file| (file.id, file)).collect();
    wanted
        .into_iter()
        .filter_map(|(item, id)| {
            let file = by_id.get(&id)?;
            Some((
                item.path.clone(),
                curseforge_api(file, projects.get(&file.mod_id)),
            ))
        })
        .collect()
}

fn curseforge_api(
    file: &warden_curseforge::File,
    project: Option<&warden_curseforge::Mod>,
) -> ApiMetadata {
    use warden_curseforge::{RelationType, ReleaseType};
    let mut loaders = Vec::new();
    let mut game_versions = Vec::new();
    for value in &file.game_versions {
        match value.to_ascii_lowercase().as_str() {
            "forge" => loaders.push(Loader::Forge),
            "fabric" => loaders.push(Loader::Fabric),
            "neoforge" => loaders.push(Loader::NeoForge),
            "quilt" => loaders.push(Loader::Quilt),
            text if text.starts_with(|c: char| c.is_ascii_digit()) => {
                game_versions.push(value.clone());
            }
            _ => {}
        }
    }
    let relations = file
        .dependencies
        .iter()
        .filter_map(|dependency| {
            let kind = match dependency.relation_type {
                RelationType::RequiredDependency => ApiRelationKind::Required,
                RelationType::Incompatible => ApiRelationKind::Incompatible,
                _ => return None,
            };
            Some(ApiRelation {
                project_id: dependency.mod_id.to_string(),
                kind,
                field: "dependencies".into(),
            })
        })
        .collect();
    ApiMetadata {
        source: Source::CurseForge,
        url: format!("https://api.curseforge.com/v1/mods/{}/files/{}", file.mod_id, file.id),
        project_id: file.mod_id.to_string(),
        project_slug: project
            .map(|project| project.slug.clone())
            .filter(|slug| !slug.is_empty()),
        game_versions,
        loaders,
        release: match file.release_type {
            Some(ReleaseType::Beta) => ReleaseChannel::Beta,
            Some(ReleaseType::Alpha) => ReleaseChannel::Alpha,
            _ => ReleaseChannel::Release,
        },
        relations,
        archived: false,
        download_blocked: file.download_url.is_none(),
        client_side: None,
        server_side: None,
        equivalents: Vec::new(),
    }
}

/// Entrada mínima para montar o índice de pacotes e configs de mixin (D-05) da instância: só
/// os caminhos e os nomes dos arquivos dos mods; o índice lê os jars (com cache por hash).
pub(crate) fn index_input(snapshot: &PackSnapshot) -> Option<Input> {
    let loader = snapshot.loader?;
    let items = snapshot
        .items
        .iter()
        .filter(|item| checked(item) && item.kind == ItemKind::Mod)
        .map(|item| PackItem {
            path: item.path.clone(),
            filename: item
                .file_name
                .clone()
                .unwrap_or_else(|| file_name_of(&item.path)),
            side: Side::Unset,
            file_hash: None,
            projects: Vec::new(),
            api: None,
            jar: None,
            accepted_minecraft_versions: Vec::new(),
            resource_pack_format: None,
        })
        .collect();
    Some(Input {
        pack: PackContext {
            minecraft: snapshot.minecraft.clone().unwrap_or_default(),
            minecraft_release_target: None,
            loader,
            loader_version: snapshot.loader_version.clone().unwrap_or_default(),
            language_loader_versions: HashMap::new(),
            java_major: u16::MAX,
            minimum_java_major: None,
            resource_pack_format: None,
            acceptable_game_versions: Vec::new(),
        },
        items,
        pass: Pass::Complete,
    })
}
