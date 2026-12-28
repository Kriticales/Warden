//! "Por que travou" (SPEC T13 passo 7 e T14; ARCHITECTURE §9.3): a análise pós-crash de uma
//! sessão do Testar, feita pela `warden-diagnostics` com o índice de configs de mixin da D-05
//! para apontar o mod dono, os itens ligados ao pack e tudo redigido.
//!
//! O gancho `after_exit` do Testar ([`crate::test_hooks`]) analisa logo que o jogo fecha (os
//! logs da instância são reescritos no próximo teste) e grava o resultado no `session.json`,
//! campo [`SESSION_FIELD`]. Sessões sem ele (gravadas antes disso ou com a análise que falhou)
//! são analisadas na hora, com o que ainda existe delas.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use warden_core::{AppPaths, PackId};
use warden_diagnostics::postcrash::{AnalysisContext, SessionFiles, SessionOutcome};
use warden_diagnostics::pretest::{
    asks_for_original_fabric_api, attribute_mixin_owners, build_index, redirect_to_forgified,
};
use warden_diagnostics::{LogLoader, SourceKind, SuggestedFix};
use warden_instance::InstanceDirs;
use warden_jarmeta::Loader;
use warden_launcher::LoaderSpec;
use warden_launcher::session::{SessionDir, SessionRecord, list_sessions};

use super::input::{PackSnapshot, checked, index_input, read_snapshot, store_of};
use super::report::{ItemNames, ReportFinding, finding_id, report_finding};
use crate::error::AppError;
use crate::operations::OperationHandle;
use crate::state::AppState;
use crate::test_session::{TestMode, TestSessionSummary, session_game_dir};

/// Campo do `session.json` com a análise.
pub(crate) const SESSION_FIELD: &str = "diagnosis";

/// Um arquivo lido na análise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CrashSource {
    /// Nome relativo à sessão (`logs/latest.log`, `crash-reports/crash-….txt`).
    pub(crate) name: String,
    /// Tipo.
    pub(crate) kind: SourceKind,
    /// Linhas lidas.
    pub(crate) lines: u32,
}

/// "Por que travou" de uma sessão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CrashDiagnosis {
    /// A sessão.
    pub(crate) session_id: String,
    /// Algum padrão conhecido apontou a causa (sem isso: "Não encontramos a causa
    /// automaticamente").
    pub(crate) found_cause: bool,
    /// Achados, do mais provável ao menos provável.
    pub(crate) findings: Vec<ReportFinding>,
    /// Arquivos lidos.
    pub(crate) sources: Vec<CrashSource>,
}

/// O que se sabe da sessão para analisar.
pub(crate) struct CrashRequest<'a> {
    /// Nome da pasta da sessão.
    pub(crate) session_id: &'a str,
    /// A pasta da sessão (`output.log`).
    pub(crate) session_dir: &'a Path,
    /// Início do processo (arquivos mais antigos não contam).
    pub(crate) started_at: SystemTime,
    /// Código de saída.
    pub(crate) exit_code: Option<i32>,
}

fn log_loader(loader: Loader) -> LogLoader {
    match loader {
        Loader::Fabric => LogLoader::Fabric,
        Loader::Quilt => LogLoader::Quilt,
        Loader::Forge => LogLoader::Forge,
        Loader::NeoForge => LogLoader::NeoForge,
    }
}

/// Analisa agora a sessão que rodou em `game_dir`, com os crash reports, os logs e os `mods/`
/// de lá: a instância do teste que acabou de fechar ou a pasta do servidor local (L-09).
pub(crate) async fn diagnose_in(
    state: &AppState,
    pack_id: PackId,
    request: &CrashRequest<'_>,
    game_dir: &Path,
    operation: Option<&OperationHandle>,
) -> Result<CrashDiagnosis, AppError> {
    analyze(state, pack_id, request, game_dir, game_dir, operation).await
}

