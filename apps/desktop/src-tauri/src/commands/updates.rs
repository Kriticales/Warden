//! Comandos do domínio `updates` (ARCHITECTURE §4.1; SPEC T10; P1-12).
//!
//! - `updates_report`: o último relatório do pack (só memória, sem rede).
//! - `updates_check`: verifica as atualizações do pack inteiro. `auto` respeita o intervalo
//!   das Configurações (e "só quando eu pedir") e, sem rede, não perde o relatório anterior e
//!   tenta de novo logo; `manual` sempre consulta e aparece em Tarefas.
//! - `updates_plan`: a revisão (versões, dependências novas, incompatibilidades).
//! - `updates_changelog`: as novidades de um item da revisão, pedidas quando a pessoa as abre.
//! - `updates_apply`: grava as novas referências numa transação; com mais de um item, cria
//!   antes um ponto de segurança.
//!
//! O relatório fica só em memória: a CurseForge não permite guardar as respostas (SPEC T10) e o
//! do Modrinth é refeito em duas requisições. Finos: validam, pegam a trava do pack e chamam a
//! `warden-project`. A trava só fica presa nas etapas de disco, nunca durante as consultas
//! (ADR-0078).
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::{AppHandle, State};
use warden_core::{CancellationToken, PackId};
use warden_project::ProjectErrorCode;
use warden_project::search::PackTarget;
use warden_project::updates::{
    AppliedUpdates, ChangelogEntry, CheckBase, ModUpdateReport, UpdateContext, UpdatePlan, UpdateReason,
    UpdateSelection, UpdateStatus, fetch_updates, read_changelog, read_check, read_plan, read_updates, reconcile,
    run_changelog, run_check, run_plan, write_updates,
};

use super::inventory::{curseforge, notify_changed, pack_root, packwiz};
use crate::error::AppError;
use crate::events::PackArea;
use crate::locks::PackReadGuard;
use crate::operations::{OperationHandle, OperationKind};
use crate::state::AppState;

/// "Verificar atualizações" pedido pelo usuário.
pub(crate) const CHECK: OperationKind = OperationKind::new("updates.check");
/// "Atualizar" (um ou vários itens).
pub(crate) const APPLY: OperationKind = OperationKind::new("updates.apply");

#[derive(Debug)]
struct Cached {
    report: ModUpdateReport,
    /// O Minecraft e os loaders da consulta: o relatório só vale para eles.
    target: PackTarget,
    /// A última verificação, mesmo a que falhou e deixou aqui o relatório anterior.
    last: LastCheck,
}

#[derive(Debug, Clone, Copy)]
struct LastCheck {
    at: Instant,
    /// Algum item ficou sem resposta por causa da rede ou do serviço ([`network_failed`]).
    failed: bool,
}

/// Último relatório de cada pack, só em memória.
#[derive(Debug, Default)]
pub struct UpdateReports {
    reports: Mutex<HashMap<PackId, Cached>>,
}

impl UpdateReports {
    /// O último relatório do pack (também lido pela nota de saúde, D-08).
    pub(crate) fn get(&self, pack: PackId) -> Option<ModUpdateReport> {
        let reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
        reports.get(&pack).map(|cached| cached.report.clone())
    }

    fn last_check(&self, pack: PackId) -> Option<LastCheck> {
        let reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
        reports.get(&pack).map(|cached| cached.last)
    }

    /// O último relatório e o alvo com que foi feito.
    fn checked(&self, pack: PackId) -> Option<(ModUpdateReport, PackTarget)> {
        let reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
        reports
            .get(&pack)
            .map(|cached| (cached.report.clone(), cached.target.clone()))
    }

    /// Guarda o relatório de uma verificação, acertado com o pack de agora ([`reconcile`]), e o
    /// devolve. A automática em que nenhuma fonte respondeu não substitui um relatório com
    /// respostas: ele continua, com a data dele. Quem chama segura a trava do pack desde a leitura
    /// de `now`: uma gravação entre as duas deixaria aqui um relatório velho.
    fn put(
        &self,
        pack: PackId,
        report: ModUpdateReport,
        now: &CheckBase,
        trigger: CheckTrigger,
    ) -> ModUpdateReport {
        let mut reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
        let previous = reports
            .get(&pack)
            .filter(|cached| cached.target == *now.target())
            .map(|cached| &cached.report);
        let last = LastCheck {
            at: Instant::now(),
            failed: network_failed(&report),
        };
        let kept = previous.filter(|previous| {
            trigger == CheckTrigger::Auto
                && last.failed
                && !has_answers(&report)
                && has_answers(previous)
        });
        let report = match kept {
            Some(kept) => reconcile(kept.clone(), now, Some(&report)),
            None => reconcile(report, now, previous),
        };
        reports.insert(
            pack,
            Cached {
                report: report.clone(),
                target: now.target().clone(),
                last,
            },
        );
        report
    }

