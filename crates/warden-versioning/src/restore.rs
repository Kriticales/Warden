//! "Voltar para esta versão" e "Recuperar" um ponto de segurança, de forma transacional
//! (ARCHITECTURE §11; SPEC T17, CA-T17-01 a CA-T17-03).
//!
//! 1. Confere que o histórico aceita escrita e acha a árvore de destino.
//! 2. Grava um ponto de segurança com a pasta como está (é por ele que o estado anterior pode
//!    ser recuperado depois).
//! 3. Calcula as operações: apagar o que não existe no destino e gravar o que falta ou
//!    difere. Arquivos excluídos pelo `.gitignore` da pasta, pelo da raiz do destino ou pelo do
//!    último commit (e fora do último commit e do destino) não são guardados nem tocados. Um
//!    arquivo ignorado que ocupa um caminho do destino vai antes para o ponto de segurança.
//! 4. **Preparação:** grava o conteúdo novo de cada arquivo numa pasta de preparação na raiz
//!    do pack (`.warden-restore-<pid>-<n>.warden-tmp`, no mesmo disco), com `fsync`. Uma falha
//!    aqui não mudou nada no pack.
//! 5. **Aplicação:** primeiro as remoções, depois as gravações, só com renomeações: o arquivo
//!    atual vai para a pasta de preparação (reserva) e o novo toma o lugar dele. Pastas que
//!    faltam são criadas e pastas vazias no lugar de um arquivo, removidas, cada uma como um
//!    passo. Onde o disco não diferencia a caixa (Windows), a pasta que o destino escreve com
//!    outra caixa é renomeada em dois passos: criar o nome novo não o mudaria. Um arquivo aberto
//!    pelo jogo ou pelo antivírus faz a renomeação falhar ([`Error::FileInUse`]).
//! 6. **Desfazer:** em qualquer falha, os passos já feitos são revertidos de trás para frente,
//!    renomeando as reservas de volta (bytes idênticos aos de antes). Se uma reserva não puder
//!    voltar, o arquivo é regravado a partir do ponto de segurança. Só se isso também falhar a
//!    operação devolve [`Error::RollbackFailed`], com o nome do ponto de segurança.
//! 7. Sucesso: a pasta de preparação é apagada e as pastas que ficaram vazias, removidas.
//!
//! Não move a branch nem as tags: depois de voltar, "Salvar versão" cria uma versão nova a
//! partir dali.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use git2::Oid;
use serde::{Deserialize, Serialize};
use warden_core::{TEMP_SUFFIX, fault, resolve_inside};

use crate::error::{Error, GitContext as _, Result};
use crate::moment::Moment;
use crate::repo::{Identity, PackRepo};
use crate::safety::{SafetyPoint, SafetyReason};
use crate::worktree::TreeFile;

/// Começo do nome provisório de uma pasta cujo nome está trocando de caixa.
const CASE_PREFIX: &str = ".warden-case-";

/// Começo do nome da pasta de preparação, na raiz do pack; termina em [`TEMP_SUFFIX`].
pub(crate) const STAGING_PREFIX: &str = ".warden-restore-";

/// Contador para nomes temporários únicos dentro do processo.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Para onde voltar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreTarget {
    /// Uma versão salva (`1.2.0`).
    Version(String),
    /// Um ponto de segurança, pelo nome.
    SafetyPoint(String),
}

/// Resultado de uma restauração bem-sucedida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    /// Ponto de segurança com o estado de antes da restauração (CA-T17-03).
    pub safety_point: SafetyPoint,
    /// Arquivos gravados (novos ou com conteúdo trocado).
    pub written: Vec<String>,
    /// Arquivos apagados.
    pub deleted: Vec<String>,
    /// Temporários que não puderam ser apagados no fim (o antivírus pode segurá-los por um
    /// instante); a próxima restauração que der certo os apaga.
    pub leftover_temp_files: Vec<String>,
}

/// Uma operação sobre um arquivo.
#[derive(Debug)]
enum Op {
    Delete {
        path: String,
        absolute: PathBuf,
    },
    Write {
        path: String,
        absolute: PathBuf,
        oid: Oid,
    },
}

