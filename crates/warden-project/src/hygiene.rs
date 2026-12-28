//! Inspeção e limpeza dos arquivos que não devem chegar aos jogadores.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use warden_core::{CancellationToken, resolve_inside, retry_on_sharing_error};
use warden_packwiz::hygiene::{
    HygieneReason, PatternCategory, TEMPLATE_SECTIONS, missing_patterns, scan_dir,
};
use warden_packwiz::{PackIndex, appended_lines, ignore_text, read_ignore_file, read_pack};
use warden_packwiz_cli::Packwiz;
use warden_versioning::{Identity, Moment, PackRepo, SafetyReason, Snapshot};

use crate::transaction::PackTransaction;
use crate::{Error, ProjectErrorCode as Code, Result};

/// Item da higiene, pronto para o IPC.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HygieneFinding {
    /// Caminho relativo.
    pub path: String,
    /// Pasta inteira.
    pub is_dir: bool,
    /// Existe no disco.
    pub on_disk: bool,
    /// Está no índice distribuído.
    pub in_index: bool,
    /// Tamanho no disco em bytes (a soma dos arquivos, numa pasta); `0` fora do disco.
    pub bytes: f64,
    /// Por que foi apontado; a interface escreve a frase.
    pub reasons: Vec<HygieneCause>,
}

/// Grupo do padrão do modelo que apontou o item (ARCHITECTURE §6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum HygieneGroup {
    /// Bloco obrigatório (arquivos do próprio Warden).
    Required,
    /// Dados de execução do jogo e do launcher.
    Runtime,
    /// Segredos e arquivos de ferramentas.
    SecretsAndTools,
    /// Dados de servidor e do instalador.
    ServerOnly,
    /// Lixo em qualquer profundidade.
    AnyDepth,
}

impl From<PatternCategory> for HygieneGroup {
    fn from(category: PatternCategory) -> Self {
        match category {
            PatternCategory::Required => Self::Required,
            PatternCategory::Runtime => Self::Runtime,
            PatternCategory::SecretsAndTools => Self::SecretsAndTools,
            PatternCategory::ServerOnly => Self::ServerOnly,
            PatternCategory::AnyDepth => Self::AnyDepth,
        }
    }
}

/// Motivo de um item da higiene, sem texto: a frase fica no catálogo da interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum HygieneCause {
    /// Casa com uma linha do modelo do Warden.
    Pattern {
        /// A linha do modelo.
        pattern: String,
        /// O grupo da linha.
        group: HygieneGroup,
    },
    /// Item na raiz que não é arquivo de controle nem pasta de conteúdo conhecida.
    UnknownRootItem,
    /// Arquivo grande que não é jar.
    LargeFile,
    /// Pasta desconhecida com muitos arquivos.
    CacheLikeFolder {
        /// Quantos arquivos ela tem.
        files: u32,
    },
    /// Link simbólico ou junção.
    Symlink,
}

/// Varre pasta e índice sem alterar o pack.
pub fn scan(root: &Path) -> Result<Vec<HygieneFinding>> {
    findings(root, read_index(root)?.as_ref())
}

/// Índice do pack; `None` quando ele não pode ser lido.
fn read_index(root: &Path) -> Result<Option<PackIndex>> {
    let pack = read_pack(root).map_err(|e| Error::new(Code::InvalidPack, e.to_string()))?;
    Ok(pack.index.ok().map(|index| index.value))
}

/// Converte a varredura do `warden-packwiz` nos itens do IPC, com o tamanho de cada um.
pub(crate) fn findings(root: &Path, index: Option<&PackIndex>) -> Result<Vec<HygieneFinding>> {
    scan_dir(root, index)
        .map_err(|e| Error::new(Code::InvalidPack, e.to_string()))
        .map(|items| {
            items
                .into_iter()
                // A sobra de uma volta interrompida é uma pasta da pessoa com outro nome, que o
                // Warden devolve ao abrir o pack: nunca é oferecida para limpar.
                .filter(|item| {
                    item.path
                        .split('/')
                        .all(|part| warden_versioning::name_before_case_rename(part).is_none())
                })
                .map(|item| HygieneFinding {
                    bytes: if item.on_disk {
                        size_on_disk(&root.join(&item.path))
                    } else {
                        0.0
                    },
                    path: item.path,
                    is_dir: item.is_dir,
                    on_disk: item.on_disk,
                    in_index: item.in_index,
                    reasons: item.reasons.iter().map(cause).collect(),
                })
                .collect()
        })
}