    /// Esquece o relatório se ele não é do Minecraft e dos loaders de agora (`now`).
    fn discard_outdated(&self, pack: PackId, now: &PackTarget) {
        let mut reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
        if reports
            .get(&pack)
            .is_some_and(|cached| cached.target != *now)
        {
            reports.remove(&pack);
        }
    }

    fn update(&self, pack: PackId, change: impl FnOnce(&mut ModUpdateReport)) {
        let mut reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = reports.get_mut(&pack) {
            change(&mut cached.report);
        }
    }
}

/// Quem pediu a verificação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CheckTrigger {
    /// Ao abrir o pack: respeita o intervalo das Configurações.
    Auto,
    /// Botão "Verificar atualizações": sempre consulta.
    Manual,
}

/// Quanto a verificação automática espera para tentar de novo depois de uma falha de rede: o
/// bastante para voltar à tela não repetir a consulta com o serviço fora do ar.
const RETRY_WAIT: Duration = Duration::from_mins(5);

/// Se o intervalo das Configurações venceu: 0 = só quando o usuário pedir; senão, quando nunca
/// houve verificação ou a última (`age`) já passou dele. Vale também para o Java.
pub(super) fn interval_due(interval_hours: u32, age: Option<Duration>) -> bool {
    interval_hours != 0
        && age.is_none_or(|age| age >= Duration::from_secs(u64::from(interval_hours) * 3600))
}

/// Se a verificação automática deve consultar agora: segue o intervalo das Configurações
/// ([`interval_due`]), mas espera só [`RETRY_WAIT`] se a última falhou por causa da rede.
fn auto_check_due(interval_hours: u32, last: Option<LastCheck>, now: Instant) -> bool {
    let age = last.map(|last| now.saturating_duration_since(last.at));
    if last.is_some_and(|last| last.failed) {
        interval_hours != 0 && age.is_some_and(|age| age >= RETRY_WAIT)
    } else {
        interval_due(interval_hours, age)
    }
}

/// Se algum item ficou sem resposta por causa da rede ou do serviço. Chave, arquivo desconhecido
/// e projeto removido não contam: tentar de novo logo daria o mesmo resultado.
fn network_failed(report: &ModUpdateReport) -> bool {
    report.items.iter().any(|item| {
        item.status == UpdateStatus::Failed
            && matches!(
                item.reason,
                Some(UpdateReason::Offline | UpdateReason::Service)
            )
    })
}

/// Se alguma fonte respondeu sobre algum item. O hash que a consulta não aceita nem chega à rede.
fn has_answers(report: &ModUpdateReport) -> bool {
    report.items.iter().any(|item| match item.status {
        UpdateStatus::UpToDate | UpdateStatus::Available => true,
        UpdateStatus::Failed => matches!(
            item.reason,
            Some(UpdateReason::FileUnknown | UpdateReason::Removed | UpdateReason::KeyInvalid)
        ),
        UpdateStatus::NotChecked | UpdateStatus::NotApplicable | UpdateStatus::Pinned => false,
    })
}

fn domain(error: warden_project::Error) -> AppError {
    AppError::from_domain(&error)
}

