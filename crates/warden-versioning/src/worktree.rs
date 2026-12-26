//! Árvore de trabalho e árvores gravadas: alterações não salvas, retrato completo da pasta e
//! leitura de arquivos de uma versão.
//!
//! "Alterações não salvas" é a diferença entre a árvore de trabalho e o último commit
//! (`HEAD`), como o `git diff HEAD` com os arquivos novos: o índice só serve de cache, então
//! um índice deixado diferente por fora não muda o resultado. Arquivos excluídos pelo
//! `.gitignore` não contam, a menos que já estejam no histórico.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use git2::{
    Delta, DiffOptions, FileMode, ObjectType, Oid, Repository, Tree, TreeWalkMode, TreeWalkResult,
};
use serde::{Deserialize, Serialize};

use crate::error::{Error, GitContext as _, Result};
use crate::repo::PackRepo;

/// Regras de exclusão da raiz do pack.
const GITIGNORE: &str = ".gitignore";

/// O que aconteceu com um arquivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum FileChangeKind {
    /// Arquivo novo.
    Added,
    /// Conteúdo alterado.
    Modified,
    /// Arquivo apagado.
    Deleted,
}

/// Um arquivo alterado, com o caminho relativo à raiz do pack (separador `/`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    /// Caminho relativo (separador `/`).
    pub path: String,
    /// O que aconteceu.
    pub kind: FileChangeKind,
}

/// Arquivo de uma árvore gravada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TreeFile {
    pub(crate) oid: Oid,
    pub(crate) mode: i32,
}

/// De onde vem um lado de uma comparação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// Nada (antes da primeira versão).
    Empty,
    /// Uma árvore gravada no repositório.
    Tree(Oid),
    /// A pasta do pack como está agora.
    WorkingTree,
}

impl PackRepo {
    /// Alterações não salvas: diferença entre a árvore de trabalho e o último commit, em
    /// ordem de caminho. Vazio quando não há nada para salvar.
    pub fn unsaved_changes(&self) -> Result<Vec<FileChange>> {
        let head_tree = self.head_tree_id()?;
        self.diff(head_tree.map_or(Side::Empty, Side::Tree), Side::WorkingTree)
    }

    /// Diferença entre dois lados, em ordem de caminho.
    pub(crate) fn diff(&self, old: Side, new: Side) -> Result<Vec<FileChange>> {
        let old_tree = self.side_tree(old)?;
        let mut options = DiffOptions::new();
        options
            .include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_ignored(false)
            .include_typechange(true)
            .ignore_submodules(true);
        let diff = match new {
            Side::WorkingTree => {
                // Caminho rápido: com o índice igual à árvore (o normal depois de salvar), a
                // libgit2 usa a data e o tamanho guardados no índice e só lê os arquivos que
                // mudaram. Com o índice diferente, juntar "árvore → índice" e "índice → pasta"
                // erra arquivos novos (um arquivo fora do índice aparece como apagado), então
                // a comparação é direta, lendo todos os arquivos que podem ter mudado.
                let mut index = self.fresh_index()?;
                let index_tree = if index.has_conflicts() {
                    None
                } else {
                    index.write_tree().ok()
                };
                match &old_tree {
                    Some(tree) if index_tree == Some(tree.id()) => self
                        .repo
                        .diff_tree_to_workdir_with_index(Some(tree), Some(&mut options))
                        .ctx("comparar com a pasta do pack")?,
                    Some(tree) if index_tree.is_some() && index_tree == self.head_tree_id()? => {
                        // Commits feitos por fora depois da versão: o que está na pasta como no
                        // HEAD, e no HEAD como na versão, não mudou e não precisa ser lido.
                        let paths = self.paths_changed_through_head(tree)?;
                        if paths.is_empty() {
                            // Sem caminhos, a libgit2 compararia tudo.
                            return Ok(Vec::new());
                        }
                        options.disable_pathspec_match(true);
                        for path in paths {
                            options.pathspec(path);
                        }
                        self.repo
                            .diff_tree_to_workdir(Some(tree), Some(&mut options))
                            .ctx("comparar com a pasta do pack")?
                    }
                    _ => self
                        .repo
                        .diff_tree_to_workdir(old_tree.as_ref(), Some(&mut options))
                        .ctx("comparar com a pasta do pack")?,
                }
            }
            Side::Empty | Side::Tree(_) => {
                let new_tree = self.side_tree(new)?;
                self.repo
                    .diff_tree_to_tree(old_tree.as_ref(), new_tree.as_ref(), Some(&mut options))
                    .ctx("comparar versões")?
            }
        };
        let mut changes = Vec::new();
        for delta in diff.deltas() {
            let kind = match delta.status() {
                Delta::Added | Delta::Untracked => FileChangeKind::Added,
                Delta::Deleted => FileChangeKind::Deleted,
                Delta::Modified | Delta::Typechange => FileChangeKind::Modified,
                Delta::Unmodified | Delta::Ignored => continue,
                other => {
                    return Err(Error::Internal(format!(
                        "estado de diferença inesperado: {other:?}"
                    )));
                }
            };
            let file = match kind {
                FileChangeKind::Deleted => delta.old_file(),
                FileChangeKind::Added | FileChangeKind::Modified => delta.new_file(),
            };
            let path = file
                .path_bytes()
                .ok_or_else(|| Error::Internal("diferença sem caminho".into()))?;
            changes.push(FileChange {
                path: path_text(path)?,
                kind,
            });
        }
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(changes)
    }