/// Um passo já aplicado, para desfazer.
#[derive(Debug)]
enum Applied {
    /// O arquivo foi para a reserva.
    MovedAside {
        path: String,
        absolute: PathBuf,
        backup: PathBuf,
    },
    /// O conteúdo novo tomou o lugar do arquivo (que não existia ou já está na reserva).
    Placed { path: String, absolute: PathBuf },
    /// Pasta criada para um arquivo novo.
    CreatedDir(PathBuf),
    /// Pasta vazia removida para dar lugar a um arquivo.
    RemovedDir(PathBuf),
    /// Pasta renomeada (um dos dois passos da troca de caixa do nome).
    RenamedDir { from: PathBuf, to: PathBuf },
}

impl PackRepo {
    /// Volta a pasta do pack para a árvore de uma versão salva ou de um ponto de segurança,
    /// de forma transacional (veja a documentação do módulo).
    ///
    /// Erros: os de [`PackRepo::check_writable`]; [`Error::VersionNotFound`] e
    /// [`Error::SafetyPointNotFound`] antes de qualquer mudança; [`Error::FileInUse`] e erros
    /// de disco com o pack já de volta ao estado anterior; [`Error::RollbackFailed`] se nem o
    /// desfazer funcionou.
    pub fn restore(
        &self,
        target: &RestoreTarget,
        identity: &Identity,
        when: Moment,
    ) -> Result<RestoreReport> {
        self.check_writable()?;
        // Antes de olhar a pasta: a sobra de uma volta interrompida é ignorada pelo git, e o que
        // está nela ficaria fora do ponto de segurança.
        finish_interrupted_case_renames(&self.root);
        let (target_commit, reason) = match target {
            RestoreTarget::Version(version) => (
                self.version_commit(version)?,
                SafetyReason::RestoreVersion {
                    version: version.clone(),
                },
            ),
            RestoreTarget::SafetyPoint(name) => {
                let point = self.safety_point(name)?;
                let commit = Oid::from_str(&point.commit).ctx("ler o ponto de segurança")?;
                (
                    commit,
                    SafetyReason::RecoverSafetyPoint {
                        created_at: point.created_at,
                    },
                )
            }
        };
        let target_tree = self
            .repo
            .find_commit(target_commit)
            .ctx("ler o commit de destino")?
            .tree_id();

        let wanted = self.tree_files(target_tree)?;
        let current_tree = self.snapshot_tree_for_restore(&wanted)?;
        let safety_point =
            self.create_safety_point_from_tree(current_tree, &reason, identity, when)?;

        let current = self.tree_files(current_tree)?;
        let ops = self.plan(&current, &wanted)?;

        let mut transaction = Transaction {
            repo: self,
            snapshot: &current,
            wanted: &wanted,
            ignore_case: self.ignore_case()?,
            checked_dirs: BTreeSet::new(),
            staging: None,
            staged: Vec::new(),
            applied: Vec::new(),
        };
        let outcome = transaction
            .stage(&ops)
            .and_then(|()| transaction.apply(&ops));
        if let Err(error) = outcome {
            let failed = transaction.rollback();
            return Err(if failed.is_empty() {
                error
            } else {
                Error::RollbackFailed {
                    safety_point: safety_point.name,
                    paths: failed,
                    source: Box::new(error),
                }
            });
        }
        let mut leftover = transaction.finish(&ops);
        leftover.extend(self.remove_old_staging(&wanted));
        leftover.sort();
        leftover.dedup();
        let mut report = RestoreReport {
            safety_point,
            written: Vec::new(),
            deleted: Vec::new(),
            leftover_temp_files: leftover,
        };
        for op in &ops {
            match op {
                Op::Delete { path, .. } => report.deleted.push(path.clone()),
                Op::Write { path, .. } => report.written.push(path.clone()),
            }
        }
        report.deleted.sort();
        Ok(report)
    }