/// A análise, com os registros do jogo em `records_dir` e os jars dos mods (para achar o dono de
/// uma config de mixin) em `jars_dir`.
async fn analyze(
    state: &AppState,
    pack_id: PackId,
    request: &CrashRequest<'_>,
    records_dir: &Path,
    jars_dir: &Path,
    operation: Option<&OperationHandle>,
) -> Result<CrashDiagnosis, AppError> {
    let snapshot = read_snapshot(state, pack_id, operation).await?;
    let jars_dir = jars_dir.to_path_buf();
    let cache_dir = state.paths.cache_dir();
    let context = AnalysisContext {
        loader: snapshot.loader.map(log_loader),
        minecraft: snapshot.minecraft.clone(),
    };
    let files = SessionFiles {
        session_dir: Some(request.session_dir.to_path_buf()),
        game_dir: records_dir.to_path_buf(),
        started_at: request.started_at,
    };
    let outcome = SessionOutcome {
        exit_code: request.exit_code,
        stopped_by_user: false,
        froze: false,
    };
    let index = index_input(&snapshot);
    let projects = store_projects(&snapshot);
    let (analysis, mod_paths) = tokio::task::spawn_blocking(move || {
        let mut analysis =
            warden_diagnostics::analyze_session(&files, &context, Some(&outcome))
                .map_err(|error| AppError::from_domain(&error))?;
        let mut mod_paths = HashMap::new();
        if let Some(input) = index {
            let pass = build_index(&input, &jars_dir, &cache_dir);
            attribute_mixin_owners(&mut analysis, &pass.index);
            redirect_to_forgified(
                analysis.findings.iter_mut().map(|entry| &mut entry.finding),
                &pass.index,
                projects.iter().map(|(source, id)| (*source, id.as_str())),
            );
            for (item, jar) in pass.index.items() {
                for indexed in &jar.jars {
                    for module in &indexed.mods {
                        mod_paths
                            .entry(module.id.clone())
                            .or_insert_with(|| item.clone());
                    }
                }
            }
        }
        Ok::<_, AppError>((analysis, mod_paths))
    })
    .await
    .map_err(|error| AppError::internal(format!("analisar o travamento: {error}")))??;

    let player = state.settings.get().player_name;
    let redactor = crate::commands::report::redactor(&player, &state.secrets);
    let mod_names = HashMap::new();
    let names = ItemNames::new(&snapshot.items, &mod_paths, &mod_names);
    Ok(CrashDiagnosis {
        session_id: request.session_id.to_owned(),
        found_cause: analysis.found_cause(),
        findings: analysis
            .findings
            .iter()
            .map(|entry| {
                report_finding(
                    &entry.finding,
                    Some(entry.pattern.clone()),
                    &names,
                    &redactor,
                )
            })
            .collect(),
        sources: analysis
            .sources
            .iter()
            .map(|source| CrashSource {
                name: redactor.redact(&source.name).text,
                kind: source.kind,
                lines: source.lines,
            })
            .collect(),
    })
}

/// De onde vêm os registros do jogo de uma sessão analisada depois do fato. Nunca de uma
/// instância em que outro teste possa ter escrito: sem os arquivos da sessão, a pasta dela faz
/// as vezes da pasta do jogo e só conta o `output.log`. O mesmo vale com a instância recriada
/// (ADR-0120), enquanto a pasta dela não existe.
fn records_dir(
    paths: &AppPaths,
    pack_id: PackId,
    session: &SessionDir,
    record: &SessionRecord,
) -> Result<PathBuf, AppError> {
    let mode = |record: &SessionRecord| TestSessionSummary::from_record("", record).mode;
    let game_dir = session_game_dir(paths, pack_id, session, mode(record));
    let still_there = if !game_dir.is_dir() {
        false
    } else if mode(record) == TestMode::AsPlayer {
        true
    } else {
        // Da mais nova para a mais antiga. A que ainda não tem registro pode estar rodando.
        let sessions = InstanceDirs::for_pack(paths, pack_id)
            .state_dir
            .join("sessions");
        list_sessions(&sessions)
            .map_err(|error| AppError::from_domain(&error))?
            .iter()
            .take_while(|newer| newer.dir != *session)
            .all(|newer| newer.record.as_ref().map(mode) == Some(TestMode::AsPlayer))
    };
    Ok(if still_there {
        game_dir
    } else {
        session.path().to_path_buf()
    })
}

/// O projeto de cada item do pack na loja dele.
fn store_projects(snapshot: &PackSnapshot) -> Vec<(warden_diagnostics::Source, String)> {
    snapshot
        .items
        .iter()
        .filter(|item| checked(item))
        .filter_map(|item| Some((store_of(item)?, item.project_id.clone()?)))
        .collect()
}

