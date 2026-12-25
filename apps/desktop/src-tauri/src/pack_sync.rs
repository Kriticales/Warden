//! A cópia do pack para as pastas em que ele roda: a instância de teste, o servidor local e as
//! bases da busca do culpado (ADR-0078; ARCHITECTURE §8.2, item 13, e §15).
//!
//! A cópia usa só o pack e o cache, com a trava de leitura. Se falta algum arquivo, a trava é
//! solta, o arquivo é baixado e tudo recomeça: o pack, as opções e a instância são lidos de novo.
//! A cópia que vale é a da última volta, com todas as pastas e o que o chamador leu do pack sob a
//! mesma guarda. Por isso o pack pode mudar durante os downloads, e o que roda é um estado só
//! dele, o mais novo.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use warden_core::{PackId, ProgressSink as _};
use warden_instance::{
    BlockedFile, CopyOutcome, FetchedFiles, InstanceDirs, MaterializeOptions, MissingFiles,
    ModifiedFile, Report, STAGE, STAGE_LABEL, Sources, fetch_missing, materialize_cached,
};

use crate::error::{AppError, AppErrorCode};
use crate::operations::OperationHandle;
use crate::state::AppState;

/// Quantas vezes seguidas a preparação busca arquivos ou refaz o jogo. Um pack parado gasta uma.
const MAX_ATTEMPTS: u32 = 3;

/// Quantos arquivos do pack editados fora do Warden o registro do app cita pelo nome.
const STALE_FILES_LOGGED: usize = 20;

/// Uma pasta que recebe o pack.
pub(crate) struct CopyTarget {
    pub(crate) dirs: InstanceDirs,
    pub(crate) options: MaterializeOptions,
}

/// O que o chamador leu do pack nesta volta.
pub(crate) enum Reading<T> {
    /// Copie para estas pastas.
    Copy { read: T, targets: Vec<CopyTarget> },
    /// O pack mudou em algo que o chamador precisa refazer antes: não copie.
    Stop(T),
}

/// Como a cópia acabou.
pub(crate) enum Synced<T> {
    /// Todas as pastas prontas, com o que foi lido sob a mesma guarda.
    Copied(T),
    /// O chamador pediu para parar ([`Reading::Stop`]).
    Stopped(T),
}

/// No que os chamadores diferem.
pub(crate) struct SyncRules {
    /// Com arquivos que falharam e arquivos bloqueados, o erro vem antes da espera pelos
    /// downloads manuais.
    pub(crate) failures_first: bool,
    /// O erro para arquivos alterados na instância que a cópia substituiria.
    pub(crate) needs_review: fn(&[ModifiedFile]) -> AppError,
}

/// A cópia de uma preparação, com as buscas que ela já fez.
pub(crate) struct PackSync<'a> {
    state: &'a AppState,
    pack_id: PackId,
    handle: &'a OperationHandle,
    rules: SyncRules,
    sources: Sources,
    fetched: FetchedFiles,
    attempts: u32,
}

/// Uma volta com a trava na mão.
enum Pass<T> {
    Stopped(T),
    Missing(Vec<MissingFiles>),
    Copied(T, Vec<Report>),
}

impl<'a> PackSync<'a> {
    pub(crate) fn new(
        state: &'a AppState,
        pack_id: PackId,
        handle: &'a OperationHandle,
        rules: SyncRules,
    ) -> Result<Self, AppError> {
        Ok(Self {
            state,
            pack_id,
            handle,
            rules,
            sources: crate::test_session::materialize_sources(state)?,
            fetched: FetchedFiles::default(),
            attempts: 0,
        })
    }