    /// Apaga as pastas de preparação que voltas interrompidas deixaram na raiz do pack. Só depois
    /// de uma restauração que deu certo: após um [`Error::RollbackFailed`], elas guardam as
    /// reservas que não voltaram. Uma pasta que faz parte do destino fica. Devolve o que sobrou.
    fn remove_old_staging(&self, wanted: &BTreeMap<String, TreeFile>) -> Vec<String> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) => {
                tracing::warn!(erro = %error, "não deu para procurar sobras de restauração");
                return Vec::new();
            }
        };
        let mut leftover = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let is_staging = name.starts_with(STAGING_PREFIX)
                && name.ends_with(TEMP_SUFFIX)
                && entry.file_type().is_ok_and(|kind| kind.is_dir());
            let inside = format!("{name}/");
            if !is_staging || wanted.keys().any(|path| path.starts_with(&inside)) {
                continue;
            }
            let path = entry.path();
            if let Err(error) = remove_dir_all(&path)
                && error.kind() != io::ErrorKind::NotFound
            {
                leftover.push(path.display().to_string());
            }
        }
        leftover
    }

    /// Remoções (as mais fundas primeiro) e depois gravações (em ordem de caminho).
    fn plan(
        &self,
        current: &BTreeMap<String, TreeFile>,
        wanted: &BTreeMap<String, TreeFile>,
    ) -> Result<Vec<Op>> {
        let mut ops = Vec::new();
        for path in current
            .keys()
            .rev()
            .filter(|path| !wanted.contains_key(*path))
        {
            ops.push(Op::Delete {
                absolute: resolve_inside(&self.root, path)?,
                path: path.clone(),
            });
        }
        for (path, file) in wanted {
            if current.get(path).map(|current| current.oid) != Some(file.oid) {
                ops.push(Op::Write {
                    absolute: resolve_inside(&self.root, path)?,
                    path: path.clone(),
                    oid: file.oid,
                });
            }
        }
        Ok(ops)
    }
}

struct Transaction<'a> {
    repo: &'a PackRepo,
    /// Arquivos da pasta antes da restauração (árvore do ponto de segurança).
    snapshot: &'a BTreeMap<String, TreeFile>,
    /// Arquivos do destino.
    wanted: &'a BTreeMap<String, TreeFile>,
    /// Se o git compara os nomes sem olhar a caixa (`core.ignorecase`).
    ignore_case: bool,
    /// Pastas do destino cuja caixa já foi conferida.
    checked_dirs: BTreeSet<String>,
    /// Pasta de preparação, depois de criada.
    staging: Option<PathBuf>,
    /// Conteúdos novos preparados, na ordem das gravações.
    staged: Vec<PathBuf>,
    /// Passos já aplicados, na ordem.
    applied: Vec<Applied>,
}