    /// Caminhos que mudaram entre `old` e o HEAD ou entre o HEAD e a pasta. Só diz onde procurar:
    /// um arquivo daqui pode estar na pasta como em `old`.
    fn paths_changed_through_head(&self, old: &Tree<'_>) -> Result<BTreeSet<String>> {
        let Some(head) = self.head_tree_id()? else {
            return Ok(BTreeSet::new());
        };
        let committed = self.diff(Side::Tree(old.id()), Side::Tree(head))?;
        let unsaved = self.diff(Side::Tree(head), Side::WorkingTree)?;
        Ok(committed
            .into_iter()
            .chain(unsaved)
            .map(|change| change.path)
            .collect())
    }

    /// Grava no repositório uma árvore com a pasta do pack como está agora (todos os arquivos
    /// que o `.gitignore` não exclui, mais os que já estão no histórico), sem mexer no índice
    /// nem em nenhuma referência. Base dos pontos de segurança.
    pub(crate) fn snapshot_tree(&self) -> Result<Oid> {
        self.write_snapshot(&self.unsaved_changes()?)
    }

    /// Como [`Self::snapshot_tree`], para o ponto de segurança de uma restauração. `wanted` são
    /// os arquivos do destino.
    ///
    /// Fica de fora o que o `.gitignore` do destino ou o do HEAD exclui e não está nem no HEAD nem
    /// no destino: um mundo que só o `.gitignore` da pasta deixa à mostra não é do pack. O do HEAD
    /// conta porque, depois de voltar para uma versão antiga, o da pasta é o antigo. A restauração
    /// só apaga e troca o que está nesta árvore, então o mundo também não sai da pasta.
    ///
    /// Entra o arquivo que o `.gitignore` atual exclui mas que ocupa um caminho do destino: a
    /// restauração vai trocá-lo.
    pub(crate) fn snapshot_tree_for_restore(
        &self,
        wanted: &BTreeMap<String, TreeFile>,
    ) -> Result<Oid> {
        let mut changes = self.unsaved_changes()?;
        self.drop_ignored_by_versions(&mut changes, wanted)?;
        self.add_in_the_way(&mut changes, wanted)?;
        self.write_snapshot(&changes)
    }

    /// Tira de `changes` os arquivos novos, fora do destino, que o `.gitignore` da raiz do
    /// destino ou o do HEAD exclui.
    fn drop_ignored_by_versions(
        &self,
        changes: &mut Vec<FileChange>,
        wanted: &BTreeMap<String, TreeFile>,
    ) -> Result<()> {
        let in_head = match self.head_tree_id()? {
            Some(tree) => self.tree_files(tree)?.get(GITIGNORE).copied(),
            None => None,
        };
        let files: BTreeSet<Oid> = wanted
            .get(GITIGNORE)
            .copied()
            .into_iter()
            .chain(in_head)
            .map(|file| file.oid)
            .collect();
        // Um conjunto de regras por vez: juntos, a negação de um anularia a exclusão do outro.
        for file in files {
            self.drop_ignored_by(file, changes, wanted)?;
        }
        Ok(())
    }

