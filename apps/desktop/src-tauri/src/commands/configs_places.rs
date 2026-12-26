//! Comandos da seção Configs com as três origens juntas (SPEC T12; ADR-0067): o pack, a
//! instância de teste e as configs pessoais.
//!
//! - `config_overview`: a lista juntada, com o grupo de cada arquivo (No pack, Só no teste, Só
//!   neste computador) e quantas chaves o teste tem diferentes do pack. Inclui as pessoais que só
//!   têm a cópia guardada e as que só a lista do pack mostraria (ADR-0171).
//! - `config_personal_in_pack`: só as configs pessoais que ainda estão no pack, para o aviso da
//!   migração, sem montar a lista.
//! - `config_compare`: as diferenças de um arquivo, chave a chave, e os dois textos.
//! - `config_bring`: "Trazer para o pack" (o arquivo do teste inteiro, ou só chaves), pela
//!   `PackTransaction`.
//! - `config_bring_many`: o mesmo para vários arquivos inteiros, numa transação só.
//! - `config_revert`: "Voltar ao do pack" na instância de teste.
//! - `config_take_out`: "Tirar do pack" (ADR-0172). O arquivo sai do pack e continua no teste.
//! - `config_kept_in_versions`: quais configs do pack voltam pelo Histórico, para a confirmação
//!   de "Tirar do pack" quando não há instância de teste.
//! - `config_mark_personal` e `config_unmark_personal`: "Marcar como pessoal" e "Deixar de ser
//!   pessoal". Marcar uma config que está no pack tira do pack (a interface confirma antes); o que
//!   não teria volta é recusado. Desmarcar o que só a lista do pack mostra o devolve ao pack.
//! - `config_keep_personal_out`: a migração do ADR-0067, quando o pack ainda leva o
//!   `options.txt` (ou outra pessoal): guarda a cópia neste computador e tira do pack.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, State};
use warden_core::{CancellationToken, PackId, atomic_write, resolve_inside};
use warden_instance::{InstanceDirs, Manifest, PERSONAL_FILES_DIR, PersonalConfigs};
use warden_packwiz_cli::Packwiz;
use warden_project::config_places::{
    ConfigComparison, ConfigOverview, ConfigPlace, PlacedConfig, bring_bytes, bring_files,
    check_can_be_personal, compare_places, is_pack_only, keep_in_test, overview, paths_in_pack,
    personal_in_pack, revert_bytes,
};
use warden_project::configs::{ConfigSaved, hash_bytes};
use warden_project::hygiene::system_trash;
use warden_project::remove::{commit_and_trash, kept_in_versions};
use warden_project::transaction::PackTransaction;
use warden_versioning::PackRepo;

use crate::commands::inventory::{notify_changed, pack_root, packwiz};
use crate::error::AppError;
use crate::events::PackArea;
use crate::operations::OperationKind;
use crate::state::AppState;

/// Trazer uma config (ou chaves) do teste para o pack.
pub(crate) const CONFIG_BRING: OperationKind = OperationKind::new("configs.bring");

/// Tirar configs pessoais do pack (marcar como pessoal, migração do `options.txt`).
pub(crate) const CONFIG_PERSONAL: OperationKind = OperationKind::new("configs.personal");

fn domain(error: warden_project::Error) -> AppError {
    AppError::from_domain(&error)
}

fn instance(error: warden_instance::Error) -> AppError {
    AppError::from_domain(&error)
}

fn joined<T>(result: Result<T, tauri::Error>) -> Result<T, AppError> {
    result.map_err(|error| AppError::internal(error.to_string()))
}

/// A pasta do jogo da instância de teste.
fn game_dir(state: &AppState, pack_id: PackId) -> PathBuf {
    state.paths.instance_dir(pack_id).join("minecraft")
}

/// As configs pessoais do pack.
pub(crate) fn personal_of(state: &AppState, pack_id: PackId) -> Result<PersonalConfigs, AppError> {
    PersonalConfigs::load(&state.paths.personal_dir(pack_id)).map_err(instance)
}

/// Os caminhos pessoais do pack (vazio se não der para ler: o teste segue como antes).
pub(crate) fn personal_paths(state: &AppState, pack_id: PackId) -> BTreeSet<String> {
    match personal_of(state, pack_id) {
        Ok(personal) => personal.paths(),
        Err(error) => {
            tracing::warn!(code = %error.code, "configs pessoais ilegíveis; nenhuma vale");
            BTreeSet::new()
        }
    }
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, AppError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(AppError::internal(format!("ler a config: {error}"))),
    }
}

/// A lista juntada da seção Configs.
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_overview(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<ConfigOverview, AppError> {
    places_overview(&state, pack_id).await
}

/// O [`config_overview`], sem o Tauri.
async fn places_overview(state: &AppState, pack_id: PackId) -> Result<ConfigOverview, AppError> {
    let _lock = state.locks.read(pack_id).await;
    let root = pack_root(state, pack_id)?;
    let game = game_dir(state, pack_id);
    let personal = personal_of(state, pack_id)?;
    let copies = state.paths.personal_dir(pack_id).join(PERSONAL_FILES_DIR);
    joined(
        tauri::async_runtime::spawn_blocking(move || {
            let mut list = overview(&root, &game, &personal.paths()).map_err(domain)?;
            add_unlisted_personal(&mut list, &personal, &copies, &root, &game);
            Ok(list)
        })
        .await,
    )?
}

/// Põe na lista as configs pessoais que as listas das duas pastas não mostram (ADR-0171): as que só
/// têm a cópia guardada (`copies`), marcadas antes do primeiro teste ou com a instância recriada, e
/// as que só a lista do pack mostraria ([`is_pack_only`]), com ou sem a cópia na instância. Sem isso,
/// elas sumiriam da tela, sem jeito de desfazer. Uma que não se lê fica de fora, sem derrubar a
/// lista.
fn add_unlisted_personal(
    list: &mut ConfigOverview,
    personal: &PersonalConfigs,
    copies: &Path,
    root: &Path,
    game: &Path,
) {
    for path in personal.paths() {
        if list.files.iter().any(|file| file.path == path) || root.join(&path).is_file() {
            continue;
        }
        let test_file = game.join(&path);
        let in_test = test_file.is_file();
        let read = if in_test {
            read_optional(&test_file)
        } else {
            personal.stored(&path).map_err(instance)
        };
        let bytes = match read {
            Ok(Some(bytes)) => bytes,
            Ok(None) => continue,
            Err(error) => {
                tracing::warn!(code = %error.code, path, "config pessoal ilegível; fora da lista");
                continue;
            }
        };
        let pack_only = is_pack_only(root, &path);
        // Está no teste e a lista dele a mostraria: a lista foi cortada antes dela.
        if in_test && !pack_only {
            continue;
        }
        let shown_file = if in_test {
            test_file
        } else {
            copies.join(&path)
        };
        list.files.push(PlacedConfig {
            place: ConfigPlace::Personal,
            in_pack: false,
            in_test,
            size: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            modified_at_ms: modified_ms(&shown_file),
            binary: bytes.contains(&0),
            differs: false,
            differences: 0,
            by_key: true,
            bringable: false,
            removable: false,
            pack_only,
            path,
        });
    }
    list.files
        .sort_by_cached_key(|file| file.path.to_lowercase());
}

/// A última alteração, em milissegundos Unix. `None` se o sistema não diz.
fn modified_ms(path: &Path) -> Option<f64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let elapsed = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    #[allow(clippy::cast_precision_loss)] // milissegundos Unix cabem folgados em f64
    Some(elapsed.as_millis() as f64)
}