impl Transaction<'_> {
    /// Caminho novo dentro da pasta de preparação (criada na primeira chamada).
    fn staging_file(&mut self) -> Result<PathBuf> {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = if let Some(dir) = &self.staging {
            dir.clone()
        } else {
            let dir = self.repo.root.join(format!(
                "{STAGING_PREFIX}{}-{counter}{TEMP_SUFFIX}",
                std::process::id()
            ));
            fs::create_dir(&dir).map_err(|e| Error::io("criar a pasta", &dir, e))?;
            self.staging = Some(dir.clone());
            dir
        };
        Ok(dir.join(format!("{counter}")))
    }

    /// Grava o conteúdo novo de cada arquivo na pasta de preparação.
    fn stage(&mut self, ops: &[Op]) -> Result<()> {
        for op in ops {
            let Op::Write { oid, .. } = op else {
                continue;
            };
            let blob = self
                .repo
                .repo
                .find_blob(*oid)
                .ctx("ler um arquivo da versão")?;
            let temp = self.staging_file()?;
            fault::check("versioning.restore.stage").map_err(|e| Error::io("gravar", &temp, e))?;
            write_new_file(&temp, blob.content()).map_err(|e| Error::io("gravar", &temp, e))?;
            self.staged.push(temp);
        }
        Ok(())
    }

    /// Remoções e depois gravações, só com renomeações.
    fn apply(&mut self, ops: &[Op]) -> Result<()> {
        let mut staged = std::mem::take(&mut self.staged).into_iter();
        for op in ops {
            let absolute = match op {
                Op::Delete { absolute, .. } | Op::Write { absolute, .. } => absolute,
            };
            fault::check("versioning.restore.apply")
                .map_err(|e| Error::io("aplicar a restauração em", absolute, e))?;
            match op {
                Op::Delete { path, absolute } => self.move_aside(path, absolute)?,
                Op::Write { path, absolute, .. } => {
                    let temp = staged.next().ok_or_else(|| {
                        Error::Internal("conteúdo preparado da restauração faltando".into())
                    })?;
                    self.match_folder_case(path)?;
                    if let Some(parent) = absolute.parent() {
                        self.create_dirs(parent)?;
                    }
                    match fs::symlink_metadata(absolute) {
                        Ok(meta) if meta.is_dir() => {
                            // Pasta que a versão de destino tem como arquivo: só sai se estiver
                            // vazia (os arquivos dela já foram para a reserva).
                            fs::remove_dir(absolute)
                                .map_err(|e| Error::io("remover a pasta", absolute, e))?;
                            self.applied.push(Applied::RemovedDir(absolute.clone()));
                        }
                        Ok(_) => self.move_aside(path, absolute)?,
                        Err(_) => {}
                    }
                    rename(&temp, absolute).map_err(|e| file_error(path, absolute, e))?;
                    self.applied.push(Applied::Placed {
                        path: path.clone(),
                        absolute: absolute.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Renomeia as pastas de `path` que no disco têm a mesma grafia a menos da caixa, onde o
    /// git as trata como a mesma (Windows): escrever o arquivo pelo nome novo deixaria a pasta
    /// com o nome antigo. A pasta que o destino também escreve com o nome antigo fica como está.
    fn match_folder_case(&mut self, path: &str) -> Result<()> {
        if !self.ignore_case {
            return Ok(());
        }
        let Some((folders, _)) = path.rsplit_once('/') else {
            return Ok(());
        };
        let mut dir = self.repo.root.clone();
        let mut prefix = String::new();
        for wanted_name in folders.split('/') {
            let inside = format!("{prefix}{wanted_name}");
            if self.checked_dirs.insert(inside.clone()) {
                let Some(on_disk) = other_case_folder(&dir, wanted_name)? else {
                    dir.push(wanted_name);
                    prefix = format!("{inside}/");
                    continue;
                };
                let old_prefix = format!("{prefix}{on_disk}/");
                if !self.wanted.keys().any(|key| key.starts_with(&old_prefix)) {
                    self.rename_folder(&inside, &dir.join(on_disk), &dir.join(wanted_name))?;
                }
            }
            dir.push(wanted_name);
            prefix = format!("{inside}/");
        }
        Ok(())
    }

    /// Troca o nome de `from` para `to`, que só difere na caixa, passando por um nome provisório
    /// ao lado: nem todo disco muda só a caixa numa renomeação.
    fn rename_folder(&mut self, path: &str, from: &Path, to: &Path) -> Result<()> {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        // O nome provisório guarda o de antes, para ser devolvido se o Warden for encerrado aqui.
        let original = from
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let temp = from.with_file_name(case_temp_name(counter, &original));
        for (source, target) in [(from, temp.as_path()), (temp.as_path(), to)] {
            fault::check("versioning.restore.case")
                .map_err(|e| Error::io("renomear a pasta", source, e))?;
            rename(source, target).map_err(|e| file_error(path, source, e))?;
            self.applied.push(Applied::RenamedDir {
                from: source.to_path_buf(),
                to: target.to_path_buf(),
            });
        }
        Ok(())
    }

    /// Cria as pastas que faltam até `dir`, cada uma como um passo.
    fn create_dirs(&mut self, dir: &Path) -> Result<()> {
        let mut missing = Vec::new();
        let mut current = Some(dir);
        while let Some(path) = current {
            if path == self.repo.root || path.is_dir() {
                break;
            }
            missing.push(path.to_path_buf());
            current = path.parent();
        }
        for path in missing.into_iter().rev() {
            fs::create_dir(&path).map_err(|e| Error::io("criar a pasta", &path, e))?;
            self.applied.push(Applied::CreatedDir(path));
        }
        Ok(())
    }

    fn move_aside(&mut self, path: &str, absolute: &Path) -> Result<()> {
        let backup = self.staging_file()?;
        rename(absolute, &backup).map_err(|e| file_error(path, absolute, e))?;
        self.applied.push(Applied::MovedAside {
            path: path.to_owned(),
            absolute: absolute.to_path_buf(),
            backup,
        });
        Ok(())
    }

    /// Desfaz os passos aplicados e apaga a pasta de preparação. Devolve os caminhos que não
    /// voltaram ao estado anterior.
    fn rollback(&mut self) -> Vec<String> {
        let mut failed = BTreeSet::new();
        while let Some(step) = self.applied.pop() {
            match step {
                Applied::Placed { path, absolute } => {
                    let removed = fault::check("versioning.restore.rollback")
                        .and_then(|()| remove_file(&absolute));
                    if removed.is_err() {
                        failed.insert(path);
                    }
                }
                Applied::MovedAside {
                    path,
                    absolute,
                    backup,
                } => {
                    let back = fault::check("versioning.restore.rollback")
                        .and_then(|()| rename(&backup, &absolute));
                    if back.is_ok() || self.rewrite_from_snapshot(&path, &absolute).is_ok() {
                        failed.remove(&path);
                    } else {
                        failed.insert(path);
                    }
                }
                Applied::CreatedDir(dir) => {
                    // Só sai se estiver vazia; se algo ficou dentro, o caminho já está na
                    // lista de falhas.
                    let _ = fs::remove_dir(&dir);
                }
                Applied::RemovedDir(dir) => {
                    if fs::create_dir(&dir).is_err() && !dir.is_dir() {
                        failed.insert(dir.display().to_string());
                    }
                }
                Applied::RenamedDir { from, to } => {
                    let back = fault::check("versioning.restore.rollback")
                        .and_then(|()| rename(&to, &from));
                    if back.is_err() {
                        failed.insert(to.display().to_string());
                    }
                }
            }
        }
        if let Some(staging) = self.staging.take() {
            // Com falhas, a pasta de preparação guarda as reservas que não voltaram: fica para
            // a pessoa (e o ponto de segurança tem tudo). Sem falhas, a próxima restauração que
            // der certo apaga o que não sair agora ([`PackRepo::remove_old_staging`]).
            if failed.is_empty() {
                let _ = fs::remove_dir_all(&staging);
            }
        }
        failed.into_iter().collect()
    }

    /// Regrava um arquivo com o conteúdo que tinha antes (árvore do ponto de segurança).
    fn rewrite_from_snapshot(&self, path: &str, absolute: &Path) -> Result<()> {
        let file = self
            .snapshot
            .get(path)
            .ok_or_else(|| Error::Internal(format!("{path} fora do ponto de segurança")))?;
        let blob = self
            .repo
            .repo
            .find_blob(file.oid)
            .ctx("ler um arquivo do ponto de segurança")?;
        if let Some(parent) = absolute.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io("criar a pasta", parent, e))?;
        }
        warden_core::atomic_write(absolute, blob.content())?;
        Ok(())
    }

    /// Apaga a pasta de preparação e as pastas que ficaram vazias. Devolve o que sobrou.
    fn finish(&mut self, ops: &[Op]) -> Vec<String> {
        let mut leftover = Vec::new();
        if let Some(staging) = self.staging.take()
            && let Err(error) = remove_dir_all(&staging)
            && error.kind() != io::ErrorKind::NotFound
        {
            leftover.push(staging.display().to_string());
        }
        let mut dirs = BTreeSet::new();
        for op in ops {
            if let Op::Delete { absolute, .. } = op {
                let mut current = absolute.parent();
                while let Some(dir) = current {
                    if dir == self.repo.root || !dir.starts_with(&self.repo.root) {
                        break;
                    }
                    dirs.insert(dir.to_path_buf());
                    current = dir.parent();
                }
            }
        }
        // Mais fundas primeiro, só as vazias; uma pasta com algo dentro (inclusive arquivos
        // ignorados) fica.
        let mut dirs: Vec<PathBuf> = dirs.into_iter().collect();
        dirs.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
        for dir in dirs {
            let _ = fs::remove_dir(&dir);
        }
        leftover
    }
}

/// Nome, como está no disco, da pasta de `parent` que só difere de `name` na caixa, quando não
/// há uma com o nome exato. `None` também se `parent` não existe.
fn other_case_folder(parent: &Path, name: &str) -> Result<Option<String>> {
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(Error::io("listar", parent, error)),
    };
    let lower = name.to_lowercase();
    let mut found = None;
    for entry in entries {
        let entry = entry.map_err(|e| Error::io("listar", parent, e))?;
        let Ok(entry_name) = entry.file_name().into_string() else {
            continue;
        };
        if entry_name == name {
            return Ok(None);
        }
        if entry_name.to_lowercase() == lower && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            found = Some(entry_name);
        }
    }
    Ok(found)
}

fn write_new_file(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

/// Arquivo em uso por outro programa vira [`Error::FileInUse`]; o resto, erro de disco.
fn file_error(path: &str, absolute: &Path, error: io::Error) -> Error {
    if is_in_use(&error) {
        Error::FileInUse {
            path: path.to_owned(),
            source: error,
        }
    } else {
        Error::io("substituir", absolute, error)
    }
}

/// `ERROR_SHARING_VIOLATION` (32), `ERROR_LOCK_VIOLATION` (33) e "acesso negado" (5), que o
/// Windows devolve ao renomear um arquivo aberto sem permissão de remoção compartilhada
/// (`warden_core::is_windows_sharing_error`, ARCHITECTURE §15).
fn is_in_use(error: &io::Error) -> bool {
    warden_core::is_windows_sharing_error(error)
}

/// Renomeia com algumas tentativas curtas no Windows, onde o antivírus e o indexador abrem o
/// arquivo recém-gravado por instantes (mesma regra do `atomic_write` da `warden-core`).
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    retry(|| fs::rename(from, to))
}

/// Apaga uma pasta inteira; arquivos somente leitura (reservas de arquivos assim) têm o
/// atributo tirado antes, porque o Windows não os apaga.
fn remove_dir_all(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if fs::symlink_metadata(&path)?.is_dir() {
            remove_dir_all(&path)?;
        } else {
            remove_file(&path)?;
        }
    }
    retry(|| fs::remove_dir(dir))
}