    /// Copia o pack. `read` recebe a pasta dele e roda a cada volta, com a trava de leitura na
    /// mão: só disco, e tudo o que o chamador vai usar do pack sai dela.
    ///
    /// Mods bloqueados para outros apps esperam os downloads manuais (T20) sem a trava, e a
    /// cópia recomeça depois. Erros: `app.TEST_PACK_KEEPS_CHANGING`, `instance.SYNC_INCOMPLETE`,
    /// o de [`SyncRules::needs_review`] e o cancelamento.
    pub(crate) async fn copy<T, F>(
        &mut self,
        read: impl Fn(PathBuf) -> F,
    ) -> Result<Synced<T>, AppError>
    where
        F: Future<Output = Result<Reading<T>, AppError>>,
    {
        self.handle.stage(STAGE, STAGE_LABEL);
        loop {
            self.handle.ensure_not_cancelled()?;
            let pass = {
                let _lock = self
                    .state
                    .locks
                    .read_cancellable(self.pack_id, self.handle)
                    .await?;
                let root = crate::commands::inventory::pack_root(self.state, self.pack_id)?;
                let reading = read(root.clone()).await?;
                self.pass(&root, reading).await?
            };
            match pass {
                Pass::Stopped(read) => {
                    self.spend_attempt()?;
                    return Ok(Synced::Stopped(read));
                }
                Pass::Missing(missing) => {
                    self.spend_attempt()?;
                    for files in &missing {
                        let cancel = self.handle.token();
                        fetch_missing(&self.sources, files, &mut self.fetched, cancel)
                            .await
                            .map_err(|error| AppError::from_domain(&error))?;
                    }
                }
                Pass::Copied(read, reports) => {
                    let blocked = self.blocked(reports)?;
                    if blocked.is_empty() {
                        return Ok(Synced::Copied(read));
                    }
                    self.wait_manual_downloads(blocked).await?;
                }
            }
        }
    }

    /// Uma volta: copia para todas as pastas, ou diz o que falta em todas elas.
    async fn pass<T>(&self, root: &Path, reading: Reading<T>) -> Result<Pass<T>, AppError> {
        let (read, targets) = match reading {
            Reading::Stop(read) => return Ok(Pass::Stopped(read)),
            Reading::Copy { read, targets } => (read, targets),
        };
        let mut missing = Vec::new();
        let mut reports = Vec::new();
        for CopyTarget { dirs, options } in &targets {
            let outcome = materialize_cached(
                &self.sources.cache,
                root,
                dirs,
                options,
                &self.fetched,
                self.handle,
                self.handle.token(),
            )
            .await
            .map_err(|error| AppError::from_domain(&error))?;
            match outcome {
                CopyOutcome::NeedsReview(files) => return Err((self.rules.needs_review)(&files)),
                CopyOutcome::Missing(files) => missing.push(files),
                CopyOutcome::Done(report) => {
                    log_copy(&report, options);
                    reports.push(report);
                }
            }
        }
        Ok(if missing.is_empty() {
            Pass::Copied(read, reports)
        } else {
            Pass::Missing(missing)
        })
    }

    /// Gasta uma das tentativas seguidas.
    fn spend_attempt(&mut self) -> Result<(), AppError> {
        if self.attempts == MAX_ATTEMPTS {
            return Err(AppError::new(AppErrorCode::TestPackKeepsChanging));
        }
        self.attempts += 1;
        Ok(())
    }

    /// Os arquivos bloqueados de todas as pastas, uma vez cada um, ou o erro dos que falharam.
    fn blocked(&self, reports: Vec<Report>) -> Result<Vec<BlockedFile>, AppError> {
        let failure = reports.iter().find_map(Report::incomplete_error);
        let mut seen = BTreeSet::new();
        let blocked: Vec<BlockedFile> = reports
            .into_iter()
            .flat_map(|report| report.blocked)
            .filter(|file| seen.insert(file.metafile.clone()))
            .collect();
        match failure {
            Some(error) if self.rules.failures_first || blocked.is_empty() => {
                Err(AppError::from_domain(&error))
            }
            _ => Ok(blocked),
        }
    }

    /// Espera a pessoa baixar os arquivos (T20), sem a trava. O que as buscas de antes
    /// responderam não vale mais, e a contagem recomeça: a demora foi da pessoa.
    async fn wait_manual_downloads(&mut self, blocked: Vec<BlockedFile>) -> Result<(), AppError> {
        self.state
            .manual_downloads
            .wait(
                self.pack_id,
                blocked,
                Arc::clone(&self.sources.cache),
                self.handle,
            )
            .await?;
        self.fetched = FetchedFiles::default();
        self.attempts = 0;
        // A espera anunciou a etapa dela.
        self.handle.stage(STAGE, STAGE_LABEL);
        Ok(())
    }
}

fn log_copy(report: &Report, options: &MaterializeOptions) {
    // Arquivos do pack editados fora do Warden: vale a versão do disco.
    let stale_files = (!report.stale_index.is_empty()).then(|| {
        let first: Vec<_> = report.stale_index.iter().take(STALE_FILES_LOGGED).collect();
        tracing::field::debug(first)
    });
    tracing::info!(
        written = report.written,
        downloaded = report.downloaded,
        removed = report.removed,
        unchanged = report.unchanged,
        side = options.side.as_str(),
        stale_index = report.stale_index.len(),
        stale_files,
        "pack copiado para o teste"
    );
}