/// As configs pessoais que ainda estão no pack (o aviso ao abrir o pack, ADR-0067). O mesmo que
/// o `personalInPack` da lista juntada, sem ler as outras configs.
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_personal_in_pack(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Vec<String>, AppError> {
    let _lock = state.locks.read(pack_id).await;
    let root = pack_root(&state, pack_id)?;
    let personal = personal_of(&state, pack_id)?.paths();
    joined(tauri::async_runtime::spawn_blocking(move || personal_in_pack(&root, &personal)).await)
}

/// As diferenças de `path` entre o teste e o pack.
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_compare(
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
) -> Result<ConfigComparison, AppError> {
    let _lock = state.locks.read(pack_id).await;
    let root = pack_root(&state, pack_id)?;
    let game = game_dir(&state, pack_id);
    joined(tauri::async_runtime::spawn_blocking(move || compare_places(&root, &game, &path)).await)?
        .map_err(domain)
}

/// "Trazer para o pack": grava no pack o arquivo do teste inteiro (`keys` = `None`) ou só o
/// valor dessas chaves.
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_bring(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
    keys: Option<Vec<String>>,
) -> Result<ConfigSaved, AppError> {
    let cli = packwiz(&state)?;
    let handle = state.operations.start(CONFIG_BRING, Some(pack_id), false);
    let result = async {
        let _lock = state.locks.write_for(pack_id, &handle).await;
        let root = pack_root(&state, pack_id)?;
        let game = game_dir(&state, pack_id);
        if personal_of(&state, pack_id)?.contains(&path) {
            return Err(AppError::internal(format!(
                "{path} é uma config pessoal e não vai para o pack"
            )));
        }
        let (normalized, bytes) =
            bring_bytes(&root, &game, &path, keys.as_deref()).map_err(domain)?;
        let current = read_optional(&root.join(&normalized))?;
        let saved = ConfigSaved {
            hash: hash_bytes(&bytes),
            size: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            changed: current.as_deref() != Some(bytes.as_slice()),
        };
        if saved.changed {
            let mut transaction = PackTransaction::new(root);
            transaction.write(&normalized, bytes).map_err(domain)?;
            transaction
                .commit(&cli, handle.token())
                .await
                .map_err(domain)?;
        }
        Ok(saved)
    }
    .await;
    let result = handle.finish(result);
    if matches!(&result, Ok(saved) if saved.changed) {
        notify_changed(&app, pack_id, vec![PackArea::Configs]);
    }
    result
}

/// Uma config pessoal nunca vai para o pack nem sai dele por estas ações (ADR-0067). A interface
/// não as oferece; aqui é a garantia.
fn refuse_personal(personal: &PersonalConfigs, paths: &[String]) -> Result<(), AppError> {
    let personal = personal.paths();
    match paths
        .iter()
        .find(|path| personal.contains(&path.replace('\\', "/")))
    {
        Some(path) => Err(AppError::internal(format!("{path} é uma config pessoal"))),
        None => Ok(()),
    }
}

/// "Trazer para o pack" para vários arquivos (uma pasta ou o grupo "Só no teste"): uma transação
/// e uma atualização do índice. Se um falha, nada muda. Devolve quantos foram pedidos, sem
/// repetição.
///
/// Sem operação em Tarefas: a tela já espera a resposta e mostra um aviso só (ADR-0172).
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_bring_many(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
) -> Result<u32, AppError> {
    let brought = bring_many_impl(&state, &packwiz(&state)?, pack_id, paths).await?;
    notify_changed(&app, pack_id, vec![PackArea::Configs]);
    Ok(brought)
}

/// O [`config_bring_many`], sem o Tauri.
pub(crate) async fn bring_many_impl(
    state: &AppState,
    cli: &Packwiz,
    pack_id: PackId,
    paths: Vec<String>,
) -> Result<u32, AppError> {
    let _lock = state.locks.write(pack_id).await;
    let root = pack_root(state, pack_id)?;
    let game = game_dir(state, pack_id);
    refuse_personal(&personal_of(state, pack_id)?, &paths)?;
    let count = u32::try_from(paths.iter().collect::<BTreeSet<_>>().len()).unwrap_or(u32::MAX);
    let pack = root.clone();
    let writes = joined(
        tauri::async_runtime::spawn_blocking(move || bring_files(&pack, &game, &paths)).await,
    )?
    .map_err(domain)?;
    if !writes.is_empty() {
        let mut transaction = PackTransaction::new(root);
        for (path, bytes) in writes {
            transaction.write(&path, bytes).map_err(domain)?;
        }
        transaction
            .commit(cli, &CancellationToken::new())
            .await
            .map_err(domain)?;
    }
    Ok(count)
}

/// Das configs do pack em `paths`, as que voltam pelo Histórico como estão agora: alguma versão
/// salva guarda o mesmo conteúdo. Sem conseguir ler as versões, nenhuma.
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_kept_in_versions(
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
) -> Result<Vec<String>, AppError> {
    kept_in_versions_impl(&state, pack_id, paths).await
}

/// O [`config_kept_in_versions`], sem o Tauri.
pub(crate) async fn kept_in_versions_impl(
    state: &AppState,
    pack_id: PackId,
    paths: Vec<String>,
) -> Result<Vec<String>, AppError> {
    let _lock = state.locks.read(pack_id).await;
    let root = pack_root(state, pack_id)?;
    joined(
        tauri::async_runtime::spawn_blocking(move || {
            let paths = paths_in_pack(&root, &paths).map_err(domain)?;
            let kept = PackRepo::open(&root)
                .and_then(|repo| repo.kept_in_versions(&paths))
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "versões salvas ilegíveis: nenhuma config conta como guardada");
                    BTreeSet::new()
                });
            Ok(kept.into_iter().collect())
        })
        .await,
    )?
}

/// "Tirar do pack": os arquivos saem do pack (os jogadores deixam de receber) numa transação só
/// e continuam na instância de teste, como "Só no teste". O que a instância já tem fica como
/// está; o que falta é copiado do pack antes. Devolve quantos saíram.
///
/// `delete_without_test`: a pessoa confirmou que, sem instância de teste, o arquivo é apagado. Só
/// vale se a instância continua não existindo; sem a confirmação, ela é criada para guardar a
/// cópia.
///
/// Sem operação em Tarefas, pelo mesmo motivo de [`config_bring_many`].
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_take_out(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
    delete_without_test: bool,
) -> Result<u32, AppError> {
    let cli = packwiz(&state)?;
    let removed = take_out_impl(&state, &cli, pack_id, paths, delete_without_test).await?;
    if removed > 0 {
        notify_changed(&app, pack_id, vec![PackArea::Configs]);
    }
    Ok(removed)
}

/// O [`config_take_out`], sem o Tauri.
pub(crate) async fn take_out_impl(
    state: &AppState,
    cli: &Packwiz,
    pack_id: PackId,
    paths: Vec<String>,
    delete_without_test: bool,
) -> Result<u32, AppError> {
    let _lock = state.locks.write(pack_id).await;
    let root = pack_root(state, pack_id)?;
    refuse_personal(&personal_of(state, pack_id)?, &paths)?;
    let dirs = InstanceDirs::for_pack(&state.paths, pack_id);
    let (pack, instance_dirs) = (root.clone(), dirs.clone());
    let (paths, manifest) = joined(
        tauri::async_runtime::spawn_blocking(move || {
            let paths = paths_in_pack(&pack, &paths).map_err(domain)?;
            if !delete_without_test || instance_dirs.game_dir.is_dir() {
                keep_in_test(&pack, &instance_dirs.game_dir, &paths).map_err(domain)?;
            }
            let manifest = forget_in_manifest(&instance_dirs, &paths)?;
            Ok::<_, AppError>((paths, manifest))
        })
        .await,
    )??;
    let cancel = CancellationToken::new();
    let removed = delete_from_pack(&root, &paths, BTreeSet::new(), cli, &cancel, system_trash).await;
    restore_if_failed(&dirs, manifest, removed)
}

/// Devolve `removed`, o resultado de [`delete_from_pack`]. Se os arquivos não saíram, o manifesto
/// da instância volta a ser o `manifest` de antes de [`forget_in_manifest`].
fn restore_if_failed(
    dirs: &InstanceDirs,
    manifest: Option<Manifest>,
    removed: Result<u32, AppError>,
) -> Result<u32, AppError> {
    if removed.is_err()
        && let Some(manifest) = manifest
        && let Err(error) = manifest.save_if_changed(&dirs.state_dir)
    {
        // O pior caso: a próxima cópia do pack trata esses arquivos como desconhecidos e
        // pergunta antes de substituir um que esteja diferente.
        tracing::warn!(%error, "manifesto da instância não voltou depois da falha");
    }
    removed
}

/// Tira `paths` do manifesto da instância, antes de os arquivos saírem do pack: o que está nele
/// e não está mais no pack é apagado da instância no próximo teste. Devolve o manifesto de antes,
/// se mudou.
fn forget_in_manifest(dirs: &InstanceDirs, paths: &[String]) -> Result<Option<Manifest>, AppError> {
    let Some(before) = Manifest::load_existing(&dirs.state_dir).map_err(instance)? else {
        return Ok(None);
    };
    let mut after = before.clone();
    for path in paths {
        after.files.remove(path);
    }
    let changed = after.save_if_changed(&dirs.state_dir).map_err(instance)?;
    Ok(changed.then_some(before))
}