    /// Tira de `changes` os arquivos novos, fora do destino, que as regras do `.gitignore` gravado
    /// em `file` excluem.
    fn drop_ignored_by(
        &self,
        file: Oid,
        changes: &mut Vec<FileChange>,
        wanted: &BTreeMap<String, TreeFile>,
    ) -> Result<()> {
        let blob = self
            .repo
            .find_blob(file)
            .ctx("ler o .gitignore da versão")?;
        let rules = String::from_utf8_lossy(blob.content());
        // Como a libgit2 ao ler o arquivo do disco: sem a marca de UTF-8 e até o primeiro NUL.
        let rules = rules.trim_start_matches('\u{feff}');
        let rules = rules.split('\0').next().unwrap_or_default();
        // As regras em memória valem para o repositório aberto inteiro; noutra abertura do mesmo
        // repositório, elas somem com ela e nunca alcançam o histórico.
        let with_rules = Repository::open(self.repo.path()).ctx("abrir o repositório")?;
        with_rules
            .add_ignore_rule(rules)
            .ctx("ler o .gitignore da versão")?;
        let mut kept = Vec::with_capacity(changes.len());
        for change in changes.drain(..) {
            // `is_path_ignored` também olha os `.gitignore` do disco: só conta o que passou a
            // ser ignorado por causa das regras da versão.
            let ignored = change.kind == FileChangeKind::Added
                && !wanted.contains_key(&change.path)
                && with_rules
                    .is_path_ignored(&change.path)
                    .ctx("ler as regras do .gitignore")?
                && !self
                    .repo
                    .is_path_ignored(&change.path)
                    .ctx("ler as regras do .gitignore")?;
            if !ignored {
                kept.push(change);
            }
        }
        *changes = kept;
        Ok(())
    }

    /// Põe em `changes` os arquivos da pasta que ocupam um caminho do destino e ainda não estão no
    /// retrato. Pastas e links simbólicos ficam de fora.
    fn add_in_the_way(
        &self,
        changes: &mut Vec<FileChange>,
        wanted: &BTreeMap<String, TreeFile>,
    ) -> Result<()> {
        let mut snapshot: BTreeSet<String> = match self.head_tree_id()? {
            Some(tree) => self.tree_files(tree)?.into_keys().collect(),
            None => BTreeSet::new(),
        };
        for change in changes.iter() {
            match change.kind {
                FileChangeKind::Deleted => {
                    snapshot.remove(&change.path);
                }
                FileChangeKind::Added | FileChangeKind::Modified => {
                    snapshot.insert(change.path.clone());
                }
            }
        }
        for path in wanted.keys().filter(|path| !snapshot.contains(*path)) {
            let absolute = warden_core::resolve_inside(&self.root, path)?;
            if is_regular_file(&absolute)? && !self.has_other_case(&snapshot, path, &absolute)? {
                changes.push(FileChange {
                    path: path.clone(),
                    kind: FileChangeKind::Added,
                });
            }
        }
        Ok(())
    }

