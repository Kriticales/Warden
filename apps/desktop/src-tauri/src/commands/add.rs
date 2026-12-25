//! Comandos de busca e adição (ARCHITECTURE §4.1 "search/add"; SPEC T08 e T09; P1-09).
//!
//! - `search_projects`: a busca combinada (as fontes são internas: Modrinth e CurseForge), já
//!   filtrada pelo pack e com "Já no pack".
//! - `project_details` e `project_versions`: a pré-visualização e o seletor de versão.
//! - `add_plan`: o plano de um ou vários itens (dependências, conflitos, duplicados), sem
//!   gravar nada.
//! - `add_apply`: grava os itens confirmados numa única transação (um `packwiz refresh`),
//!   na fila de escrita do pack, e avisa a interface com `pack-changed`.
//!
//! Finos: validam a entrada, pegam a trava do pack e chamam a `warden-project`. A trava só fica
//! presa nas etapas de disco, nunca durante a internet (ADR-0078).
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::sync::Arc;

use tauri::{AppHandle, State};
use warden_core::{CancellationToken, PackId};
use warden_project::add::modrinth::ModrinthAdd;
use warden_project::add::plan::{AddPlan, AddPlanRequest, PackState};
use warden_project::add::{
    AddApplyRequest, AddResult, AddSources, ChannelPolicy, check_added, fetch_added,
};
use warden_project::search::modrinth::ModrinthSearch;
use warden_project::search::{
    ActiveSource, ProjectPreview, ProjectVersions, SearchPage, SearchRequest, SourceId,
};

use crate::ai_tools::proposals::create_point;
use crate::commands::add_curseforge;
use crate::commands::inventory::{notify_changed, pack_root, packwiz};
use crate::error::AppError;
use crate::events::PackArea;
use crate::operations::OperationKind;
use crate::state::AppState;

/// "Adicionar ao pack" (um ou vários itens).
pub(crate) const APPLY: OperationKind = OperationKind::new("add.apply");

fn domain(error: warden_project::Error) -> AppError {
    AppError::from_domain(&error)
}

/// Fontes da busca ligadas no app. Registro acréscimo-apenas: o Modrinth e a CurseForge (que,
/// sem chave ou com a chave recusada, entra só como aviso, sem nenhuma requisição).
pub(crate) fn search_sources(state: &AppState) -> Vec<ActiveSource> {
    vec![
        ActiveSource::Ready(Arc::new(ModrinthSearch::new(state.modrinth.clone()))),
        add_curseforge::search_source(state),
    ]
}

/// Fontes do plano e da gravação: o Modrinth e, com chave válida, a CurseForge.
pub(crate) fn add_sources(state: &AppState) -> AddSources {
    let sources = AddSources::new().with(Arc::new(ModrinthAdd::new(state.modrinth.clone())));
    match add_curseforge::add_source(state) {
        Some(curseforge) => sources.with(curseforge),
        None => sources,
    }
}

/// Canais aceitos por padrão (Configurações: versões beta e alpha).
pub(crate) fn channel_policy(state: &AppState) -> ChannelPolicy {
    ChannelPolicy {
        allow_prerelease: state.settings.get().show_prerelease_versions,
    }
}

/// Uma página da busca combinada, filtrada pelo pack (versão do Minecraft, loader e tipo).
#[tauri::command]
#[specta::specta]
pub(crate) async fn search_projects(
    state: State<'_, AppState>,
    pack_id: PackId,
    request: SearchRequest,
) -> Result<SearchPage, AppError> {
    search_impl(&state, pack_id, &request).await
}

pub(crate) async fn search_impl(
    state: &AppState,
    pack_id: PackId,
    request: &SearchRequest,
) -> Result<SearchPage, AppError> {
    let pack = {
        let _lock = state.locks.read(pack_id).await;
        let root = pack_root(state, pack_id)?;
        PackState::read(&root).map_err(domain)?
    };
    // A categoria curada vira as categorias de cada fonte (P1-16; SPEC T08).
    let category = match request.category.as_deref() {
        None => None,
        Some(id) => Some(
            warden_discovery::categories::resolve(id, request.kind).ok_or_else(|| {
                AppError::from_domain(&warden_project::Error::new(
                    warden_project::ProjectErrorCode::InvalidInput,
                    format!("categoria desconhecida: {id}"),
                ))
            })?,
        ),
    };
    warden_project::search::search_in_category(
        &search_sources(state),
        &pack.target,
        &pack.installed_keys(),
        request,
        category.as_ref(),
        &CancellationToken::new(),
    )
    .await
    .map_err(domain)
}