/// Se o pack ainda entrega `path`: tem o arquivo, ou o item de onde o manifesto da instância diz
/// que ele veio (um `.pw.toml`, por exemplo, tem outro nome).
fn still_in_pack(root: &Path, dirs: &InstanceDirs, path: &str) -> Result<bool, AppError> {
    // Sem conseguir olhar, vale que está: esquecer o que é do pack o deixaria sem atualização.
    let there = |file: PathBuf| file.try_exists().unwrap_or(true);
    if there(root.join(path)) {
        return Ok(true);
    }
    let manifest = Manifest::load(&dirs.state_dir).map_err(instance)?;
    let Some(entry) = manifest.files.get(path) else {
        return Ok(false);
    };
    // O caminho do item é relativo à pasta do índice, que quase sempre é a raiz do pack.
    let index = warden_packwiz::read_manifest(root)
        .map(|pack| pack.value.index.file)
        .unwrap_or_default();
    let index_dir = Path::new(&index).parent().unwrap_or(Path::new(""));
    Ok(there(root.join(index_dir).join(&entry.index_path)))
}

/// Tira `paths` do pack, com a atualização do índice: os de `to_trash` vão para a Lixeira de quem
/// chama, os outros são apagados numa transação só. Devolve quantos.
async fn delete_from_pack(
    root: &Path,
    paths: &[String],
    to_trash: BTreeSet<String>,
    cli: &Packwiz,
    cancel: &CancellationToken,
    send_to_trash: impl Fn(&Path) -> Result<(), String> + Send + 'static,
) -> Result<u32, AppError> {
    if paths.is_empty() {
        return Ok(0);
    }
    let mut transaction = PackTransaction::new(root.to_path_buf());
    for path in paths.iter().filter(|path| !to_trash.contains(*path)) {
        transaction.delete(path).map_err(domain)?;
    }
    commit_and_trash(root, transaction, to_trash, cli, cancel, send_to_trash)
        .await
        .map_err(domain)?;
    Ok(u32::try_from(paths.len()).unwrap_or(u32::MAX))
}

/// "Voltar ao do pack": grava na instância de teste o arquivo do pack inteiro (`keys` =
/// `None`) ou só o valor dessas chaves.
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_revert(
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
    keys: Option<Vec<String>>,
) -> Result<ConfigSaved, AppError> {
    let _lock = state.locks.read(pack_id).await;
    let root = pack_root(&state, pack_id)?;
    let game = game_dir(&state, pack_id);
    joined(
        tauri::async_runtime::spawn_blocking(move || {
            let (normalized, bytes) =
                revert_bytes(&root, &game, &path, keys.as_deref()).map_err(domain)?;
            let target = game.join(&normalized);
            let current = read_optional(&target)?;
            let changed = current.as_deref() != Some(bytes.as_slice());
            if changed {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|error| AppError::internal(error.to_string()))?;
                }
                atomic_write(&target, &bytes).map_err(|error| AppError::from_domain(&error))?;
            }
            Ok(ConfigSaved {
                hash: hash_bytes(&bytes),
                size: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
                changed,
            })
        })
        .await,
    )?
}

/// Guarda a cópia pessoal de cada caminho (a da instância; sem ela, a do pack, se ainda não
/// há cópia guardada) e tira do pack os que estão nele, numa transação só. Os que saem deixam de
/// constar no manifesto da instância: se deixarem de ser pessoais antes do próximo teste, ele não
/// os apaga (ADR-0172).
///
/// O arquivo do pack que é diferente da cópia guardada e que nenhuma versão salva guarda como está
/// vai para a Lixeira, com a trava de escrita na mão (ADR-0078, item 7). Se ela o recusa, ele fica
/// no pack.
async fn take_out_of_pack(
    state: &AppState,
    pack_id: PackId,
    personal: &PersonalConfigs,
    paths: &[String],
    cli: &Packwiz,
    handle: &crate::operations::OperationHandle,
    send_to_trash: impl Fn(&Path) -> Result<(), String> + Send + 'static,
) -> Result<u32, AppError> {
    let root = pack_root(state, pack_id)?;
    let dirs = InstanceDirs::for_pack(&state.paths, pack_id);
    let mut leaving = Vec::new();
    let mut only_in_pack = Vec::new();
    for path in paths {
        let in_test = read_optional(&dirs.game_dir.join(path))?;
        let in_pack = read_optional(&root.join(path))?;
        if let Some(bytes) = in_test {
            personal.store_from(&dirs, path, &bytes).map_err(instance)?;
        } else if let Some(bytes) = &in_pack
            && personal.stored(path).map_err(instance)?.is_none()
        {
            personal.store(path, bytes).map_err(instance)?;
        }
        if in_pack.is_some() {
            leaving.push(path.clone());
            if personal.stored(path).map_err(instance)? != in_pack {
                only_in_pack.push(path.clone());
            }
        }
    }
    if leaving.is_empty() {
        return Ok(0);
    }
    let to_trash = if only_in_pack.is_empty() {
        BTreeSet::new()
    } else {
        let kept = kept_in_versions(&root, &only_in_pack);
        only_in_pack.retain(|path| !kept.contains(path));
        only_in_pack.into_iter().collect()
    };
    let manifest = forget_in_manifest(&dirs, &leaving)?;
    let cancel = handle.token();
    let removed = delete_from_pack(&root, &leaving, to_trash, cli, cancel, send_to_trash).await;
    restore_if_failed(&dirs, manifest, removed)
}

/// "Marcar como pessoal": `path` passa a ficar só neste computador. Se estava no pack, sai
/// dele (com a cópia guardada antes). O que sumiria da lista, sem volta, é recusado (ADR-0171).
/// Devolve quantos arquivos saíram do pack (0 ou 1).
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_mark_personal(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
) -> Result<u32, AppError> {
    let handle = state
        .operations
        .start(CONFIG_PERSONAL, Some(pack_id), false);
    let result = mark_personal_impl(&state, pack_id, &path, &handle, system_trash).await;
    let result = handle.finish(result);
    // Também no erro: quando a Lixeira recusa um arquivo, os outros já saíram.
    if !matches!(result, Ok(0)) {
        notify_changed(&app, pack_id, vec![PackArea::Configs]);
    }
    result
}

/// O [`config_mark_personal`], sem o Tauri.
async fn mark_personal_impl(
    state: &AppState,
    pack_id: PackId,
    path: &str,
    handle: &crate::operations::OperationHandle,
    send_to_trash: impl Fn(&Path) -> Result<(), String> + Send + 'static,
) -> Result<u32, AppError> {
    let _lock = state.locks.write_for(pack_id, handle).await;
    check_can_be_personal(&pack_root(state, pack_id)?, path).map_err(domain)?;
    let mut personal = personal_of(state, pack_id)?;
    personal.mark(path).map_err(instance)?;
    let normalized: Vec<String> = personal
        .paths()
        .into_iter()
        .filter(|known| known == &path.replace('\\', "/"))
        .collect();
    let cli = packwiz(state)?;
    take_out_of_pack(
        state,
        pack_id,
        &personal,
        &normalized,
        &cli,
        handle,
        send_to_trash,
    )
    .await
}

/// "Deixar de ser pessoal": `path` volta a ser uma config comum (fica na instância de teste;
/// para ir aos jogadores, "Trazer para o pack"). A cópia guardada é apagada; se era o único
/// exemplar, vai antes para a instância (ADR-0171). O que só a lista do pack mostra volta para o
/// pack: na instância, ele sumiria da tela.
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_unmark_personal(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
) -> Result<bool, AppError> {
    let unmarked = unmark_personal_impl(&state, pack_id, &path).await?;
    if unmarked.back_in_pack {
        notify_changed(&app, pack_id, vec![PackArea::Configs]);
    }
    Ok(unmarked.was_personal)
}

/// O que "Deixar de ser pessoal" fez.
struct Unmarked {
    /// O caminho era pessoal.
    was_personal: bool,
    /// O arquivo voltou para o pack.
    back_in_pack: bool,
}

/// O [`config_unmark_personal`], sem o Tauri. Com a trava de escrita: o `personal.json` é lido,
/// mudado e regravado inteiro, "Manter no pack" pede vários caminhos ao mesmo tempo, e o arquivo
/// pode voltar para o pack (com o `packwiz refresh`, sem rede).
async fn unmark_personal_impl(
    state: &AppState,
    pack_id: PackId,
    path: &str,
) -> Result<Unmarked, AppError> {
    let _lock = state.locks.write(pack_id).await;
    let mut personal = personal_of(state, pack_id)?;
    let slashed = path.replace('\\', "/");
    let known = slashed.trim_start_matches("./");
    let mut back_in_pack = false;
    if personal.contains(known) {
        let root = pack_root(state, pack_id)?;
        let dirs = InstanceDirs::for_pack(&state.paths, pack_id);
        if is_pack_only(&root, known) {
            back_in_pack = give_back_to_pack(state, &personal, &root, &dirs, known).await?;
        } else {
            rescue_only_copy(&personal, &root, &dirs.game_dir, known)?;
        }
        // Quem marcou numa versão anterior ainda tem o caminho no manifesto, e o próximo teste
        // apagaria o arquivo. Se o `unmark` falhar, o manifesto não precisa voltar: enquanto o
        // arquivo é pessoal, a próxima cópia do pack o esqueceria do mesmo jeito.
        if !still_in_pack(&root, &dirs, known)? {
            forget_in_manifest(&dirs, &[known.to_owned()])?;
        }
    }
    Ok(Unmarked {
        was_personal: personal.unmark(path).map_err(instance)?,
        back_in_pack,
    })
}