/// Apaga um arquivo (já ausente conta como apagado). No Windows, um arquivo somente leitura
/// não pode ser apagado: o atributo é tirado e a remoção, repetida.
fn remove_file(path: &Path) -> io::Result<()> {
    let remove = || match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    };
    match retry(remove) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let Ok(meta) = fs::symlink_metadata(path) else {
                return Err(error);
            };
            let mut permissions = meta.permissions();
            if !permissions.readonly() {
                return Err(error);
            }
            // Só tira o "somente leitura" de um arquivo que o Warden vai apagar em seguida (a
            // reserva de um arquivo já restaurado); no Linux o atributo não impede a remoção.
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(path, permissions)?;
            retry(remove)
        }
        other => other,
    }
}

/// A política de novas tentativas da `warden-core` (ARCHITECTURE §15): só o erro de
/// compartilhamento do Windows, poucas vezes e por pouco tempo.
fn retry(action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    warden_core::retry_on_sharing_error(action)
}

/// O nome provisório da pasta `original` durante uma troca de caixa.
fn case_temp_name(counter: u64, original: &str) -> String {
    format!(
        "{CASE_PREFIX}{}-{counter}.{original}{TEMP_SUFFIX}",
        std::process::id()
    )
}

/// O nome que a pasta tinha, se `name` é o nome provisório de uma troca de caixa
/// (`.warden-case-<processo>-<n>.<nome de antes>.warden-tmp`).
#[must_use]
pub fn name_before_case_rename(name: &str) -> Option<&str> {
    let rest = name.strip_prefix(CASE_PREFIX)?.strip_suffix(TEMP_SUFFIX)?;
    let (id, original) = rest.split_once('.')?;
    let (process, counter) = id.split_once('-')?;
    let number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    // Um nome vindo de fora não pode criar um `.git` dentro do pack. O Windows ignora ponto e
    // espaço no fim do nome.
    let git = original
        .trim_end_matches(['.', ' '])
        .eq_ignore_ascii_case(".git");
    (number(process) && number(counter) && !original.is_empty() && !git).then_some(original)
}