fn cause(reason: &HygieneReason) -> HygieneCause {
    match reason {
        HygieneReason::MatchesPattern { pattern, category } => HygieneCause::Pattern {
            pattern: (*pattern).to_owned(),
            group: (*category).into(),
        },
        HygieneReason::UnknownRootItem => HygieneCause::UnknownRootItem,
        HygieneReason::LargeFile { .. } => HygieneCause::LargeFile,
        HygieneReason::CacheLikeFolder { files } => HygieneCause::CacheLikeFolder {
            files: u32::try_from(*files).unwrap_or(u32::MAX),
        },
        HygieneReason::Symlink => HygieneCause::Symlink,
    }
}

/// Tamanho de um arquivo, ou a soma dos arquivos de uma pasta (sem seguir links).
#[allow(clippy::cast_precision_loss)] // tamanhos de arquivo cabem com folga em f64
fn size_on_disk(path: &Path) -> f64 {
    fn walk(path: &Path) -> u64 {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return 0;
        };
        if meta.is_file() {
            return meta.len();
        }
        if !meta.is_dir() {
            return 0;
        }
        fs::read_dir(path).map_or(0, |entries| {
            entries
                .filter_map(std::result::Result::ok)
                .map(|entry| walk(&entry.path()))
                .sum()
        })
    }
    walk(path) as f64
}

/// Limpa apenas os achados escolhidos, sem perder nada de vez (ADR-0081): o que o ponto de
/// segurança guarda sai do disco pela transação, com `refresh` reversível; o que ele não
/// guarda (o que o `.gitignore` exclui, como mundos e capturas de tela) vai para a Lixeira do
/// sistema. De um atalho (link simbólico ou junção) sai só o próprio atalho, sem Lixeira nem
/// volta pelo Histórico; o conteúdo apontado nunca é tocado. Devolve o que saiu da pasta
/// e os achados que só estavam no índice, corrigido pela limpeza.
///
/// Erros: [`Code::TrashFailed`] quando a Lixeira recusa algum item. Ele fica no disco e o
/// resto da limpeza vale. Repetir a mesma lista é seguro: o que já saiu não conta como erro.
pub async fn fix(
    root: &Path,
    chosen: &[String],
    author: &str,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<Vec<String>> {
    fix_with(root, chosen, author, packwiz, cancel, system_trash).await
}

/// A Lixeira do sistema, no formato de [`fix_with`] e de [`crate::remove::remove_with`].
pub fn system_trash(path: &Path) -> std::result::Result<(), String> {
    #[cfg(windows)]
    if fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()) {
        clear_read_only(path).map_err(|e| format!("arquivo somente leitura: {e}"))?;
    }
    trash::delete(path).map_err(|e| e.to_string())
}

/// Tira o "somente leitura" dos arquivos da pasta, sem seguir atalhos: a Lixeira do Windows
/// recusa a pasta que tem algum, e os objetos do git, no histórico de todo pack, são assim.
#[cfg(any(windows, test))]
fn clear_read_only(folder: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            clear_read_only(&entry.path())?;
        } else if kind.is_file() {
            let mut permissions = entry.metadata()?.permissions();
            if permissions.readonly() {
                // Só o Windows chama: lá isto muda um atributo, e não quem pode gravar.
                #[allow(clippy::permissions_set_readonly_false)]
                permissions.set_readonly(false);
                fs::set_permissions(entry.path(), permissions)?;
            }
        }
    }
    Ok(())
}