/// Um resultado gravado antes de o Warden tratar o Sinytra Connector leva à Fabric API original.
/// A troca vale ao devolver; o `session.json` fica como está. O pack só é lido (com a trava de
/// leitura, solta antes dos jars) quando há o que trocar: sessão de Forge ou `NeoForge` cujo
/// resultado cita a original. Sem conseguir ler o pack, vale o gravado.
async fn redirect_stored(
    state: &AppState,
    pack_id: PackId,
    loader: &LoaderSpec,
    mut diagnosis: CrashDiagnosis,
) -> CrashDiagnosis {
    let takes_connector = matches!(
        loader,
        LoaderSpec::Forge { .. } | LoaderSpec::NeoForge { .. }
    );
    let asks: Vec<bool> = diagnosis
        .findings
        .iter()
        .map(|entry| asks_for_original_fabric_api(&entry.finding))
        .collect();
    if !takes_connector || !asks.contains(&true) {
        return diagnosis;
    }
    let Ok(snapshot) = read_snapshot(state, pack_id, None).await else {
        return diagnosis;
    };
    let Some(input) = index_input(&snapshot) else {
        return diagnosis;
    };
    let projects = store_projects(&snapshot);
    let jars_dir = InstanceDirs::for_pack(&state.paths, pack_id).game_dir;
    let cache_dir = state.paths.cache_dir();
    let mut findings = diagnosis.findings.clone();
    let redirected = tokio::task::spawn_blocking(move || {
        let pass = build_index(&input, &jars_dir, &cache_dir);
        redirect_to_forgified(
            findings.iter_mut().map(|entry| &mut entry.finding),
            &pass.index,
            projects
                .iter()
                .map(|(source, project)| (*source, project.as_str())),
        );
        for (entry, asked) in findings.iter_mut().zip(asks) {
            if asked && !asks_for_original_fabric_api(&entry.finding) {
                // O mesmo que a análise de agora daria: o id e os nomes seguem a correção.
                entry.id = finding_id(&entry.finding, &entry.items);
                let fixes = entry.finding.fixes();
                entry.labels.retain(|id, _| {
                    fixes.iter().any(|fix| {
                        matches!(fix, SuggestedFix::AddDependency { mod_id, .. } if mod_id == id)
                    })
                });
            }
        }
        findings
    })
    .await;
    if let Ok(findings) = redirected {
        diagnosis.findings = findings;
    }
    diagnosis
}

/// "Por que travou" de uma sessão gravada: a análise do `session.json` ou, nas sessões sem
/// ela, a análise feita agora. Erros: `app.TEST_SESSION_NOT_FOUND`.
pub(crate) async fn crash_of_session(
    state: &AppState,
    pack_id: PackId,
    session_id: &str,
) -> Result<CrashDiagnosis, AppError> {
    let session = crate::test_session::session_dir(&state.paths, pack_id, session_id)?;
    let record = session.read_record().map_err(|error| AppError::from_domain(&error))?;
    if let Some(stored) = record.extra.get(SESSION_FIELD)
        && let Ok(diagnosis) = serde_json::from_value::<CrashDiagnosis>(stored.clone())
    {
        return Ok(redirect_stored(state, pack_id, &record.game.loader, diagnosis).await);
    }
    let started_ms = record
        .extra
        .get("startedAtMs")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let paths = state.paths.clone();
    let (records_dir, session, record) = tokio::task::spawn_blocking(move || {
        let dir = records_dir(&paths, pack_id, &session, &record)?;
        Ok::<_, AppError>((dir, session, record))
    })
    .await
    .map_err(|error| AppError::internal(format!("achar os registros da sessão: {error}")))??;
    let jars_dir = InstanceDirs::for_pack(&state.paths, pack_id).game_dir;
    analyze(
        state,
        pack_id,
        &CrashRequest {
            session_id,
            session_dir: session.path(),
            started_at: UNIX_EPOCH + Duration::from_millis(started_ms),
            exit_code: record.exit_code,
        },
        &records_dir,
        &jars_dir,
        None,
    )
    .await
}