/// As pastas do pack que uma troca de caixa interrompida deixou com o nome provisório e cujo nome
/// de antes está livre: `(provisória, de antes)`. Só olha.
#[must_use]
pub fn interrupted_case_renames(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            // Atalhos e junções não são pastas aqui: nada é seguido para fora do pack.
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) || entry.file_name() == ".git" {
                continue;
            }
            let name = entry.file_name();
            match name.to_str().and_then(name_before_case_rename) {
                Some(original) => {
                    let original = folder.join(original);
                    // Se alguém já criou outra pasta com o nome, não se junta nem se troca nada.
                    if fs::symlink_metadata(&original).is_err() {
                        found.push((entry.path(), original));
                    }
                }
                None => folders.push(entry.path()),
            }
        }
    }
    found
}

/// Devolve o nome às pastas de [`interrupted_case_renames`]; `true` se alguma voltou. Quem chama
/// segura a trava de escrita do pack: sem ela, a sobra pode ser uma troca ainda em curso.
pub fn finish_interrupted_case_renames(root: &Path) -> bool {
    let mut changed = false;
    loop {
        let mut renamed = false;
        for (temp, original) in interrupted_case_renames(root) {
            match rename(&temp, &original) {
                Ok(()) => renamed = true,
                Err(error) => tracing::warn!(
                    erro = %error,
                    "não deu para devolver o nome de uma pasta que ficou com o nome provisório"
                ),
            }
        }
        if !renamed {
            return changed;
        }
        changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_nome_provisorio_de_uma_pasta_guarda_o_nome_de_antes() {
        for original in ["config", "Meu.mod 1.20", "Ação"] {
            let temp = case_temp_name(3, original);
            assert!(temp.ends_with(TEMP_SUFFIX), "{temp}");
            assert_eq!(name_before_case_rename(&temp), Some(original));
        }
        for other in ["config", ".warden-restore-1-0.warden-tmp"] {
            assert_eq!(name_before_case_rename(other), None);
        }
    }

    /// Um pack vindo de fora pode trazer a pasta já com um nome nesse formato: ela não pode
    /// virar um `.git` numa subpasta.
    #[test]
    fn um_nome_provisorio_forjado_nao_vira_uma_pasta_git() {
        let dir = tempfile::tempdir().unwrap();
        let forged = dir.path().join("sub/.warden-case-1-0..git.warden-tmp");
        fs::create_dir_all(&forged).unwrap();

        assert!(!finish_interrupted_case_renames(dir.path()));

        assert!(forged.is_dir());
        assert!(!dir.path().join("sub/.git").exists());
        // O Windows ignora ponto e espaço no fim do nome; e antes do nome antigo vêm o
        // processo e o contador, os dois números.
        for name in [
            ".warden-case-1-0..GIT.warden-tmp",
            ".warden-case-1-0..git..warden-tmp",
            ".warden-case-1-0..git .warden-tmp",
            ".warden-case-a-0.config.warden-tmp",
            ".warden-case-1-.config.warden-tmp",
            ".warden-case-1.config.warden-tmp",
        ] {
            assert_eq!(name_before_case_rename(name), None, "{name}");
        }
    }

    #[test]
    fn so_erros_de_compartilhamento_do_windows_sao_arquivo_em_uso() {
        let sharing = io::Error::from_raw_os_error(32);
        assert_eq!(is_in_use(&sharing), cfg!(windows));
        assert!(!is_in_use(&io::Error::other("x")));
        let error = file_error("a", Path::new("C:/p/a"), io::Error::other("x"));
        assert!(matches!(error, Error::Core(_)));
        let error = file_error("a", Path::new("C:/p/a"), sharing);
        assert_eq!(matches!(error, Error::FileInUse { .. }), cfg!(windows));
    }

    #[test]
    fn apagar_pasta_com_arquivo_somente_leitura() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("preparo");
        fs::create_dir_all(inner.join("sub")).unwrap();
        let file = inner.join("sub").join("reserva");
        fs::write(&file, b"x").unwrap();
        let mut permissions = fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions).unwrap();
        remove_dir_all(&inner).unwrap();
        assert!(!inner.exists());
        // Arquivo ausente conta como apagado.
        remove_file(&file).unwrap();
    }
}