/// [`fix`] com a Lixeira de quem chama: `send_to_trash` recebe o caminho absoluto de um arquivo
/// ou de uma pasta inteira e nunca pode apagar de vez.
pub async fn fix_with(
    root: &Path,
    chosen: &[String],
    author: &str,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
    send_to_trash: impl Fn(&Path) -> std::result::Result<(), String> + Send + 'static,
) -> Result<Vec<String>> {
    let index = read_index(root)?;
    let findings = findings(root, index.as_ref())?;
    let links = chosen_links(root, chosen, &findings)?;
    let mut tx = PackTransaction::new(root.to_path_buf());
    let mut files = Vec::new();
    let mut folders = Vec::new();
    let mut only_in_index = BTreeSet::new();
    let mut in_index = false;
    for relative in chosen {
        if links.contains_key(relative) {
            continue;
        }
        let finding = findings.iter().find(|item| &item.path == relative);
        // Só o índice lista o item: não se olha o disco, onde um atalho no caminho levaria ao
        // arquivo de outro lugar.
        if finding.is_some_and(|finding| !finding.on_disk) {
            in_index = true;
            only_in_index.insert(relative.clone());
            continue;
        }
        let path = resolve_inside(root, relative)
            .map_err(|e| Error::new(Code::InvalidInput, e.to_string()))?;
        let Some(finding) = finding else {
            // Já saiu numa tentativa anterior que parou no meio: só falta o índice, se a
            // atualização dele foi o que falhou.
            if is_gone(&path) {
                in_index |= index.as_ref().is_some_and(|index| lists(index, relative));
                continue;
            }
            return Err(Error::new(
                Code::InvalidInput,
                format!("item não encontrado na higiene: {relative}"),
            ));
        };
        in_index |= finding.in_index;
        if finding.is_dir {
            let mut inside = Vec::new();
            collect_files(root, &path, &links, &mut inside)?;
            files.extend_from_slice(&inside);
            folders.push((relative.clone(), inside));
        } else if path.is_file() {
            files.push(relative.clone());
        }
    }
    files.sort();
    files.dedup();

    let repo = PackRepo::open(root).map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    repo.check_writable()
        .map_err(|e| Error::new(Code::ReadOnly, e.to_string()))?;
    let ignore_changed = complete_ignore_files(root, &mut tx)?;
    // Antes do ponto de segurança e do `refresh`: os dois falham com um atalho de pasta que
    // nenhum arquivo de ignorar exclui, e o ponto não teria como guardar o atalho.
    for (relative, path) in &links {
        remove_link(relative, path)?;
    }
    // A lista sai da mesma árvore que o ponto de segurança grava: o que não está nela não
    // volta por ele, seja qual for a regra que o deixou de fora.
    let in_safety_point: BTreeSet<String> = repo
        .files_at(&Snapshot::WorkingTree)
        .map_err(|e| Error::new(Code::Internal, e.to_string()))?
        .into_iter()
        .collect();
    let to_trash = trash_items(&files, &folders, &in_safety_point);
    for path in files.iter().filter(|path| in_safety_point.contains(*path)) {
        tx.delete(path)?;
    }
    // Pasta já vazia: não há conteúdo a guardar nem índice a atualizar.
    if !files.is_empty() || !links.is_empty() || ignore_changed || in_index {
        repo.create_safety_point(
            &SafetyReason::HygieneCleanup,
            &Identity::for_pack(author, None),
            Moment::now_utc(),
        )
        .map_err(|e| Error::new(Code::Internal, e.to_string()))?;
        tx.commit(packwiz, cancel).await?;
    }
    // Só depois da transação: a Lixeira não entra na reversão dela.
    let trashed = if to_trash.is_empty() {
        Ok(())
    } else {
        trash_and_refresh(root, to_trash, packwiz, cancel, send_to_trash).await
    };
    remove_emptied_folders(root, &folders);
    trashed?;
    // Uma pasta que já estava vazia conta como item limpo.
    for (folder, inside) in &folders {
        if inside.is_empty() && !root.join(folder).exists() {
            files.push(folder.clone());
        }
    }
    files.extend(links.into_keys());
    files.extend(only_in_index);
    files.sort();
    Ok(files)
}

/// Arquivos de que o pack precisa: um atalho no lugar de um deles não sai na limpeza, porque o
/// pack deixaria de abrir ou perderia as regras do que não vai para os jogadores.
const REQUIRED_FILES: [&str; 4] = ["pack.toml", "index.toml", ".packwizignore", ".gitignore"];