    /// O retrato já tem este arquivo com outra caixa no nome? No Windows, `a.toml` e `A.toml`
    /// são o mesmo arquivo; no Linux, dois.
    fn has_other_case(
        &self,
        snapshot: &BTreeSet<String>,
        path: &str,
        absolute: &Path,
    ) -> Result<bool> {
        let lower = path.to_lowercase();
        for other in snapshot
            .iter()
            .filter(|other| other.to_lowercase() == lower)
        {
            let other = warden_core::resolve_inside(&self.root, other)?;
            if is_regular_file(&other)? && canonical(&other)? == canonical(absolute)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Grava a árvore do HEAD com as mudanças de `changes` (a pasta do pack em relação ao HEAD),
    /// lendo os conteúdos do disco.
    fn write_snapshot(&self, changes: &[FileChange]) -> Result<Oid> {
        let head_tree = self.head_tree_id()?;
        let base_id = if let Some(id) = head_tree {
            id
        } else {
            self.repo
                .treebuilder(None)
                .ctx("montar a árvore vazia")?
                .write()
                .ctx("gravar a árvore vazia")?
        };
        let base = self.repo.find_tree(base_id).ctx("ler a árvore do HEAD")?;
        if changes.is_empty() {
            return Ok(base.id());
        }
        // Em duas passadas: a libgit2 não troca uma pasta por um arquivo (ou o contrário) na
        // mesma atualização, então as remoções vêm antes.
        let mut removals = git2::build::TreeUpdateBuilder::new();
        let mut upserts = git2::build::TreeUpdateBuilder::new();
        for change in changes {
            match change.kind {
                FileChangeKind::Deleted => {
                    removals.remove(change.path.as_str());
                }
                FileChangeKind::Added | FileChangeKind::Modified => {
                    let absolute = warden_core::resolve_inside(&self.root, &change.path)?;
                    let blob = self
                        .repo
                        .blob_path(&absolute)
                        .ctx("guardar um arquivo no ponto de segurança")?;
                    upserts.upsert(change.path.as_str(), blob, FileMode::Blob);
                }
            }
        }
        let without_removed = removals
            .create_updated(&self.repo, &base)
            .ctx("gravar a árvore do ponto de segurança")?;
        let without_removed = self
            .repo
            .find_tree(without_removed)
            .ctx("ler a árvore do ponto de segurança")?;
        upserts
            .create_updated(&self.repo, &without_removed)
            .ctx("gravar a árvore do ponto de segurança")
    }

    /// Arquivos de um estado gravado (versão ou ponto de segurança), em ordem de caminho. Base
    /// da exportação de uma versão salva (E-01; ARCHITECTURE §12). Para a pasta atual, grava
    /// antes os conteúdos no repositório, como um ponto de segurança sem referência.
    pub fn files_at(&self, snapshot: &crate::Snapshot) -> Result<Vec<String>> {
        let tree = match self.resolve_snapshot(snapshot)? {
            Side::Empty => return Ok(Vec::new()),
            Side::Tree(id) => id,
            Side::WorkingTree => self.snapshot_tree()?,
        };
        Ok(self.tree_files(tree)?.into_keys().collect())
    }

    /// Conteúdo inteiro de um arquivo de uma versão ou ponto de segurança (`None` se ele não
    /// existe nesse estado). A pasta atual se lê direto do disco, então não é aceita aqui.
    ///
    /// Erros: [`Error::Internal`] para [`crate::Snapshot::WorkingTree`]; os de leitura.
    pub fn read_file_at(&self, snapshot: &crate::Snapshot, path: &str) -> Result<Option<Vec<u8>>> {
        let tree = match self.resolve_snapshot(snapshot)? {
            Side::Empty => return Ok(None),
            Side::Tree(id) => self.repo.find_tree(id).ctx("ler uma árvore")?,
            Side::WorkingTree => {
                return Err(Error::Internal(
                    "read_file_at não lê a pasta atual; leia o arquivo do disco".into(),
                ));
            }
        };
        let entry = match tree.get_path(std::path::Path::new(path)) {
            Ok(entry) => entry,
            Err(error) if error.code() == git2::ErrorCode::NotFound => return Ok(None),
            Err(error) => return Err(Error::git("ler um arquivo da versão", error)),
        };
        if entry.kind() != Some(ObjectType::Blob) {
            return Ok(None);
        }
        let blob = self
            .repo
            .find_blob(entry.id())
            .ctx("ler um arquivo da versão")?;
        Ok(Some(blob.content().to_vec()))
    }

    /// Árvore do commit do HEAD (`None` sem commits).
    pub(crate) fn head_tree_id(&self) -> Result<Option<Oid>> {
        Ok(self.head_commit()?.map(|commit| commit.tree_id()))
    }

    fn side_tree(&self, side: Side) -> Result<Option<Tree<'_>>> {
        match side {
            Side::Tree(id) => Ok(Some(self.repo.find_tree(id).ctx("ler uma árvore")?)),
            Side::Empty | Side::WorkingTree => Ok(None),
        }
    }

    /// Todos os arquivos de uma árvore gravada, por caminho (sem submódulos).
    pub(crate) fn tree_files(&self, tree: Oid) -> Result<BTreeMap<String, TreeFile>> {
        let tree = self.repo.find_tree(tree).ctx("ler uma árvore")?;
        let mut files = BTreeMap::new();
        let mut failure = None;
        tree.walk(TreeWalkMode::PreOrder, |dir, entry| {
            if entry.kind() != Some(ObjectType::Blob) {
                return TreeWalkResult::Ok;
            }
            let mut path = dir.as_bytes().to_vec();
            path.extend_from_slice(entry.name_bytes());
            match path_text(&path) {
                Ok(path) => {
                    files.insert(
                        path,
                        TreeFile {
                            oid: entry.id(),
                            mode: entry.filemode(),
                        },
                    );
                    TreeWalkResult::Ok
                }
                Err(error) => {
                    failure = Some(error);
                    TreeWalkResult::Abort
                }
            }
        })
        .ctx("percorrer uma árvore")?;
        match failure {
            Some(error) => Err(error),
            None => Ok(files),
        }
    }
}

/// Existe e é um arquivo comum (não uma pasta nem um link simbólico).
fn is_regular_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.is_file()),
        // `NotADirectory`: uma pasta do caminho é um arquivo.
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(false)
        }
        Err(error) => Err(Error::io("ler", path, error)),
    }
}

/// O caminho real, com a caixa que está no disco.
fn canonical(path: &Path) -> Result<PathBuf> {
    fs::canonicalize(path).map_err(|e| Error::io("ler", path, e))
}

/// Caminho do git (bytes UTF-8) como texto. Caminhos que não são UTF-8 não aparecem em packs
/// gravados no Windows; se aparecerem, a operação para em vez de adivinhar.
pub(crate) fn path_text(bytes: &[u8]) -> Result<String> {
    std::str::from_utf8(bytes)
        .map(ToOwned::to_owned)
        .map_err(|_| {
            Error::Internal(format!(
                "caminho que não é UTF-8 no repositório: {}",
                String::from_utf8_lossy(bytes)
            ))
        })
}