/// O último relatório do pack, ou `null` se ainda não houve verificação neste uso do Warden.
#[tauri::command]
#[specta::specta]
pub(crate) fn updates_report(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Option<ModUpdateReport>, AppError> {
    // O pack precisa existir; o relatório em si é só da memória.
    state.packs.get(pack_id).map_err(domain)?;
    Ok(state.update_reports.get(pack_id))
}

/// Verifica as atualizações do pack. No modo `auto`, devolve o relatório guardado se ele é
/// mais novo que o intervalo das Configurações (0 = só quando o usuário pedir).
#[tauri::command]
#[specta::specta]
pub(crate) async fn updates_check(
    state: State<'_, AppState>,
    pack_id: PackId,
    trigger: CheckTrigger,
) -> Result<Option<ModUpdateReport>, AppError> {
    check_impl(&state, pack_id, trigger).await
}

pub(crate) async fn check_impl(
    state: &AppState,
    pack_id: PackId,
    trigger: CheckTrigger,
) -> Result<Option<ModUpdateReport>, AppError> {
    check_at(state, pack_id, trigger, Instant::now()).await
}

/// `now` decide se a verificação automática já deve consultar.
async fn check_at(
    state: &AppState,
    pack_id: PackId,
    trigger: CheckTrigger,
    now: Instant,
) -> Result<Option<ModUpdateReport>, AppError> {
    let settings = state.settings.get();
    if trigger == CheckTrigger::Auto
        && !auto_check_due(
            settings.update_check_interval_hours,
            state.update_reports.last_check(pack_id),
            now,
        )
    {
        return Ok(state.update_reports.get(pack_id));
    }
    let curseforge = curseforge(state)?;
    let handle = (trigger == CheckTrigger::Manual)
        .then(|| state.operations.start(CHECK, Some(pack_id), true));
    let context = UpdateContext {
        modrinth: &state.modrinth,
        curseforge: Some(&curseforge),
        prereleases: settings.show_prerelease_versions,
    };
    let result = check_pack(state, pack_id, trigger, &context, handle.as_ref()).await;
    let report = match handle {
        Some(handle) => handle.finish(result),
        None => result,
    }?;
    // "Manutenção" da nota de saúde usa as datas das versões (D-08).
    crate::commands::health::refresh_logged(state, pack_id);
    Ok(Some(report))
}

/// Quantas vezes a verificação consulta quando o Minecraft ou o loader muda durante a consulta.
const CHECK_ROUNDS: usize = 2;

/// Lê o pack, consulta sem a trava e guarda o relatório acertado com o pack relido.
async fn check_pack(
    state: &AppState,
    pack_id: PackId,
    trigger: CheckTrigger,
    context: &UpdateContext<'_>,
    handle: Option<&OperationHandle>,
) -> Result<ModUpdateReport, AppError> {
    let token = handle.map_or_else(CancellationToken::new, |handle| handle.token().clone());
    let mut base = {
        let _lock = read_lock(state, pack_id, handle).await?;
        read_check(&pack_root(state, pack_id)?).map_err(domain)?
    };
    for _ in 0..CHECK_ROUNDS {
        let report = run_check(&base, context, Some(&token)).await;
        // Cancelada, a verificação deixaria tudo em "Não foi possível verificar": não guarda.
        if token.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let _lock = read_lock(state, pack_id, handle).await?;
        let now = read_check(&pack_root(state, pack_id)?).map_err(domain)?;
        if now.target() == base.target() {
            return Ok(state.update_reports.put(pack_id, report, &now, trigger));
        }
        base = now;
    }
    Err(AppError::new(ProjectErrorCode::PackChangedMeanwhile))
}

/// A trava de leitura da verificação: a manual aparece em Tarefas e pode ser cancelada na espera.
async fn read_lock(
    state: &AppState,
    pack_id: PackId,
    handle: Option<&OperationHandle>,
) -> Result<PackReadGuard, AppError> {
    match handle {
        Some(handle) => state.locks.read_cancellable(pack_id, handle).await,
        None => Ok(state.locks.read(pack_id).await),
    }
}

/// A revisão de um ou mais itens com atualização disponível.
#[tauri::command]
#[specta::specta]
pub(crate) async fn updates_plan(
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
) -> Result<UpdatePlan, AppError> {
    plan_impl(&state, pack_id, &paths).await
}

pub(crate) async fn plan_impl(
    state: &AppState,
    pack_id: PackId,
    paths: &[String],
) -> Result<UpdatePlan, AppError> {
    let (report, _) = report_for(state, pack_id)?;
    let curseforge = curseforge(state)?;
    let base = {
        let _lock = state.locks.read(pack_id).await;
        read_plan(&pack_root(state, pack_id)?, &report, paths).map_err(domain)?
    };
    let context = UpdateContext {
        modrinth: &state.modrinth,
        curseforge: Some(&curseforge),
        prereleases: state.settings.get().show_prerelease_versions,
    };
    Ok(run_plan(&base, &context, None).await)
}

/// As novidades de um item com atualização, até a versão que a verificação achou. Vazio: a fonte
/// não trouxe notas.
#[tauri::command]
#[specta::specta]
pub(crate) async fn updates_changelog(
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
) -> Result<Vec<ChangelogEntry>, AppError> {
    changelog_impl(&state, pack_id, &path).await
}

pub(crate) async fn changelog_impl(
    state: &AppState,
    pack_id: PackId,
    path: &str,
) -> Result<Vec<ChangelogEntry>, AppError> {
    let (report, _) = report_for(state, pack_id)?;
    let curseforge = curseforge(state)?;
    let base = {
        let _lock = state.locks.read(pack_id).await;
        read_changelog(&pack_root(state, pack_id)?, &report, path).map_err(domain)?
    };
    let context = UpdateContext {
        modrinth: &state.modrinth,
        curseforge: Some(&curseforge),
        prereleases: state.settings.get().show_prerelease_versions,
    };
    run_changelog(&base, &context, None).await.map_err(domain)
}

/// Atualiza os itens escolhidos para as versões que a revisão mostrou. Com mais de um item,
/// cria antes um ponto de segurança. Devolve o que foi atualizado.
#[tauri::command]
#[specta::specta]
pub(crate) async fn updates_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    selections: Vec<UpdateSelection>,
) -> Result<AppliedUpdates, AppError> {
    let applied = apply_impl(&state, pack_id, &selections).await?;
    notify_changed(&app, pack_id, vec![PackArea::Inventory]);
    Ok(applied)
}