/// Dos achados escolhidos, os que são atalhos (link simbólico ou junção), com o caminho do
/// próprio atalho no disco. Só a pasta onde ele está precisa ficar dentro do pack: o destino,
/// que pode ser de fora ou nem existir, não é seguido.
fn chosen_links(
    root: &Path,
    chosen: &[String],
    findings: &[HygieneFinding],
) -> Result<BTreeMap<String, PathBuf>> {
    let mut links = BTreeMap::new();
    for finding in findings {
        if !finding.reasons.contains(&HygieneCause::Symlink) || !chosen.contains(&finding.path) {
            continue;
        }
        let path = match finding.path.rsplit_once('/') {
            Some((parent, name)) => resolve_inside(root, parent)
                .map_err(|e| Error::new(Code::InvalidInput, e.to_string()))?
                .join(name),
            None => root.join(&finding.path),
        };
        if is_link(&path) {
            if REQUIRED_FILES.contains(&finding.path.as_str()) {
                return Err(Error::new(
                    Code::InvalidInput,
                    format!("o pack precisa de {}: o atalho não sai", finding.path),
                ));
            }
            links.insert(finding.path.clone(), path);
        }
    }
    Ok(links)
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// Tira do disco só o atalho, nunca o que ele aponta. O destino fica no registro do app, para
/// a pessoa poder refazer o atalho.
fn remove_link(relative: &str, path: &Path) -> Result<()> {
    let target = fs::read_link(path);
    match retry_on_sharing_error(|| unlink(path)) {
        Ok(()) => {
            tracing::info!(atalho = relative, destino = ?target, "atalho removido na limpeza");
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::new(
            Code::Internal,
            format!("o atalho {relative} não pôde ser removido: {e}"),
        )),
    }
}

/// Confere na hora que o caminho ainda é um atalho. As duas remoções recusam uma pasta com
/// conteúdo e não seguem o destino.
fn unlink(path: &Path) -> std::io::Result<()> {
    let kind = fs::symlink_metadata(path)?.file_type();
    if !kind.is_symlink() {
        return Err(std::io::Error::other("deixou de ser um atalho"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt as _;
        // Vale para link de pasta e para junção.
        if kind.is_symlink_dir() {
            return fs::remove_dir(path);
        }
    }
    fs::remove_file(path)
}

/// Nada existe no caminho. Um erro de leitura não conta: o item pode estar lá.
fn is_gone(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

/// O índice lista o caminho ou algo dentro dele.
fn lists(index: &PackIndex, path: &str) -> bool {
    index
        .normalized_entries()
        .iter()
        .any(|entry| entry.file == path || is_inside(&entry.file, path))
}

/// Tira do disco as pastas escolhidas que ficaram sem nenhum arquivo: vazias, elas voltariam na
/// próxima verificação. A que ainda tem arquivo (recusado pela Lixeira ou criado agora) fica
/// como está. Falhar aqui não desfaz a limpeza: nada se perdeu.
fn remove_emptied_folders(root: &Path, folders: &[(String, Vec<String>)]) {
    for (folder, _) in folders {
        let path = root.join(folder);
        if !path.exists() {
            continue;
        }
        let mut left = Vec::new();
        let removed = collect_files(root, &path, &BTreeMap::new(), &mut left)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                if left.is_empty() {
                    remove_empty_tree(&path).map_err(|e| e.to_string())
                } else {
                    Ok(())
                }
            });
        if let Err(error) = removed {
            tracing::warn!(pasta = %folder, erro = %error, "pasta vazia não removida na limpeza");
        }
    }
}

/// Remove uma pasta que só tem pastas vazias. `remove_dir` nunca apaga conteúdo.
fn remove_empty_tree(path: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            remove_empty_tree(&entry.path())?;
        }
    }
    fs::remove_dir(path)
}

/// Manda os itens para a Lixeira e atualiza o índice de novo: no `refresh` da transação eles
/// ainda estavam no disco, e um que o `.packwizignore` não exclui ficaria no índice sem existir.
pub(crate) async fn trash_and_refresh(
    root: &Path,
    items: Vec<String>,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
    send_to_trash: impl Fn(&Path) -> std::result::Result<(), String> + Send + 'static,
) -> Result<()> {
    let mut removed = items.iter().cloned().collect::<BTreeSet<_>>();
    let refused = send_all_to_trash(root, items, send_to_trash).await;
    let refreshed = PackTransaction::new(root.to_path_buf())
        .commit(packwiz, cancel)
        .await;
    // As notas vão depois do índice, numa gravação à parte: os arquivos já saíram, e uma falha
    // nelas não pode deixar o índice listando o que não existe mais.
    if let Ok(refusals) = &refused {
        // O que a Lixeira recusou continua no pack, com a nota. A chave é o próprio caminho.
        for refusal in refusals {
            removed.remove(&refusal.path);
        }
        if let Err(error) = forget_notes(root, &removed).await {
            tracing::warn!(erro = %error, "notas do que foi para a Lixeira não apagadas");
        }
    }
    if let Some(error) = trash_error(&refused?) {
        if let Err(refresh) = refreshed {
            tracing::warn!(erro = %refresh, "índice não atualizado depois da Lixeira");
        }
        return Err(error);
    }
    refreshed.map(|_| ())
}