/// Devolve `path` ao pack, com o conteúdo mais novo, antes de a cópia guardada ser apagada. O que já
/// está no pack fica como está. Devolve se o pack mudou.
async fn give_back_to_pack(
    state: &AppState,
    personal: &PersonalConfigs,
    root: &Path,
    dirs: &InstanceDirs,
    path: &str,
) -> Result<bool, AppError> {
    if read_optional(&root.join(path))?.is_some() {
        return Ok(false);
    }
    if dirs.game_dir.is_dir() {
        // Quem sabe qual das duas cópias é a mais nova é a sincronização, a mesma do começo de todo
        // teste: depois dela, a guardada e a da instância são iguais.
        personal.sync(dirs).map_err(instance)?;
    }
    let newest = match personal.stored(path).map_err(instance)? {
        Some(bytes) => Some(bytes),
        None => read_optional(&dirs.game_dir.join(path))?,
    };
    let Some(bytes) = newest else {
        return Ok(false);
    };
    let mut transaction = PackTransaction::new(root.to_path_buf());
    transaction.write(path, bytes).map_err(domain)?;
    transaction
        .commit(&packwiz(state)?, &CancellationToken::new())
        .await
        .map_err(domain)?;
    Ok(true)
}

/// Antes de a cópia guardada ser apagada: se ela é o único exemplar de `path` (o arquivo não está
/// no pack nem na instância), põe o arquivo na instância, onde ele vira "Só no teste" (ADR-0171).
fn rescue_only_copy(
    personal: &PersonalConfigs,
    root: &Path,
    game: &Path,
    path: &str,
) -> Result<(), AppError> {
    let Some(copy) = personal.stored(path).map_err(instance)? else {
        return Ok(());
    };
    let inside =
        |place: &Path| resolve_inside(place, path).map_err(|error| AppError::from_domain(&error));
    let target = inside(game)?;
    if read_optional(&inside(root)?)?.is_some() || read_optional(&target)?.is_some() {
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| AppError::internal(format!("criar a pasta da config: {error}")))?;
    }
    atomic_write(&target, &copy).map_err(|error| AppError::from_domain(&error))
}