pub(crate) async fn apply_impl(
    state: &AppState,
    pack_id: PackId,
    selections: &[UpdateSelection],
) -> Result<AppliedUpdates, AppError> {
    if selections.is_empty() {
        return Err(AppError::new(ProjectErrorCode::InvalidInput).with_param("field", "selections"));
    }
    let (report, target) = report_for(state, pack_id)?;
    let cli = packwiz(state)?;
    let curseforge = curseforge(state)?;
    let handle = state.operations.start(APPLY, Some(pack_id), false);
    let context = UpdateContext {
        modrinth: &state.modrinth,
        curseforge: Some(&curseforge),
        prereleases: state.settings.get().show_prerelease_versions,
    };
    let result = async {
        let base = {
            let _lock = state.locks.read_for(pack_id, &handle).await;
            let root = pack_root(state, pack_id)?;
            read_updates(&root, &report, &target, selections)
                .inspect_err(|_| discard_outdated(state, pack_id, &root))
                .map_err(domain)?
        };
        let ready = fetch_updates(base, &context, handle.token())
            .await
            .map_err(domain)?;
        let _lock = state.locks.write_for(pack_id, &handle).await;
        let root = pack_root(state, pack_id)?;
        let author = (selections.len() > 1)
            .then(|| {
                warden_packwiz::read_pack(&root)
                    .map(|pack| pack.pack.value.author)
                    .map_err(|e| AppError::from_domain(&e))
            })
            .transpose()?;
        let written = write_updates(&root, &ready, author.as_deref(), &cli, handle.token()).await;
        discard_outdated(state, pack_id, &root);
        let applied = written.map_err(domain)?;
        // Com a escrita na mão: uma verificação que termina depois lê o pack já atualizado e
        // aproveita daqui os itens que ela consultou na versão antiga.
        state
            .update_reports
            .update(pack_id, |report| report.mark_applied(&applied.updated));
        Ok(applied)
    }
    .await;
    handle.finish(result)
}

/// Esquece o relatório guardado se o pack já é de outro Minecraft ou loader. Quem chama segura a
/// trava do pack. Um `pack.toml` ilegível não diz nada sobre o relatório: ele fica.
fn discard_outdated(state: &AppState, pack_id: PackId, root: &Path) {
    if let Ok(now) = PackTarget::read(root) {
        state.update_reports.discard_outdated(pack_id, &now);
    }
}