/// Apaga as entradas das notas do que saiu do pack. O arquivo das notas não entra no índice.
async fn forget_notes(root: &Path, removed: &BTreeSet<String>) -> Result<()> {
    let mut tx = PackTransaction::new(root.to_path_buf());
    crate::annotations::follow(root, &mut tx, &[], removed, &[])?;
    tx.commit_without_refresh().await.map(drop)
}

/// O que vai para a Lixeira: cada pasta escolhida que o ponto de segurança não guarda em nada
/// vai inteira, para voltar inteira; do resto, só os arquivos que ele não guarda.
fn trash_items(
    files: &[String],
    folders: &[(String, Vec<String>)],
    in_safety_point: &BTreeSet<String>,
) -> Vec<String> {
    let whole: Vec<&String> = folders
        .iter()
        .filter(|(_, inside)| {
            !inside.is_empty() && !inside.iter().any(|file| in_safety_point.contains(file))
        })
        .map(|(folder, _)| folder)
        .collect();
    let loose = files.iter().filter(|file| !in_safety_point.contains(*file));
    let items: BTreeSet<&String> = whole
        .iter()
        .copied()
        .chain(loose)
        .filter(|item| !whole.iter().any(|folder| is_inside(item, folder)))
        .collect();
    items.into_iter().cloned().collect()
}