/// A pré-visualização de um projeto (cabeçalho, descrição e links).
#[tauri::command]
#[specta::specta]
pub(crate) async fn project_details(
    state: State<'_, AppState>,
    pack_id: PackId,
    source: SourceId,
    project_id: String,
) -> Result<ProjectPreview, AppError> {
    pack_root(&state, pack_id)?;
    warden_project::search::project_preview(
        &search_sources(&state),
        source,
        project_id.trim(),
        &CancellationToken::new(),
    )
    .await
    .map_err(domain)
}

/// As versões de um projeto que servem para o pack, com a padrão do canal configurado.
#[tauri::command]
#[specta::specta]
pub(crate) async fn project_versions(
    state: State<'_, AppState>,
    pack_id: PackId,
    source: SourceId,
    project_id: String,
) -> Result<ProjectVersions, AppError> {
    versions_impl(&state, pack_id, source, &project_id).await
}

pub(crate) async fn versions_impl(
    state: &AppState,
    pack_id: PackId,
    source: SourceId,
    project_id: &str,
) -> Result<ProjectVersions, AppError> {
    let pack = {
        let _lock = state.locks.read(pack_id).await;
        let root = pack_root(state, pack_id)?;
        PackState::read(&root).map_err(domain)?
    };
    warden_project::search::project_versions(
        &add_sources(state),
        &pack.target,
        channel_policy(state),
        source,
        project_id.trim(),
        &CancellationToken::new(),
    )
    .await
    .map_err(domain)
}

/// O plano de "Adicionar" para um ou vários itens: o que vai entrar, as dependências, o que já
/// está no pack, conflitos e duplicados entre fontes. Nada é gravado.
#[tauri::command]
#[specta::specta]
pub(crate) async fn add_plan(
    state: State<'_, AppState>,
    pack_id: PackId,
    request: AddPlanRequest,
) -> Result<AddPlan, AppError> {
    plan_impl(&state, pack_id, &request, &CancellationToken::new()).await
}

/// O plano de "Adicionar" (também o das propostas da IA).
pub(crate) async fn plan_impl(
    state: &AppState,
    pack_id: PackId,
    request: &AddPlanRequest,
    cancel: &CancellationToken,
) -> Result<AddPlan, AppError> {
    let pack = {
        let _lock = state.locks.read(pack_id).await;
        PackState::read(&pack_root(state, pack_id)?).map_err(domain)?
    };
    warden_project::add::plan::plan_from(
        pack,
        &add_sources(state),
        channel_policy(state),
        request,
        cancel,
    )
    .await
    .map_err(domain)
}

/// Grava os itens confirmados (ou todos, ou nenhum) e avisa a interface.
#[tauri::command]
#[specta::specta]
pub(crate) async fn add_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    request: AddApplyRequest,
) -> Result<AddResult, AppError> {
    let result = apply_impl(&state, pack_id, &request).await?;
    if !result.added.is_empty() || !result.removed.is_empty() {
        notify_changed(&app, pack_id, vec![PackArea::Inventory]);
    }
    Ok(result)
}

/// A gravação de "Adicionar".
pub(crate) async fn apply_impl(
    state: &AppState,
    pack_id: PackId,
    request: &AddApplyRequest,
) -> Result<AddResult, AppError> {
    let (result, _) = apply_with_point(state, pack_id, request, None).await?;
    Ok(result)
}

/// [`apply_impl`] com um ponto de segurança, se `proposal` diz o que a proposta da IA muda (D-14).
/// Ele nasce depois da conferência, na mesma escrita: um pedido recusado, ou sem nada a gravar, não
/// deixa ponto no Histórico. Devolve também o nome dele.
pub(crate) async fn apply_with_point(
    state: &AppState,
    pack_id: PackId,
    request: &AddApplyRequest,
    proposal: Option<String>,
) -> Result<(AddResult, Option<String>), AppError> {
    let cli = packwiz(state)?;
    let handle = state.operations.start(APPLY, Some(pack_id), false);
    let result = async {
        let pack = {
            let _lock = state.locks.read_for(pack_id, &handle).await;
            PackState::read(&pack_root(state, pack_id)?).map_err(domain)?
        };
        let ready = fetch_added(pack, &add_sources(state), request, handle.token())
            .await
            .map_err(domain)?;
        let _lock = state.locks.write_for(pack_id, &handle).await;
        let root = pack_root(state, pack_id)?;
        let checked = check_added(&root, &ready).map_err(domain)?;
        let point = match proposal {
            Some(what) if !checked.is_empty() => Some(create_point(root, what).await?),
            _ => None,
        };
        let added = checked.commit(&cli, handle.token()).await.map_err(domain)?;
        Ok((added, point))
    }
    .await;
    handle.finish(result)
}