fn report_for(
    state: &AppState,
    pack_id: PackId,
) -> Result<(ModUpdateReport, PackTarget), AppError> {
    state.update_reports.checked(pack_id).ok_or_else(|| {
        // Sem verificação feita, não há o que revisar: a interface verifica primeiro.
        AppError::new(ProjectErrorCode::InvalidInput).with_param("field", "report")
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use serde_json::{Value, json};
    use tempfile::TempDir;
    use warden_http::{HttpClient, HttpConfig};
    use warden_modrinth::ModrinthClient;
    use warden_packwiz::{Loader, PackManifest};
    use warden_project::inventory::ItemSource;
    use warden_project::updates::{NewVersion, UpdateChannel, UpdateItem};

    use super::*;
    use crate::lock_rule_tests::gate::{Answer, NetGate};
    use crate::lock_rule_tests::support::{case_state, pack_with_mods};

    /// Só para o teste não ficar preso com o defeito.
    const LIMIT: Duration = Duration::from_secs(20);
    /// O mod de [`pack_with_mods`], na versão `VERS0000`.
    pub(crate) const MOD: &str = "mods/mod-0.pw.toml";
    pub(crate) const INSTALLED: (&str, &str) = ("POST", "/v2/version_files");
    pub(crate) const NEWEST: (&str, &str) = ("POST", "/v2/version_files/update");
    pub(crate) const VERSIONS: (&str, &str) = ("GET", "/v2/versions");

    /// Uma versão do mod, com uma dependência obrigatória que o pack não tem.
    fn version(id: &str, number: &str, date: &str) -> Value {
        json!({
            "id": id, "project_id": "PROJ0000", "name": number, "version_number": number,
            "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
            "date_published": date, "changelog": "Notas",
            "files": [{
                "hashes": { "sha1": "1".repeat(40), "sha512": "cd".repeat(64) },
                "url": format!("https://cdn.modrinth.com/data/PROJ0000/{id}.jar"),
                "filename": format!("mod-0-{number}.jar"), "primary": true, "size": 10
            }],
            "dependencies": [{ "project_id": "PROJ9999", "dependency_type": "required" }]
        })
    }

    pub(crate) fn installed() -> Value {
        json!({ "ab".repeat(64): version("VERS0000", "1.0.0", "2026-01-01T00:00:00Z") })
    }

    pub(crate) fn newest() -> Value {
        json!({ "ab".repeat(64): version("VNEW0000", "1.1.0", "2026-03-01T00:00:00Z") })
    }

    pub(crate) fn versions() -> Value {
        json!([version("VNEW0000", "1.1.0", "2026-03-01T00:00:00Z")])
    }

    pub(crate) fn answer(gate: &NetGate, (method, path): (&str, &str), body: &Value) {
        gate.answer(method, path, Answer::json(body));
    }

    /// O mod número `index` de [`pack_with_mods`], com a `VNEW0000` disponível.
    fn available(index: usize) -> UpdateItem {
        UpdateItem {
            key: format!("modrinth:PROJ{index:04}"),
            path: format!("mods/mod-{index}.pw.toml"),
            name: format!("Mod {index}"),
            source: ItemSource::Modrinth,
            status: UpdateStatus::Available,
            current_id: Some(format!("VERS{index:04}")),
            current: Some("1.0.0".into()),
            current_published: None,
            new_version: Some(NewVersion {
                id: "VNEW0000".into(),
                number: "1.1.0".into(),
                channel: UpdateChannel::Release,
                published: Some("2026-03-01T00:00:00Z".into()),
            }),
            reason: None,
            detail: None,
        }
    }

    fn report_with(items: Vec<UpdateItem>) -> ModUpdateReport {
        let available = items
            .iter()
            .filter(|item| item.status == UpdateStatus::Available)
            .count();
        ModUpdateReport {
            checked_at: "2026-10-06T17:01:00Z".into(),
            available: u32::try_from(available).unwrap(),
            items,
        }
    }

    /// Guarda o relatório de uma verificação que achou a `VNEW0000`, sem passar pela rede (e sem
    /// deixar a versão no cache).
    pub(crate) fn save_report(state: &AppState, pack: PackId) {
        let report = report_with(vec![available(0)]);
        let now = read_check(&pack_root(state, pack).unwrap()).unwrap();
        state
            .update_reports
            .put(pack, report, &now, CheckTrigger::Manual);
    }

    pub(crate) fn selection() -> Vec<UpdateSelection> {
        vec![UpdateSelection {
            path: MOD.into(),
            to_version_id: "VNEW0000".into(),
        }]
    }

    async fn setup() -> (TempDir, NetGate, Arc<AppState>, PackId) {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        let state = case_state(dir.path(), &gate);
        let pack = pack_with_mods(&state, dir.path(), 1);
        (dir, gate, Arc::new(state), pack)
    }

    fn set_minecraft(root: &Path, version: &str) {
        let mut manifest = PackManifest::new("Vale", version);
        manifest.set_loader_version(Loader::Fabric, "0.16.10");
        std::fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
    }

    type Running<T> = tokio::task::JoinHandle<Result<T, AppError>>;

    fn check(
        state: &Arc<AppState>,
        pack: PackId,
        trigger: CheckTrigger,
    ) -> Running<Option<ModUpdateReport>> {
        let state = Arc::clone(state);
        tokio::spawn(async move { check_impl(&state, pack, trigger).await })
    }

    fn apply(state: &Arc<AppState>, pack: PackId) -> Running<AppliedUpdates> {
        let state = Arc::clone(state);
        tokio::spawn(async move { apply_impl(&state, pack, &selection()).await })
    }

    async fn end<T>(running: Running<T>) -> Result<T, AppError> {
        tokio::time::timeout(LIMIT, running)
            .await
            .expect("a operação ficou presa")
            .unwrap()
    }

    async fn reached(gate: &NetGate, (method, path): (&str, &str)) {
        tokio::time::timeout(LIMIT, gate.reached(method, path))
            .await
            .expect("a operação não chegou à rede");
    }

    fn assert_updated(report: &ModUpdateReport) {
        let item = report.item(MOD).unwrap();
        assert_eq!(item.status, UpdateStatus::UpToDate);
        assert_eq!(item.current_id.as_deref(), Some("VNEW0000"));
        assert_eq!(report.available, 0);
    }

    /// Duas verificações começadas antes do Atualizar terminam depois dele: o item não volta a
    /// aparecer com atualização.
    #[tokio::test]
    async fn atualizar_durante_a_verificacao_nao_volta_atras() {
        let (_dir, gate, state, pack) = setup().await;
        answer(&gate, INSTALLED, &installed());
        answer(&gate, VERSIONS, &versions());
        let auto = check(&state, pack, CheckTrigger::Auto);
        reached(&gate, NEWEST).await;
        let manual = check(&state, pack, CheckTrigger::Manual);
        tokio::time::timeout(LIMIT, async {
            while gate.requests().len() < 4 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("a verificação manual não chegou à rede");

        save_report(&state, pack);
        end(apply(&state, pack)).await.unwrap();
        answer(&gate, NEWEST, &newest());
        for running in [auto, manual] {
            assert_updated(&end(running).await.unwrap().unwrap());
        }
        assert_updated(&state.update_reports.get(pack).unwrap());
    }

    #[tokio::test]
    async fn verificacao_que_termina_durante_o_atualizar_tambem_fica_em_dia() {
        let (_dir, gate, state, pack) = setup().await;
        answer(&gate, INSTALLED, &installed());
        answer(&gate, NEWEST, &newest());
        save_report(&state, pack);
        let applying = apply(&state, pack);
        reached(&gate, VERSIONS).await;
        let report = end(check(&state, pack, CheckTrigger::Manual)).await;
        assert_eq!(report.unwrap().unwrap().available, 1);
        answer(&gate, VERSIONS, &versions());
        end(applying).await.unwrap();
        assert_updated(&state.update_reports.get(pack).unwrap());
    }

    /// O Minecraft mudou durante a consulta: a resposta é do Minecraft antigo, e a verificação
    /// consulta de novo, uma vez só.
    #[tokio::test]
    async fn minecraft_que_muda_durante_a_verificacao_consulta_de_novo_uma_vez() {
        for (changes, ok) in [(1, true), (2, false)] {
            let (_dir, gate, state, pack) = setup().await;
            let root = pack_root(&state, pack).unwrap();
            answer(&gate, INSTALLED, &installed());
            let asked = std::sync::atomic::AtomicUsize::new(0);
            gate.answer_with(NEWEST.0, NEWEST.1, move |_| {
                let count = asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if count <= changes {
                    set_minecraft(&root, &format!("1.21.{count}"));
                }
                Answer::json(&newest())
            });
            let result = end(check(&state, pack, CheckTrigger::Manual)).await;
            let games: Vec<Value> = gate
                .requests()
                .iter()
                .filter(|request| request.path == NEWEST.1)
                .map(|request| serde_json::from_slice::<Value>(&request.body).unwrap())
                .map(|body| body["game_versions"][0].clone())
                .collect();
            assert_eq!(games, ["1.20.1", "1.21.1"]);
            if ok {
                assert_eq!(result.unwrap().unwrap().available, 1);
            } else {
                assert_eq!(
                    result.unwrap_err().code,
                    ProjectErrorCode::PackChangedMeanwhile.into()
                );
                assert!(state.update_reports.get(pack).is_none());
            }
        }
    }

    /// Recusado, o Atualizar joga fora o relatório do Minecraft antigo, mas não o de uma
    /// verificação nova que terminou nesse meio-tempo.
    #[tokio::test]
    async fn atualizar_recusado_so_descarta_o_relatorio_do_minecraft_antigo() {
        for check_again in [false, true] {
            let (_dir, gate, state, pack) = setup().await;
            answer(&gate, INSTALLED, &installed());
            answer(&gate, NEWEST, &newest());
            save_report(&state, pack);
            let applying = apply(&state, pack);
            reached(&gate, VERSIONS).await;
            set_minecraft(&pack_root(&state, pack).unwrap(), "1.21.1");
            let fresh = if check_again {
                end(check(&state, pack, CheckTrigger::Manual))
                    .await
                    .unwrap()
            } else {
                None
            };
            answer(&gate, VERSIONS, &versions());
            let error = end(applying).await.unwrap_err();
            assert_eq!(error.code, ProjectErrorCode::PackChangedMeanwhile.into());
            assert_eq!(state.update_reports.get(pack), fresh);
        }
    }

    /// A conferência barata: relatório de outro Minecraft é recusado antes da internet.
    #[tokio::test]
    async fn relatorio_de_outro_minecraft_e_recusado_sem_usar_a_rede() {
        let (_dir, gate, state, pack) = setup().await;
        save_report(&state, pack);
        set_minecraft(&pack_root(&state, pack).unwrap(), "1.21.1");
        // Com o defeito, o pedido não fica preso até o tempo-limite.
        answer(&gate, VERSIONS, &versions());
        let error = end(apply(&state, pack)).await.unwrap_err();
        assert_eq!(error.code, ProjectErrorCode::PackChangedExternally.into());
        assert!(gate.requests().is_empty(), "{}", gate.summary());
        assert!(state.update_reports.get(pack).is_none());
    }

    /// O pack com um mod e o Modrinth fora do ar. O cliente não repete o pedido que falhou: cada
    /// verificação chega à rede uma vez.
    async fn offline_setup() -> (TempDir, NetGate, AppState, PackId) {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        let mut state = case_state(dir.path(), &gate);
        let config = HttpConfig {
            max_retries: 0,
            ..HttpConfig::for_version("teste")
        };
        state.modrinth = ModrinthClient::with_base_url(
            HttpClient::new(config).unwrap(),
            &gate.url("/v2/"),
            None,
        )
        .unwrap();
        let pack = pack_with_mods(&state, dir.path(), 1);
        go_offline(&gate);
        (dir, gate, state, pack)
    }

    fn go_offline(gate: &NetGate) {
        let down = Answer::json(&json!({})).with_status(503);
        gate.answer(INSTALLED.0, INSTALLED.1, down);
    }

    fn go_online(gate: &NetGate) {
        answer(gate, INSTALLED, &installed());
        answer(gate, NEWEST, &newest());
    }

    /// Verifica como se já tivesse passado `later` desde agora.
    async fn check_later(
        state: &AppState,
        pack: PackId,
        trigger: CheckTrigger,
        later: Duration,
    ) -> ModUpdateReport {
        let running = check_at(state, pack, trigger, Instant::now() + later);
        tokio::time::timeout(LIMIT, running)
            .await
            .expect("a verificação ficou presa")
            .unwrap()
            .unwrap()
    }

    fn status(report: &ModUpdateReport) -> UpdateStatus {
        report.item(MOD).unwrap().status
    }

    const MINUTE: Duration = Duration::from_mins(1);
    const DAY: Duration = Duration::from_hours(24);

    /// Pack aberto antes de a internet conectar: a falha não vale como verificação do dia.
    #[tokio::test]
    async fn verificacao_automatica_sem_rede_tenta_de_novo_depois_da_espera_curta() {
        let (_dir, gate, state, pack) = offline_setup().await;
        let failed = check_later(&state, pack, CheckTrigger::Auto, Duration::ZERO).await;
        assert_eq!(status(&failed), UpdateStatus::Failed);

        go_online(&gate);
        let soon = check_later(&state, pack, CheckTrigger::Auto, MINUTE).await;
        assert_eq!(soon, failed);
        assert_eq!(gate.requests().len(), 1, "{}", gate.summary());

        let report = check_later(&state, pack, CheckTrigger::Auto, MINUTE * 6).await;
        assert_eq!(status(&report), UpdateStatus::Available);
        // Verificado de verdade: volta a valer o intervalo das Configurações.
        let asked = gate.requests().len();
        assert_eq!(
            check_later(&state, pack, CheckTrigger::Auto, MINUTE * 6).await,
            report
        );
        assert_eq!(gate.requests().len(), asked, "{}", gate.summary());
    }

    /// A verificação do dia caiu num momento sem rede: o que já se sabia continua na lista.
    #[tokio::test]
    async fn verificacao_automatica_sem_rede_mantem_o_relatorio_anterior() {
        let (_dir, gate, state, pack) = offline_setup().await;
        save_report(&state, pack);
        let good = state.update_reports.get(pack).unwrap();

        assert_eq!(
            check_later(&state, pack, CheckTrigger::Auto, DAY).await,
            good
        );
        assert_eq!(state.update_reports.get(pack), Some(good.clone()));
        assert_eq!(gate.requests().len(), 1, "{}", gate.summary());
        // Voltar à tela logo depois não consulta de novo; passada a espera curta, consulta.
        for (later, asked) in [(MINUTE, 1), (MINUTE * 6, 2)] {
            assert_eq!(
                check_later(&state, pack, CheckTrigger::Auto, later).await,
                good
            );
            assert_eq!(gate.requests().len(), asked, "{}", gate.summary());
        }

        // Quem pede vê a falha (CA-T10-04).
        let asked = check_later(&state, pack, CheckTrigger::Manual, Duration::ZERO).await;
        assert_eq!(status(&asked), UpdateStatus::Failed);
        assert_eq!(state.update_reports.get(pack), Some(asked));
    }

    #[test]
    fn verificacao_automatica_respeita_o_intervalo_das_configuracoes() {
        let hour = Duration::from_secs(3600);
        let at = Instant::now();
        let due = |interval, age: Option<Duration>, failed| {
            let last = age.map(|_| LastCheck { at, failed });
            auto_check_due(interval, last, at + age.unwrap_or_default())
        };
        // Nunca verificado: consulta, a não ser que o usuário tenha desligado.
        assert!(due(24, None, false));
        assert!(!due(0, None, false));
        // Relatório novo: não consulta de novo.
        assert!(!due(24, Some(hour), false));
        assert!(!due(24, Some(hour * 23), false));
        // Passou do intervalo.
        assert!(due(24, Some(hour * 24), false));
        assert!(due(1, Some(hour * 2), false));
        // Falhou por causa da rede: a espera é curta.
        assert!(!due(24, Some(RETRY_WAIT / 2), true));
        assert!(due(24, Some(RETRY_WAIT), true));
        // Desligada: nem velho nem com falha consulta.
        assert!(!due(0, Some(hour * 1000), false));
        assert!(!due(0, Some(hour * 1000), true));
    }

    /// Só a rede e o serviço contam como falha; só o que veio de uma fonte conta como resposta.
    #[test]
    fn falha_de_rede_e_resposta_de_cada_estado() {
        use UpdateReason as Reason;
        use UpdateStatus as Status;
        for (status, reason, failed, answered) in [
            (Status::UpToDate, None, false, true),
            (Status::Available, None, false, true),
            (Status::Failed, Some(Reason::Offline), true, false),
            (Status::Failed, Some(Reason::Service), true, false),
            (Status::Failed, Some(Reason::FileUnknown), false, true),
            (Status::Failed, Some(Reason::Removed), false, true),
            (Status::Failed, Some(Reason::KeyInvalid), false, true),
            (Status::Failed, Some(Reason::HashUnsupported), false, false),
            (Status::NotChecked, Some(Reason::KeyMissing), false, false),
            (Status::NotApplicable, None, false, false),
            (Status::Pinned, None, false, false),
        ] {
            let report = report_with(vec![UpdateItem {
                status,
                reason,
                ..available(0)
            }]);
            let found = (network_failed(&report), has_answers(&report));
            assert_eq!(found, (failed, answered), "{status:?} {reason:?}");
        }
    }

    /// Uma fonte respondeu e a outra não: vale o relatório novo, e a próxima tentativa é logo.
    #[tokio::test]
    async fn falha_parcial_guarda_o_novo_e_tenta_de_novo_logo() {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        let state = case_state(dir.path(), &gate);
        let pack = pack_with_mods(&state, dir.path(), 2);
        let now = read_check(&pack_root(&state, pack).unwrap()).unwrap();
        let reports = UpdateReports::default();
        let auto = CheckTrigger::Auto;
        reports.put(
            pack,
            report_with(vec![available(0), available(1)]),
            &now,
            auto,
        );
        assert!(!reports.last_check(pack).unwrap().failed);

        let offline = UpdateItem {
            status: UpdateStatus::Failed,
            reason: Some(UpdateReason::Offline),
            new_version: None,
            ..available(1)
        };
        let partial = report_with(vec![available(0), offline]);
        assert_eq!(reports.put(pack, partial.clone(), &now, auto), partial);
        assert!(reports.last_check(pack).unwrap().failed);
    }

    #[test]
    fn relatorios_ficam_por_pack_e_aceitam_ajuste() {
        let dir = tempfile::tempdir().unwrap();
        set_minecraft(dir.path(), "1.20.1");
        let index = warden_packwiz::PackIndex::default().to_toml_string();
        std::fs::write(dir.path().join("index.toml"), index).unwrap();
        let now = read_check(dir.path()).unwrap();
        let reports = UpdateReports::default();
        let (a, b) = (PackId::new(), PackId::new());
        assert!(reports.get(a).is_none());
        assert!(reports.last_check(a).is_none());
        reports.put(a, report_with(Vec::new()), &now, CheckTrigger::Auto);
        assert!(reports.get(a).is_some());
        assert!(reports.get(b).is_none());
        assert!(reports.last_check(a).is_some());
        reports.update(a, |report| report.available = 3);
        assert_eq!(reports.get(a).map(|r| r.available), Some(3));
        // Ajustar um pack sem relatório não cria nada.
        reports.update(b, |report| report.available = 9);
        assert!(reports.get(b).is_none());
    }
}