fn is_inside(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Item que a Lixeira recusou e o motivo técnico.
struct TrashRefusal {
    path: String,
    reason: String,
}

/// Manda cada item para a Lixeira e devolve os recusados. Uma recusa não para os outros.
async fn send_all_to_trash(
    root: &Path,
    items: Vec<String>,
    send_to_trash: impl Fn(&Path) -> std::result::Result<(), String> + Send + 'static,
) -> Result<Vec<TrashRefusal>> {
    let mut targets = Vec::with_capacity(items.len());
    for item in items {
        let absolute = resolve_inside(root, &item)
            .map_err(|e| Error::new(Code::InvalidInput, e.to_string()))?;
        targets.push((item, absolute));
    }
    tokio::task::spawn_blocking(move || {
        targets
            .into_iter()
            .filter_map(|(path, absolute)| {
                let reason = match send_to_trash(&absolute) {
                    Err(reason) => reason,
                    // A Lixeira disse que levou: confere no disco.
                    Ok(()) if fs::symlink_metadata(&absolute).is_ok() => {
                        "continua no disco".to_owned()
                    }
                    Ok(()) => return None,
                };
                Some(TrashRefusal { path, reason })
            })
            .collect()
    })
    .await
    .map_err(|e| Error::new(Code::Internal, e.to_string()))
}

/// Erro das recusas da Lixeira; `None` sem recusa.
fn trash_error(refused: &[TrashRefusal]) -> Option<Error> {
    let first = refused.first()?;
    let detail: Vec<String> = refused
        .iter()
        .map(|item| format!("{}: {}", item.path, item.reason))
        .collect();
    Some(Error::new(Code::TrashFailed, detail.join("; ")).param("path", &first.path))
}

/// Planeja completar o `.packwizignore` e o `.gitignore` com os padrões do modelo que faltam.
/// Devolve se há algo a gravar.
fn complete_ignore_files(root: &Path, tx: &mut PackTransaction) -> Result<bool> {
    let mut changed = false;
    for name in [".packwizignore", ".gitignore"] {
        let original = read_ignore_file(&root.join(name))
            .map_err(|e| Error::new(Code::Internal, e.to_string()))?
            .unwrap_or_default();
        let patterns: Vec<&str> = TEMPLATE_SECTIONS
            .iter()
            .flat_map(|section| section.patterns.iter().copied())
            .filter(|pattern| {
                name != ".gitignore"
                    || !warden_packwiz::hygiene::GIT_TRACKED_PATTERNS.contains(pattern)
            })
            .collect();
        if let Some(bytes) = complete_ignore_file(name, &original, &patterns) {
            tx.write(name, bytes)?;
            changed = true;
        }
    }
    Ok(changed)
}

/// Acrescenta no fim os padrões que faltam, sem mexer nos bytes que já estavam lá: o arquivo
/// pode ter vindo de um editor que não grava em UTF-8. `None` quando não há o que gravar.
///
/// Em UTF-16 fica como está: o git já não lia as regras dele, e linhas em ASCII no fim só
/// estragariam o texto.
fn complete_ignore_file(name: &str, original: &[u8], patterns: &[&str]) -> Option<Vec<u8>> {
    let Ok(text) = ignore_text(name, original) else {
        tracing::warn!(
            arquivo = name,
            "arquivo de ignorar em UTF-16 não foi completado"
        );
        return None;
    };
    let missing = missing_patterns(&text, patterns);
    if missing.is_empty() {
        return None;
    }
    let mut bytes = original.to_vec();
    bytes.extend_from_slice(appended_lines(&text, &missing, "\n").as_bytes());
    Some(bytes)
}

/// Junta os arquivos de uma pasta, com o caminho relativo ao pack. Os atalhos de `leaving`
/// saem à parte e não contam; qualquer outro recusa a limpeza.
fn collect_files(
    root: &Path,
    path: &Path,
    leaving: &BTreeMap<String, PathBuf>,
    out: &mut Vec<String>,
) -> Result<()> {
    for entry in fs::read_dir(path).map_err(|e| Error::new(Code::Internal, e.to_string()))? {
        let entry = entry.map_err(|e| Error::new(Code::Internal, e.to_string()))?;
        let kind = entry
            .file_type()
            .map_err(|e| Error::new(Code::Internal, e.to_string()))?;
        let entry_path = entry.path();
        let relative = entry_path
            .strip_prefix(root)
            .map_err(|e| Error::new(Code::Internal, e.to_string()))?
            .to_string_lossy()
            .replace('\\', "/");
        if kind.is_symlink() {
            if leaving.contains_key(&relative) {
                continue;
            }
            return Err(Error::new(
                Code::InvalidInput,
                format!("limpeza de link simbólico exige remoção manual: {relative}"),
            ));
        }
        if kind.is_dir() {
            collect_files(root, &entry_path, leaving, out)?;
        } else if kind.is_file() {
            out.push(relative);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn pack(dir: &Path) {
        fs::write(
            dir.join("pack.toml"),
            warden_packwiz::PackManifest::new("Teste", "1.20.1").to_toml_string(),
        )
        .unwrap();
        fs::write(
            dir.join("index.toml"),
            PackIndex::default().to_toml_string(),
        )
        .unwrap();
    }

    /// A pasta que uma troca de caixa interrompida deixou com o nome provisório não é lixo: o
    /// "Limpar" não a oferece, nem o que está dentro dela.
    #[test]
    fn a_pasta_com_o_nome_provisorio_de_uma_volta_nao_e_oferecida_para_limpar() {
        let temp = tempfile::tempdir().unwrap();
        pack(temp.path());
        let leftover = temp.path().join(".warden-case-1-0.config.warden-tmp");
        fs::create_dir_all(&leftover).unwrap();
        fs::write(leftover.join("minhas.toml"), b"a = 1\n").unwrap();

        let found = scan(temp.path()).unwrap();

        assert!(
            found
                .iter()
                .all(|item| !item.path.contains(".warden-case-")),
            "{found:?}"
        );
    }

    #[test]
    fn itens_trazem_tamanho_e_motivo_estruturado() {
        let temp = tempfile::tempdir().unwrap();
        pack(temp.path());
        fs::create_dir_all(temp.path().join("config")).unwrap();
        fs::write(temp.path().join("config/x.toml.bak"), b"1234").unwrap();
        fs::create_dir_all(temp.path().join("logs")).unwrap();
        fs::write(temp.path().join("logs/latest.log"), b"abc").unwrap();
        fs::write(temp.path().join("logs/debug.log"), b"de").unwrap();
        let found = scan(temp.path()).unwrap();

        let bak = found
            .iter()
            .find(|i| i.path == "config/x.toml.bak")
            .unwrap();
        assert!((bak.bytes - 4.0).abs() < f64::EPSILON);
        assert!(bak.reasons.contains(&HygieneCause::Pattern {
            pattern: "*.bak".into(),
            group: HygieneGroup::AnyDepth,
        }));

        let logs = found.iter().find(|i| i.path.starts_with("logs")).unwrap();
        assert!(logs.is_dir);
        // A pasta soma os arquivos de dentro.
        assert!((logs.bytes - 5.0).abs() < f64::EPSILON);
        assert!(logs.reasons.iter().any(|reason| matches!(
            reason,
            HygieneCause::Pattern {
                group: HygieneGroup::Runtime,
                ..
            }
        )));

        // O formato que chega à interface.
        let json = serde_json::to_value(bak).unwrap();
        assert_eq!(json["reasons"][0]["kind"], "pattern");
        assert_eq!(json["reasons"][0]["group"], "anyDepth");
        assert_eq!(json["bytes"], 4.0);
    }

    #[test]
    fn completar_arquivo_de_ignorar_so_acrescenta_no_fim() {
        let complete = |original: &[u8]| complete_ignore_file(".gitignore", original, &["*.bak"]);
        assert_eq!(complete(b"").as_deref(), Some(&b"*.bak\n"[..]));
        // Windows-1252, sem quebra de linha no fim.
        assert_eq!(
            complete(b"# configura\xe7\xe3o\r\n/notas/").as_deref(),
            Some(&b"# configura\xe7\xe3o\r\n/notas/\n*.bak\n"[..])
        );
        assert_eq!(complete(b"*.bak\r\n"), None);
        assert_eq!(complete(b"\xff\xfe/\0"), None);
        assert_eq!(complete(b"\xfe\xff\0/"), None);
    }

    #[test]
    fn cada_motivo_da_varredura_vira_uma_causa() {
        assert_eq!(
            cause(&HygieneReason::UnknownRootItem),
            HygieneCause::UnknownRootItem
        );
        assert_eq!(
            cause(&HygieneReason::LargeFile { bytes: 10 }),
            HygieneCause::LargeFile
        );
        assert_eq!(
            cause(&HygieneReason::CacheLikeFolder { files: 812 }),
            HygieneCause::CacheLikeFolder { files: 812 }
        );
        assert_eq!(cause(&HygieneReason::Symlink), HygieneCause::Symlink);
        for (category, group) in [
            (PatternCategory::Required, HygieneGroup::Required),
            (PatternCategory::Runtime, HygieneGroup::Runtime),
            (
                PatternCategory::SecretsAndTools,
                HygieneGroup::SecretsAndTools,
            ),
            (PatternCategory::ServerOnly, HygieneGroup::ServerOnly),
            (PatternCategory::AnyDepth, HygieneGroup::AnyDepth),
        ] {
            assert_eq!(HygieneGroup::from(category), group);
        }
        assert!(size_on_disk(Path::new("nao/existe")).abs() < f64::EPSILON);
    }

    #[test]
    fn a_lixeira_do_windows_recebe_a_pasta_sem_arquivo_somente_leitura() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("pack");
        PackRepo::init(
            &repo,
            warden_versioning::InitialPoint::Created,
            &Identity::for_pack("Autor", None),
            Moment::now_utc(),
        )
        .unwrap();
        let read_only = |folder: &Path| -> usize {
            let mut pending = vec![folder.to_path_buf()];
            let mut count = 0;
            while let Some(folder) = pending.pop() {
                for entry in fs::read_dir(folder).unwrap() {
                    let entry = entry.unwrap();
                    if entry.file_type().unwrap().is_dir() {
                        pending.push(entry.path());
                    } else if entry.metadata().unwrap().permissions().readonly() {
                        count += 1;
                    }
                }
            }
            count
        };
        assert_ne!(
            read_only(&repo),
            0,
            "o git grava os objetos somente leitura"
        );
        clear_read_only(&repo).unwrap();
        assert_eq!(read_only(&repo), 0);
        assert!(PackRepo::open(&repo).is_ok());
    }
}