/// Migração do ADR-0067: as configs pessoais que o pack ainda leva (`options.txt`) saem dele,
/// com a cópia guardada neste computador. Só depois de a pessoa ver o aviso e confirmar.
/// Devolve quantos arquivos saíram do pack.
#[tauri::command]
#[specta::specta]
pub(crate) async fn config_keep_personal_out(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
) -> Result<u32, AppError> {
    let handle = state
        .operations
        .start(CONFIG_PERSONAL, Some(pack_id), false);
    let result = async {
        let _lock = state.locks.write_for(pack_id, &handle).await;
        let personal = personal_of(&state, pack_id)?;
        let wanted: Vec<String> = paths
            .into_iter()
            .filter(|path| personal.contains(path))
            .collect();
        let cli = packwiz(&state)?;
        take_out_of_pack(
            &state,
            pack_id,
            &personal,
            &wanted,
            &cli,
            &handle,
            system_trash,
        )
        .await
    }
    .await;
    let result = handle.finish(result);
    // Também no erro: quando a Lixeira recusa um arquivo, os outros já saíram.
    if !matches!(result, Ok(0)) {
        notify_changed(&app, pack_id, vec![PackArea::Configs]);
    }
    result
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use warden_instance::{
        DownloadCache, MaterializeOptions, OptionalSelection, Outcome, Sources, capture_after_exit,
        take_baseline,
    };
    use warden_project::ProjectErrorCode;
    use warden_versioning::{Identity, InitialPoint, Moment, SaveVersion};

    use super::*;
    use crate::commands::capture::discard_impl;
    use crate::commands::inventory::tests::{packwiz_binary, registered_pack, test_packwiz};
    use crate::error::ErrorCode;
    use crate::state::tests::test_state;

    /// "Deixar de ser pessoal": se o caminho era pessoal.
    async fn unmark_personal(
        state: &AppState,
        pack_id: PackId,
        path: &str,
    ) -> Result<bool, AppError> {
        let unmarked = unmark_personal_impl(state, pack_id, path).await?;
        Ok(unmarked.was_personal)
    }

    /// Lixeira de mentira: move o arquivo para `trash`. Nenhum teste usa a do sistema.
    fn fake_trash(trash: &Path) -> impl Fn(&Path) -> Result<(), String> + Send + 'static {
        fs::create_dir_all(trash).unwrap();
        let trash = trash.to_path_buf();
        move |path| {
            let name = path.file_name().ok_or("sem nome")?;
            fs::rename(path, trash.join(name)).map_err(|error| error.to_string())
        }
    }

    /// Para quando nada pode ir para a Lixeira.
    #[allow(clippy::unnecessary_wraps)] // o formato da Lixeira
    fn unused_trash(path: &Path) -> Result<(), String> {
        panic!("foi para a Lixeira: {}", path.display());
    }

    async fn refresh(root: &Path, cli: &Packwiz) {
        PackTransaction::new(root.to_path_buf())
            .commit(cli, &CancellationToken::new())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn migracao_guarda_a_copia_e_tira_o_options_do_pack() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = registered_pack(&state, dir.path(), &cli, 0).await;
        fs::write(root.join("options.txt"), "renderDistance:8\n").unwrap();
        refresh(&root, &cli).await;
        assert!(
            fs::read_to_string(root.join("index.toml"))
                .unwrap()
                .contains("options.txt")
        );
        let game = game_dir(&state, id);
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("options.txt"), "renderDistance:16\n").unwrap();

        let personal = personal_of(&state, id).unwrap();
        let handle = state.operations.start(CONFIG_PERSONAL, Some(id), false);
        let trash = dir.path().join("lixeira");
        let removed = take_out_of_pack(
            &state,
            id,
            &personal,
            &["options.txt".to_owned()],
            &cli,
            &handle,
            fake_trash(&trash),
        )
        .await
        .unwrap();
        handle.finish::<()>(Ok(())).unwrap();
        assert_eq!(removed, 1);
        assert!(!root.join("options.txt").exists());
        assert!(trash.join("options.txt").exists());
        assert!(
            !fs::read_to_string(root.join("index.toml"))
                .unwrap()
                .contains("options.txt")
        );
        // A cópia guardada é a do teste (a mais nova), não a do pack.
        assert_eq!(
            personal.stored("options.txt").unwrap().as_deref(),
            Some(&b"renderDistance:16\n"[..])
        );
        // E a instância ficou registrada como igual a ela: uma cópia guardada depois volta.
        personal
            .store("options.txt", b"renderDistance:24\n")
            .unwrap();
        personal
            .sync(&InstanceDirs::for_pack(&state.paths, id))
            .unwrap();
        assert_eq!(
            fs::read_to_string(game.join("options.txt")).unwrap(),
            "renderDistance:24\n"
        );
    }

    #[tokio::test]
    async fn sem_instancia_a_copia_guardada_e_a_do_pack() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = registered_pack(&state, dir.path(), &cli, 0).await;
        fs::write(root.join("options.txt"), "lang:pt_br\n").unwrap();
        refresh(&root, &cli).await;
        let personal = personal_of(&state, id).unwrap();
        let handle = state.operations.start(CONFIG_PERSONAL, Some(id), false);
        take_out_of_pack(
            &state,
            id,
            &personal,
            &["options.txt".to_owned()],
            &cli,
            &handle,
            unused_trash,
        )
        .await
        .unwrap();
        handle.finish::<()>(Ok(())).unwrap();
        assert_eq!(
            personal.stored("options.txt").unwrap().as_deref(),
            Some(&b"lang:pt_br\n"[..])
        );
        assert!(!root.join("options.txt").exists());
    }

    /// "Manter no pack" com duas configs pessoais chama o comando uma vez para cada, ao mesmo
    /// tempo. As duas escolhas moram no mesmo `personal.json`: a gravação é exclusiva.
    #[tokio::test]
    async fn ui_configs_18_deixar_de_ser_pessoal_grava_sozinho() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = Arc::new(test_state(dir.path()));
        let cli = test_packwiz(&state, binary);
        let (id, _root) = registered_pack(&state, dir.path(), &cli, 0).await;
        let reading = state.locks.read(id).await;
        let tasks = ["options.txt", "optionsof.txt"].map(|path| {
            let state = Arc::clone(&state);
            tokio::spawn(async move { unmark_personal(&state, id, path).await })
        });
        // Um runtime de uma thread só: cada volta roda as tarefas até onde elas conseguem ir.
        for _ in 0..4 {
            tokio::task::yield_now().await;
        }
        assert!(
            tasks.iter().all(|task| !task.is_finished()),
            "gravou o personal.json junto com quem lê o pack"
        );
        drop(reading);
        for task in tasks {
            assert!(task.await.unwrap().unwrap());
        }
        let paths = personal_of(&state, id).unwrap().paths();
        assert!(!paths.contains("options.txt") && !paths.contains("optionsof.txt"));
    }

    const FOO: &str = "config/foo.toml";

    /// Um pack nunca testado com `config/foo.toml` já marcado como pessoal.
    async fn untested_with_personal(
        state: &AppState,
        dir: &Path,
        cli: &Packwiz,
    ) -> (PackId, PathBuf) {
        let (id, root) = registered_pack(state, dir, cli, 0).await;
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join(FOO), "a = 1\n").unwrap();
        fs::write(root.join("config/zeta.toml"), "z = 1\n").unwrap();
        refresh(&root, cli).await;
        let mut personal = personal_of(state, id).unwrap();
        personal.mark(FOO).unwrap();
        let handle = state.operations.start(CONFIG_PERSONAL, Some(id), false);
        let paths = [FOO.to_owned()];
        take_out_of_pack(state, id, &personal, &paths, cli, &handle, unused_trash)
            .await
            .unwrap();
        handle.finish::<()>(Ok(())).unwrap();
        assert!(!root.join(FOO).exists());
        (id, root)
    }

    #[tokio::test]
    async fn app_configs_versoes_7_a_pessoal_guardada_aparece_e_desmarcar_nao_a_apaga() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = untested_with_personal(&state, dir.path(), &cli).await;

        let list = places_overview(&state, id).await.unwrap();
        assert!(!list.test_available);
        let paths: Vec<&str> = list.files.iter().map(|file| file.path.as_str()).collect();
        // Em ordem de caminho, e só as que têm cópia guardada (nenhum padrão tem).
        assert_eq!(paths, [FOO, "config/zeta.toml"]);
        let foo = &list.files[0];
        assert_eq!(foo.place, ConfigPlace::Personal);
        assert!(!foo.in_pack && !foo.in_test && !foo.bringable && !foo.differs);
        assert_eq!(foo.size, 6);
        assert!(foo.modified_at_ms.is_some());

        assert!(unmark_personal(&state, id, FOO).await.unwrap());
        // Era o único exemplar: fica no teste local, e não volta sozinho para os jogadores.
        assert_eq!(
            fs::read_to_string(game_dir(&state, id).join(FOO)).unwrap(),
            "a = 1\n"
        );
        assert!(!root.join(FOO).exists());
        assert_eq!(personal_of(&state, id).unwrap().stored(FOO).unwrap(), None);
        let list = places_overview(&state, id).await.unwrap();
        assert!(list.test_available);
        assert_eq!(list.files[0].path, FOO);
        assert_eq!(list.files[0].place, ConfigPlace::Test);
        assert!(list.files[0].bringable);
    }

    #[tokio::test]
    async fn app_configs_versoes_7_se_a_copia_nao_volta_continua_pessoal() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, _root) = untested_with_personal(&state, dir.path(), &cli).await;
        // Um arquivo no lugar da pasta `config/` do teste: a cópia não tem como ser gravada.
        let game = game_dir(&state, id);
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("config"), "").unwrap();

        unmark_personal(&state, id, FOO).await.unwrap_err();
        let personal = personal_of(&state, id).unwrap();
        assert!(personal.contains(FOO));
        assert_eq!(
            personal.stored(FOO).unwrap().as_deref(),
            Some(&b"a = 1\n"[..])
        );
    }

    #[tokio::test]
    async fn desmarcar_um_padrao_sem_copia_nao_cria_a_instancia() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, _root) = registered_pack(&state, dir.path(), &cli, 0).await;
        assert!(unmark_personal(&state, id, "options.txt").await.unwrap());
        assert!(!game_dir(&state, id).exists());
    }

    const BAR: &str = "config/sub/bar.toml";

    /// Um pack com `config/foo.toml` e `config/sub/bar.toml` no índice.
    async fn pack_with_configs(state: &AppState, dir: &Path, cli: &Packwiz) -> (PackId, PathBuf) {
        let (id, root) = registered_pack(state, dir, cli, 0).await;
        fs::create_dir_all(root.join("config/sub")).unwrap();
        fs::write(root.join(FOO), "a = 1\n").unwrap();
        fs::write(root.join(BAR), "b = 1\n").unwrap();
        refresh(&root, cli).await;
        (id, root)
    }

    /// Copia o pack para a instância, como o Testar.
    async fn copy_to_test(state: &AppState, id: PackId, root: &Path) {
        let config = warden_http::HttpConfig::for_version("teste");
        let sources = Sources {
            http: warden_http::HttpClient::new(config).unwrap(),
            curseforge: None,
            cache: Arc::new(
                DownloadCache::open(&state.paths.cache_dir().join("downloads")).unwrap(),
            ),
        };
        let options = MaterializeOptions {
            optionals: OptionalSelection::Saved,
            personal: personal_paths(state, id),
            ..MaterializeOptions::default()
        };
        let outcome = warden_instance::materialize(
            &sources,
            root,
            &InstanceDirs::for_pack(&state.paths, id),
            &options,
            &warden_core::NoProgress,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert!(matches!(outcome, Outcome::Done(_)), "{outcome:?}");
    }

    fn index(root: &Path) -> String {
        fs::read_to_string(root.join("index.toml")).unwrap()
    }

    fn owned(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|path| (*path).to_owned()).collect()
    }

    /// O arquivo sai do pack e do índice, a cópia do teste fica como está e o próximo teste não a
    /// apaga (o manifesto da instância o tinha como instalado pelo Warden).
    #[tokio::test]
    async fn dono_2612_8_tirar_do_pack_deixa_a_copia_do_teste_e_ela_sobrevive_ao_proximo_teste() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        let in_test = game_dir(&state, id).join(FOO);
        assert_eq!(fs::read_to_string(&in_test).unwrap(), "a = 1\n");

        let removed = take_out_impl(&state, &cli, id, owned(&[FOO]), false)
            .await
            .unwrap();
        assert_eq!(removed, 1);
        assert!(!root.join(FOO).exists());
        assert!(!index(&root).contains(FOO) && index(&root).contains(BAR));
        let list = places_overview(&state, id).await.unwrap();
        let foo = list.files.iter().find(|file| file.path == FOO).unwrap();
        assert_eq!(foo.place, ConfigPlace::Test);
        assert!(foo.bringable && !foo.in_pack && foo.in_test);

        copy_to_test(&state, id, &root).await;
        assert_eq!(
            fs::read_to_string(&in_test).unwrap(),
            "a = 1\n",
            "o próximo teste apagou a config"
        );
    }

    /// Uma pasta: o que o teste não tem é copiado antes; o que ele tem de diferente fica.
    #[tokio::test]
    async fn dono_2612_8_tirar_uma_pasta_copia_para_o_teste_o_que_falta() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        let game = game_dir(&state, id);
        fs::create_dir_all(game.join("config")).unwrap();
        fs::write(game.join(FOO), "a = 9\n").unwrap();

        // `true` só apaga de vez quando não há instância: aqui há.
        let removed = take_out_impl(&state, &cli, id, owned(&[FOO, BAR, FOO]), true)
            .await
            .unwrap();
        assert_eq!(removed, 2);
        assert!(!root.join("config/foo.toml").exists() && !root.join(BAR).exists());
        assert!(!index(&root).contains("config/"));
        assert_eq!(fs::read_to_string(game.join(FOO)).unwrap(), "a = 9\n");
        assert_eq!(fs::read_to_string(game.join(BAR)).unwrap(), "b = 1\n");
    }

    #[tokio::test]
    async fn dono_2612_8_sem_instancia_so_apaga_com_a_confirmacao() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        let game = game_dir(&state, id);

        assert_eq!(
            take_out_impl(&state, &cli, id, owned(&[FOO]), true)
                .await
                .unwrap(),
            1
        );
        assert!(!root.join(FOO).exists());
        assert!(!game.exists());

        // Sem a confirmação (a instância sumiu com a pergunta aberta), a cópia fica no teste.
        take_out_impl(&state, &cli, id, owned(&[BAR]), false)
            .await
            .unwrap();
        assert!(!root.join(BAR).exists());
        assert_eq!(fs::read_to_string(game.join(BAR)).unwrap(), "b = 1\n");
    }

    /// A lista só mostra do teste as pastas de configs. O que o pack tem fora delas sumiria da tela
    /// ao sair: não sai por aqui, com ou sem teste local.
    #[tokio::test]
    async fn dono_2612_8_o_que_sumiria_da_lista_nao_sai_do_pack() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        let outside = ["servers.dat", "openloader/data/a.json"];
        fs::create_dir_all(root.join("openloader/data")).unwrap();
        for path in outside {
            fs::write(root.join(path), "{}").unwrap();
        }
        refresh(&root, &cli).await;
        let before = index(&root);
        for tested in [false, true] {
            if tested {
                copy_to_test(&state, id, &root).await;
            }
            for path in outside {
                let result = take_out_impl(&state, &cli, id, owned(&[FOO, path]), !tested).await;
                let list = places_overview(&state, id).await.unwrap();
                assert!(
                    list.files.iter().any(|file| file.path == path),
                    "{path} sumiu da lista"
                );
                let refused = ErrorCode::Project(ProjectErrorCode::InvalidInput);
                assert_eq!(result.unwrap_err().code, refused, "{path}");
                assert!(root.join(path).exists() && root.join(FOO).exists());
                assert_eq!(index(&root), before);
            }
        }
    }

    #[tokio::test]
    async fn dono_2612_8_se_um_arquivo_falha_nada_sai_do_pack() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        let dirs = InstanceDirs::for_pack(&state.paths, id);
        let before = (index(&root), Manifest::load(&dirs.state_dir).unwrap());
        let unchanged = || {
            assert!(root.join(FOO).exists() && root.join(BAR).exists());
            let now = (index(&root), Manifest::load(&dirs.state_dir).unwrap());
            assert_eq!(now, before);
        };

        // Uma config pessoal entre os pedidos.
        let mut personal = personal_of(&state, id).unwrap();
        personal.mark(BAR).unwrap();
        take_out_impl(&state, &cli, id, owned(&[FOO, BAR]), false)
            .await
            .unwrap_err();
        unchanged();
        personal.unmark(BAR).unwrap();

        // A cópia de um deles não tem como ser gravada no teste.
        fs::remove_dir_all(dirs.game_dir.join("config/sub")).unwrap();
        fs::write(dirs.game_dir.join("config/sub"), "").unwrap();
        let error = take_out_impl(&state, &cli, id, owned(&[FOO, BAR]), false)
            .await
            .unwrap_err();
        assert_eq!(error.params["path"], BAR);
        unchanged();
        fs::remove_file(dirs.game_dir.join("config/sub")).unwrap();

        // O packwiz não roda: a transação volta atrás, e o manifesto também.
        let broken = test_packwiz(&state, dir.path().join("nao-existe"));
        take_out_impl(&state, &broken, id, owned(&[FOO, BAR]), false)
            .await
            .unwrap_err();
        unchanged();
    }

    #[tokio::test]
    async fn dono_2612_8_trazer_varios_grava_todos_ou_nenhum() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = registered_pack(&state, dir.path(), &cli, 0).await;
        let game = game_dir(&state, id);
        fs::create_dir_all(game.join("config/sub")).unwrap();
        fs::write(game.join(FOO), "a = 1\n").unwrap();
        fs::write(game.join(BAR), [1, 0, 2]).unwrap();
        fs::write(game.join("options.txt"), "fov:90\n").unwrap();

        for wrong in ["options.txt", "config/nada.toml"] {
            bring_many_impl(&state, &cli, id, owned(&[FOO, wrong]))
                .await
                .unwrap_err();
            assert!(!root.join(FOO).exists(), "{wrong}");
        }
        let brought = bring_many_impl(&state, &cli, id, owned(&[FOO, BAR]))
            .await
            .unwrap();
        assert_eq!(brought, 2);
        assert_eq!(fs::read_to_string(root.join(FOO)).unwrap(), "a = 1\n");
        assert_eq!(fs::read(root.join(BAR)).unwrap(), [1, 0, 2]);
        assert!(index(&root).contains(FOO) && index(&root).contains(BAR));
        // De novo, já iguais: nada a gravar.
        assert_eq!(
            bring_many_impl(&state, &cli, id, owned(&[FOO, BAR]))
                .await
                .unwrap(),
            2
        );
    }

    #[tokio::test]
    async fn dono_2612_8_so_a_config_que_uma_versao_guarda_volta_pelo_historico() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        let both = || kept_in_versions_impl(&state, id, owned(&[FOO, BAR]));
        // Sem repositório.
        assert!(both().await.unwrap().is_empty());

        let identity = Identity::for_pack("Autor", None);
        let when = Moment::now_utc();
        let repo = PackRepo::init(&root, InitialPoint::Created, &identity, when).unwrap();
        fs::write(root.join(BAR), "b = 2\n").unwrap();
        repo.save_version(&SaveVersion {
            version: "1.0.0",
            tag_message: "## 1.0.0\n",
            identity: &identity,
            when,
            mark_final: false,
        })
        .unwrap();
        fs::write(root.join(BAR), "b = 3\n").unwrap();
        assert_eq!(both().await.unwrap(), [FOO]);
    }

    /// "Marcar como pessoal" sem a conferência do caminho, como nas versões até a 1.1.3, num pack que
    /// já tem o índice em dia.
    async fn mark_personal(
        state: &AppState,
        cli: &Packwiz,
        id: PackId,
        path: &str,
    ) -> Result<u32, AppError> {
        let mut personal = personal_of(state, id)?;
        personal.mark(path).unwrap();
        let handle = state.operations.start(CONFIG_PERSONAL, Some(id), false);
        let paths = owned(&[path]);
        let result =
            take_out_of_pack(state, id, &personal, &paths, cli, &handle, unused_trash).await;
        handle.finish(result)
    }

    fn manifest(state: &AppState, id: PackId) -> Manifest {
        Manifest::load(&InstanceDirs::for_pack(&state.paths, id).state_dir).unwrap()
    }

    /// Marcar e desmarcar sem um teste no meio: o arquivo já não está no pack nem na cópia
    /// guardada, e a da instância é o último exemplar.
    #[tokio::test]
    async fn lib113b_pessoal_1_marcar_e_desmarcar_sem_teste_no_meio_nao_apaga_o_arquivo() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        assert!(manifest(&state, id).files.contains_key(FOO));

        assert_eq!(mark_personal(&state, &cli, id, FOO).await.unwrap(), 1);
        assert!(!root.join(FOO).exists());
        assert!(!manifest(&state, id).files.contains_key(FOO));
        assert!(unmark_personal(&state, id, FOO).await.unwrap());
        assert_eq!(personal_of(&state, id).unwrap().stored(FOO).unwrap(), None);

        copy_to_test(&state, id, &root).await;
        assert_eq!(
            fs::read_to_string(game_dir(&state, id).join(FOO)).ok(),
            Some("a = 1\n".to_owned()),
            "o próximo teste apagou o último exemplar da config"
        );
        // O que continua no pack continua no manifesto.
        assert!(manifest(&state, id).files.contains_key(BAR));
    }

    /// Quem marcou numa versão anterior, que não tirava o caminho do manifesto, e ainda não testou.
    #[tokio::test]
    async fn lib113b_pessoal_1_desmarcar_o_que_uma_versao_anterior_marcou_nao_apaga_o_arquivo() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        let before = manifest(&state, id);
        mark_personal(&state, &cli, id, FOO).await.unwrap();
        let dirs = InstanceDirs::for_pack(&state.paths, id);
        before.save_if_changed(&dirs.state_dir).unwrap();
        assert!(manifest(&state, id).files.contains_key(FOO));

        assert!(unmark_personal(&state, id, FOO).await.unwrap());
        copy_to_test(&state, id, &root).await;
        assert_eq!(
            fs::read_to_string(dirs.game_dir.join(FOO)).ok(),
            Some("a = 1\n".to_owned()),
            "o próximo teste apagou o último exemplar da config"
        );
    }

    #[tokio::test]
    async fn lib113b_pessoal_1_marcar_e_testar_deixa_o_arquivo_e_ele_segue_pessoal() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        mark_personal(&state, &cli, id, FOO).await.unwrap();

        copy_to_test(&state, id, &root).await;
        let in_test = game_dir(&state, id).join(FOO);
        assert_eq!(fs::read_to_string(&in_test).unwrap(), "a = 1\n");
        let personal = personal_of(&state, id).unwrap();
        assert!(personal.contains(FOO));
        assert_eq!(
            personal.stored(FOO).unwrap().as_deref(),
            Some(&b"a = 1\n"[..])
        );

        // E desmarcar depois desse teste também não o perde.
        unmark_personal(&state, id, FOO).await.unwrap();
        copy_to_test(&state, id, &root).await;
        assert_eq!(fs::read_to_string(&in_test).unwrap(), "a = 1\n");
    }

    #[tokio::test]
    async fn lib113b_pessoal_1_se_nao_sai_do_pack_o_manifesto_volta() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        let before = (index(&root), manifest(&state, id));

        let broken = test_packwiz(&state, dir.path().join("nao-existe"));
        mark_personal(&state, &broken, id, FOO).await.unwrap_err();
        assert!(root.join(FOO).exists());
        assert_eq!((index(&root), manifest(&state, id)), before);
    }

    /// "Manter no pack": o que o pack ainda leva, como arquivo dele ou por um `.pw.toml`, não sai do
    /// manifesto ao desmarcar.
    #[tokio::test]
    async fn lib113b_pessoal_1_desmarcar_o_que_esta_no_pack_nao_mexe_no_manifesto() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        let mark_and_unmark = async || {
            personal_of(&state, id).unwrap().mark(FOO).unwrap();
            assert!(unmark_personal(&state, id, FOO).await.unwrap());
        };

        let before = manifest(&state, id);
        mark_and_unmark().await;
        assert_eq!(manifest(&state, id), before);

        let mut by_metafile = before;
        let entry = by_metafile.files.get_mut(FOO).unwrap();
        entry.index_path = "config/foo.pw.toml".to_owned();
        let dirs = InstanceDirs::for_pack(&state.paths, id);
        by_metafile.save_if_changed(&dirs.state_dir).unwrap();
        fs::rename(root.join(FOO), root.join("config/foo.pw.toml")).unwrap();
        mark_and_unmark().await;
        assert_eq!(manifest(&state, id), by_metafile);

        // O índice numa subpasta: o caminho do item é relativo a ela.
        let pack_toml = fs::read_to_string(root.join("pack.toml")).unwrap();
        let moved = pack_toml.replace("\"index.toml\"", "\"config/index.toml\"");
        assert_ne!(moved, pack_toml);
        fs::write(root.join("pack.toml"), moved).unwrap();
        by_metafile.files.get_mut(FOO).unwrap().index_path = "foo.pw.toml".to_owned();
        by_metafile.save_if_changed(&dirs.state_dir).unwrap();
        mark_and_unmark().await;
        assert_eq!(manifest(&state, id), by_metafile);
    }

    const SERVERS: &str = "servers.dat";

    /// Um pack com `servers.dat` (que só a lista do pack mostra) e uma config.
    async fn pack_with_servers(state: &AppState, dir: &Path, cli: &Packwiz) -> (PackId, PathBuf) {
        let (id, root) = registered_pack(state, dir, cli, 0).await;
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join(FOO), "a = 1\n").unwrap();
        fs::write(root.join(SERVERS), b"\0servidores 1").unwrap();
        refresh(&root, cli).await;
        (id, root)
    }

    fn servers_of(list: &ConfigOverview) -> &PlacedConfig {
        list.files
            .iter()
            .find(|file| file.path == SERVERS)
            .expect("servers.dat sumiu da lista")
    }

    /// Fora do pack, a lista não teria onde mostrar o arquivo: o comando recusa antes de mudar
    /// qualquer coisa.
    #[tokio::test]
    async fn pa_29_marcar_o_que_sumiria_da_lista_e_recusado() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_servers(&state, dir.path(), &cli).await;
        let mark = async |path: &str| {
            let handle = state.operations.start(CONFIG_PERSONAL, Some(id), false);
            let result = mark_personal_impl(&state, id, path, &handle, unused_trash).await;
            handle.finish(result)
        };
        let before = index(&root);

        let refused = ErrorCode::Project(ProjectErrorCode::InvalidInput);
        for path in [SERVERS, "pack.toml"] {
            assert_eq!(mark(path).await.unwrap_err().code, refused, "{path}");
            assert!(root.join(path).exists());
            assert!(!personal_of(&state, id).unwrap().contains(path));
        }
        assert_eq!(index(&root), before);

        // Uma config continua podendo.
        assert_eq!(mark(FOO).await.unwrap(), 1);
        assert!(!root.join(FOO).exists());
    }

    /// Quem marcou numa versão anterior: a lista mostra o arquivo, com ou sem a cópia no teste, e
    /// desmarcar o devolve ao pack.
    #[tokio::test]
    async fn pa_29_o_que_ja_foi_marcado_aparece_e_desmarcar_devolve_ao_pack() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        for tested in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let state = test_state(dir.path());
            let cli = test_packwiz(&state, binary.clone());
            let (id, root) = pack_with_servers(&state, dir.path(), &cli).await;
            if tested {
                copy_to_test(&state, id, &root).await;
            }
            mark_personal(&state, &cli, id, SERVERS).await.unwrap();
            assert!(!root.join(SERVERS).exists() && !index(&root).contains(SERVERS));

            let list = places_overview(&state, id).await.unwrap();
            let servers = servers_of(&list);
            assert_eq!(servers.place, ConfigPlace::Personal);
            assert!(servers.pack_only && servers.binary && !servers.in_pack);
            assert_eq!(servers.in_test, tested);
            assert!(servers.modified_at_ms.is_some());

            assert!(unmark_personal(&state, id, SERVERS).await.unwrap());
            assert_eq!(fs::read(root.join(SERVERS)).unwrap(), b"\0servidores 1");
            assert!(index(&root).contains(SERVERS));
            let personal = personal_of(&state, id).unwrap();
            assert!(!personal.contains(SERVERS));
            assert_eq!(personal.stored(SERVERS).unwrap(), None);
            // O teste local não nasce por causa disso.
            assert_eq!(game_dir(&state, id).exists(), tested);
            let list = places_overview(&state, id).await.unwrap();
            assert_eq!(servers_of(&list).place, ConfigPlace::Pack);
        }
    }

    /// Volta o conteúdo mais novo, pela mesma regra do teste: o da instância se ela mudou desde a
    /// última vez que os dois ficaram iguais; senão, a cópia guardada.
    #[tokio::test]
    async fn pa_29_volta_ao_pack_o_conteudo_mais_novo() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        for from_test in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let state = test_state(dir.path());
            let cli = test_packwiz(&state, binary.clone());
            let (id, root) = pack_with_servers(&state, dir.path(), &cli).await;
            copy_to_test(&state, id, &root).await;
            mark_personal(&state, &cli, id, SERVERS).await.unwrap();
            let newest = b"\0servidores 2";
            if from_test {
                fs::write(game_dir(&state, id).join(SERVERS), newest).unwrap();
            } else {
                let personal = personal_of(&state, id).unwrap();
                personal.store(SERVERS, newest).unwrap();
            }
            unmark_personal(&state, id, SERVERS).await.unwrap();
            let back = fs::read(root.join(SERVERS)).ok();
            assert_eq!(back.as_deref(), Some(&newest[..]), "{from_test}");
        }
    }

    /// "Manter no pack": o arquivo já está lá, e o do pack fica.
    #[tokio::test]
    async fn pa_29_desmarcar_com_o_arquivo_no_pack_nao_muda_o_pack() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_servers(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        mark_personal(&state, &cli, id, SERVERS).await.unwrap();
        fs::write(root.join(SERVERS), b"\0do pack").unwrap();
        refresh(&root, &cli).await;
        let before = index(&root);

        let list = places_overview(&state, id).await.unwrap();
        assert!(servers_of(&list).in_pack && servers_of(&list).pack_only);
        assert!(unmark_personal(&state, id, SERVERS).await.unwrap());
        assert_eq!(fs::read(root.join(SERVERS)).unwrap(), b"\0do pack");
        assert_eq!(index(&root), before);
        assert_eq!(
            personal_of(&state, id).unwrap().stored(SERVERS).unwrap(),
            None
        );
    }

    /// A gravação no pack falha: o arquivo não volta para ele, continua pessoal e a cópia fica.
    #[tokio::test]
    async fn pa_29_se_nao_volta_ao_pack_continua_pessoal() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_servers(&state, dir.path(), &cli).await;
        mark_personal(&state, &cli, id, SERVERS).await.unwrap();
        // O índice que não se lê faz o refresh falhar.
        fs::write(root.join("index.toml"), "[[quebrado").unwrap();

        unmark_personal(&state, id, SERVERS).await.unwrap_err();
        assert!(!root.join(SERVERS).exists());
        let personal = personal_of(&state, id).unwrap();
        assert!(personal.contains(SERVERS));
        assert!(personal.stored(SERVERS).unwrap().is_some());
    }

    const OPTIONS: &str = "options.txt";
    const OTHER: &str = "optionsof.txt";

    /// Um pack com o `options.txt` e o `optionsof.txt` do autor, e outros conteúdos no teste local.
    async fn pack_with_options(state: &AppState, dir: &Path, cli: &Packwiz) -> (PackId, PathBuf) {
        let (id, root) = registered_pack(state, dir, cli, 0).await;
        let game = game_dir(state, id);
        fs::create_dir_all(&game).unwrap();
        for path in [OPTIONS, OTHER] {
            fs::write(root.join(path), "do:autor\n").unwrap();
            fs::write(game.join(path), "do:teste\n").unwrap();
        }
        refresh(&root, cli).await;
        (id, root)
    }

    /// "Tirar do pack e guardar aqui" para os dois arquivos.
    async fn keep_out(
        state: &AppState,
        cli: &Packwiz,
        id: PackId,
        send_to_trash: impl Fn(&Path) -> Result<(), String> + Send + 'static,
    ) -> Result<u32, AppError> {
        let personal = personal_of(state, id)?;
        let handle = state.operations.start(CONFIG_PERSONAL, Some(id), false);
        let paths = owned(&[OPTIONS, OTHER]);
        let result =
            take_out_of_pack(state, id, &personal, &paths, cli, &handle, send_to_trash).await;
        handle.finish(result)
    }

    /// A cópia guardada é a do teste. A do pack, se for outra e nenhuma versão salva a tiver, vai
    /// para a Lixeira em vez de sumir.
    #[tokio::test]
    async fn pb_22_a_versao_do_pack_que_ninguem_guarda_vai_para_a_lixeira() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_options(&state, dir.path(), &cli).await;
        // Uma versão salva guarda os dois; depois dela, só o options.txt mudou no pack.
        let identity = Identity::for_pack("Autor", None);
        let when = Moment::now_utc();
        let repo = PackRepo::init(&root, InitialPoint::Created, &identity, when).unwrap();
        fs::write(root.join(OPTIONS), "do:autor:1.0.0\n").unwrap();
        repo.save_version(&SaveVersion {
            version: "1.0.0",
            tag_message: "## 1.0.0\n",
            identity: &identity,
            when,
            mark_final: false,
        })
        .unwrap();
        fs::write(root.join(OPTIONS), "do:autor:novo\n").unwrap();
        refresh(&root, &cli).await;

        let trash = dir.path().join("lixeira");
        let removed = keep_out(&state, &cli, id, fake_trash(&trash))
            .await
            .unwrap();
        assert_eq!(removed, 2);
        assert_eq!(
            fs::read_to_string(trash.join(OPTIONS)).ok().as_deref(),
            Some("do:autor:novo\n"),
            "a versão do pack sumiu sem ir para a Lixeira"
        );
        assert!(!trash.join(OTHER).exists(), "a versão 1.0.0 já o guarda");
        let personal = personal_of(&state, id).unwrap();
        for path in [OPTIONS, OTHER] {
            assert!(!root.join(path).exists());
            assert!(!index(&root).contains(path));
            let kept = personal.stored(path).unwrap();
            assert_eq!(kept.as_deref(), Some(&b"do:teste\n"[..]));
        }
    }

    /// Sem o arquivo na instância, a cópia já guardada fica: a do pack é a que se perderia. Igual a
    /// ela, não há o que perder.
    #[tokio::test]
    async fn pb_22_compara_com_a_copia_que_ja_estava_guardada() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, _root) = pack_with_options(&state, dir.path(), &cli).await;
        fs::remove_dir_all(game_dir(&state, id)).unwrap();
        let personal = personal_of(&state, id).unwrap();
        personal.store(OPTIONS, b"guardado\n").unwrap();
        personal.store(OTHER, b"do:autor\n").unwrap();

        let trash = dir.path().join("lixeira");
        keep_out(&state, &cli, id, fake_trash(&trash))
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(trash.join(OPTIONS)).ok().as_deref(),
            Some("do:autor\n")
        );
        assert!(!trash.join(OTHER).exists());
        assert_eq!(
            personal.stored(OPTIONS).unwrap().as_deref(),
            Some(&b"guardado\n"[..])
        );
    }

    /// A Lixeira recusa: o arquivo fica no pack e no índice, o erro diz qual é, e tentar de novo
    /// resolve.
    #[tokio::test]
    async fn pb_22_se_a_lixeira_recusa_o_arquivo_fica_no_pack() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_options(&state, dir.path(), &cli).await;

        let error = keep_out(&state, &cli, id, |_| Err("em uso".to_owned()))
            .await
            .unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::Project(ProjectErrorCode::TrashFailed)
        );
        assert_eq!(error.params["path"], OPTIONS);
        assert_eq!(
            fs::read_to_string(root.join(OPTIONS)).unwrap(),
            "do:autor\n"
        );
        assert!(index(&root).contains(OPTIONS));

        let trash = dir.path().join("lixeira");
        let removed = keep_out(&state, &cli, id, fake_trash(&trash))
            .await
            .unwrap();
        assert_eq!(removed, 2);
        assert!(trash.join(OPTIONS).exists() && trash.join(OTHER).exists());
        assert!(!root.join(OPTIONS).exists());
    }

    /// "Marcar como pessoal" passa pelo mesmo caminho.
    #[tokio::test]
    async fn pb_22_marcar_como_pessoal_tambem_nao_perde_a_versao_do_pack() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        fs::write(game_dir(&state, id).join(FOO), "a = 9\n").unwrap();

        let trash = dir.path().join("lixeira");
        let handle = state.operations.start(CONFIG_PERSONAL, Some(id), false);
        let marked = mark_personal_impl(&state, id, FOO, &handle, fake_trash(&trash)).await;
        assert_eq!(handle.finish(marked).unwrap(), 1);
        assert_eq!(
            fs::read_to_string(trash.join("foo.toml")).ok().as_deref(),
            Some("a = 1\n")
        );
        assert!(!root.join(FOO).exists());
        let personal = personal_of(&state, id).unwrap();
        assert_eq!(
            personal.stored(FOO).unwrap().as_deref(),
            Some(&b"a = 9\n"[..])
        );
    }

    /// Marcar e desmarcar com o arquivo mudado no teste no meio do caminho: fica o conteúdo novo.
    #[tokio::test]
    async fn pb_23_o_que_mudou_entre_marcar_e_desmarcar_fica_no_teste() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        mark_personal(&state, &cli, id, FOO).await.unwrap();
        let in_test = game_dir(&state, id).join(FOO);
        fs::write(&in_test, "a = 77\n").unwrap();
        assert!(unmark_personal(&state, id, FOO).await.unwrap());

        copy_to_test(&state, id, &root).await;
        assert_eq!(
            fs::read_to_string(&in_test).ok().as_deref(),
            Some("a = 77\n")
        );
        assert!(!root.join(FOO).exists());
    }

    /// O mesmo com "O que mudou durante o teste" à espera: "Descartar" devolve ao pack só o que ainda
    /// é dele.
    #[tokio::test]
    async fn pb_23_descartar_depois_de_marcar_e_desmarcar_deixa_o_arquivo_no_teste() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_configs(&state, dir.path(), &cli).await;
        copy_to_test(&state, id, &root).await;
        let dirs = InstanceDirs::for_pack(&state.paths, id);
        take_baseline(&dirs, &root).unwrap();
        fs::write(dirs.game_dir.join(FOO), "a = 77\n").unwrap();
        fs::write(dirs.game_dir.join(BAR), "b = 77\n").unwrap();
        let captured = capture_after_exit(&dirs, &root, "sessao").unwrap().unwrap();
        assert_eq!(captured.capture.files.len(), 2);

        // A do teste é a guardada, e a do pack, que nenhuma versão tem, vai para a Lixeira.
        let handle = state.operations.start(CONFIG_PERSONAL, Some(id), false);
        let trash = fake_trash(&dir.path().join("lixeira"));
        let marked = mark_personal_impl(&state, id, FOO, &handle, trash).await;
        assert_eq!(handle.finish(marked).unwrap(), 1);
        assert!(unmark_personal(&state, id, FOO).await.unwrap());
        let restored = discard_impl(&state, id, "sessao".to_owned()).await.unwrap();
        assert_eq!(restored, 1, "só a que continua no pack volta à versão dele");

        copy_to_test(&state, id, &root).await;
        let in_test = |path: &str| fs::read_to_string(dirs.game_dir.join(path)).ok();
        assert_eq!(in_test(FOO).as_deref(), Some("a = 77\n"));
        assert_eq!(in_test(BAR).as_deref(), Some("b = 1\n"));
    }
}
