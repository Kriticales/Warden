//! Comandos do domínio `inventory` (ARCHITECTURE §4.1; SPEC T06 e T07; P1-08).
//!
//! - `inventory_list`: a lista de Mods (mods, resource packs e shaders), guiada pelo índice e
//!   tolerante a erros, com a versão legível do cache do Modrinth.
//! - `item_details`: o painel de detalhes (Modrinth do cache; CurseForge ao vivo, nada gravado).
//! - `items_set_side`, `items_remove_plan`, `items_remove`: lado em lote e remover.
//! - `inventory_include_outside`: "Incluir no pack" dos arquivos que estão na pasta mas fora do
//!   índice (um `packwiz refresh`).
//! - `item_open_file`: "Abrir no editor de texto" de um arquivo inválido.
//!
//! Finos: validam a entrada, pegam a trava do pack e chamam a `warden-project`. Toda escrita
//! passa pela trava de escrita do pack (a segunda espera na fila e aparece em Tarefas) e avisa
//! a interface com `pack-changed`.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use secrecy::SecretString;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt as _;
use tauri_specta::Event as _;
use warden_core::{AppPaths, PackId, resolve_inside};
use warden_curseforge::CurseforgeClient;
use warden_http::{HttpClient, HttpConfig};
use warden_modrinth::{MetadataCache, ModrinthClient};
use warden_packwiz_cli::Packwiz;
use warden_project::ProjectErrorCode;
use warden_project::details::{ItemDetails, fetch_details, read_details};
use warden_project::hygiene::system_trash;
use warden_project::inventory::{
    Inventory, ItemKind, ItemState, enrich_inventory, read_inventory,
};
use warden_project::remove::{ItemRecovery, RemovalPlan};
use warden_project::side::SideChoice;
use warden_project::transaction::PackTransaction;
use warden_secrets::SecretKind;

use crate::commands::add_curseforge;
use crate::error::AppError;
use crate::events::{PackArea, PackChanged};
use crate::operations::OperationKind;
use crate::state::AppState;

/// "Alterar lado" (um ou vários itens).
pub(crate) const SET_SIDE: OperationKind = OperationKind::new("inventory.setSide");
/// "Remover" (um ou vários itens).
pub(crate) const REMOVE: OperationKind = OperationKind::new("inventory.remove");
/// "Incluir no pack" (arquivos fora do índice).
pub(crate) const INCLUDE: OperationKind = OperationKind::new("inventory.include");

fn domain(error: warden_project::Error) -> AppError {
    AppError::from_domain(&error)
}

fn http() -> Result<HttpClient, AppError> {
    HttpClient::new(HttpConfig::for_version(env!("CARGO_PKG_VERSION")))
        .map_err(|error| AppError::from_domain(&error))
}

/// Abre o cliente do Modrinth do app, com o cache em `cache/metadata.sqlite`. Se o cache não
/// abrir (disco), o cliente funciona com um cache em memória e o problema fica registrado.
pub(crate) fn open_modrinth(paths: &AppPaths) -> Result<ModrinthClient, AppError> {
    let cache = match MetadataCache::open(&paths.metadata_db_file()) {
        Ok(cache) => cache,
        Err(error) => {
            tracing::warn!(%error, "cache do Modrinth indisponível; usando cache em memória");
            MetadataCache::in_memory(None).map_err(|error| AppError::from_domain(&error))?
        }
    };
    ModrinthClient::new(http()?, Some(cache)).map_err(|error| AppError::from_domain(&error))
}

/// Cliente da CurseForge com a chave do usuário (`None`: sem chave), sobre as conexões da
/// sessão e com um cache vazio: quem confere antes de agir (atualizar, publicar, exportar,
/// importar) pergunta à API na hora. Nunca há cache em disco (termos da CurseForge, SPEC T07).
pub(crate) fn curseforge(state: &AppState) -> Result<CurseforgeClient, AppError> {
    let key: Option<SecretString> = state
        .secrets
        .get(SecretKind::Curseforge)
        .map_err(|error| AppError::from_domain(&error))?;
    add_curseforge::session_client(state, key)
}

/// O mesmo, com o cache em memória da sessão (o da busca): para os detalhes de um item e o
/// diagnóstico, que só mostram o que há.
pub(crate) fn curseforge_cached(state: &AppState) -> Result<CurseforgeClient, AppError> {
    curseforge(state).map(|client| client.with_cache(state.curseforge.cache()))
}

pub(crate) fn packwiz(state: &AppState) -> Result<Packwiz, AppError> {
    // Nos testes o sidecar fica em `binaries/`, e não ao lado do executável.
    #[cfg(test)]
    if let Some(binary) = tests::packwiz_binary() {
        return Ok(tests::test_packwiz(state, binary));
    }
    let binary = Packwiz::locate_binary().map_err(|e| AppError::from_domain(&e))?;
    Ok(Packwiz::new(
        binary,
        state.paths.packwiz_cache_dir(),
        state.paths.packwiz_config_file(),
    ))
}

/// Pasta de um pack registrado que ainda existe.
pub(crate) fn pack_root(state: &AppState, pack_id: PackId) -> Result<PathBuf, AppError> {
    let root = state.packs.get(pack_id).map_err(domain)?.path;
    if !root.is_dir() {
        return Err(AppError::new(ProjectErrorCode::FolderMissing));
    }
    Ok(root)
}

/// Avisa a interface de que uma parte do pack mudou (invalida as queries dessa área).
pub(crate) fn notify_changed(app: &AppHandle, pack_id: PackId, areas: Vec<PackArea>) {
    if let Err(error) = (PackChanged {
        pack_id,
        areas,
        external: false,
    })
    .emit(app)
    {
        tracing::warn!(%error, "não foi possível avisar a interface da mudança do pack");
    }
}

fn ensure_paths(paths: &[String]) -> Result<(), AppError> {
    if paths.is_empty() {
        return Err(AppError::new(ProjectErrorCode::InvalidInput).with_param("field", "paths"));
    }
    Ok(())
}

/// A lista de Mods: todos os itens do índice (mods, resource packs, shaders), os arquivos
/// inválidos e os que estão fora do índice. Sempre lida do disco.
#[tauri::command]
#[specta::specta]
pub(crate) async fn inventory_list(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Inventory, AppError> {
    inventory_list_impl(&state, pack_id).await
}

pub(crate) async fn inventory_list_impl(
    state: &AppState,
    pack_id: PackId,
) -> Result<Inventory, AppError> {
    let mut inventory = {
        let _lock = state.locks.read(pack_id).await;
        let root = pack_root(state, pack_id)?;
        let mut inventory = read_inventory(&root).map_err(domain)?;
        inventory.annotations = Some(warden_project::annotations::read(&root, &inventory.items));
        inventory
    };
    // Sem a trava: com ela na mão não há rede (ADR-0078).
    enrich_inventory(&mut inventory, &state.modrinth).await;
    Ok(inventory)
}

/// Detalhes de um item (painel lateral). `path`: o caminho do item na lista.
#[tauri::command]
#[specta::specta]
pub(crate) async fn item_details(
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
) -> Result<ItemDetails, AppError> {
    item_details_impl(&state, pack_id, &path).await
}

pub(crate) async fn item_details_impl(
    state: &AppState,
    pack_id: PackId,
    path: &str,
) -> Result<ItemDetails, AppError> {
    let curseforge = curseforge_cached(state)?;
    let mut details = {
        let _lock = state.locks.read(pack_id).await;
        read_details(&pack_root(state, pack_id)?, path).map_err(domain)?
    };
    // Sem a trava: com ela na mão não há rede (ADR-0078).
    fetch_details(&mut details, Some(&state.modrinth), Some(&curseforge), None).await;
    Ok(details)
}

/// Muda o lado de um ou vários itens: uma escrita só, com um único `packwiz refresh`.
/// Devolve os arquivos alterados.
#[tauri::command]
#[specta::specta]
pub(crate) async fn items_set_side(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
    side: SideChoice,
) -> Result<Vec<String>, AppError> {
    let cli = packwiz(&state)?;
    let changed = set_side_impl(&state, &cli, pack_id, &paths, side).await?;
    if !changed.is_empty() {
        notify_changed(&app, pack_id, vec![PackArea::Inventory]);
    }
    Ok(changed)
}

pub(crate) async fn set_side_impl(
    state: &AppState,
    cli: &Packwiz,
    pack_id: PackId,
    paths: &[String],
    side: SideChoice,
) -> Result<Vec<String>, AppError> {
    ensure_paths(paths)?;
    let handle = state.operations.start(SET_SIDE, Some(pack_id), false);
    let result = async {
        let _lock = state.locks.write_for(pack_id, &handle).await;
        let root = pack_root(state, pack_id)?;
        warden_project::side::set_sides(&root, paths, side, cli, handle.token())
            .await
            .map_err(domain)
    }
    .await;
    handle.finish(result)
}

/// O que "Remover" vai tirar do pack e como cada item volta, o que deixa de funcionar (a cadeia
/// inteira, pelo grafo da D-07) e as dependências que ficam sem uso (diálogo de confirmação;
/// P1-15).
#[tauri::command]
#[specta::specta]
pub(crate) async fn items_remove_plan(
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
) -> Result<RemovalPlan, AppError> {
    remove_plan_impl(&state, pack_id, &paths).await
}

/// O que o plano de remover lê do pack, tudo de uma vez e com a trava.
struct RemovalRead {
    inventory: Inventory,
    loader: Option<String>,
    ways: Vec<ItemRecovery>,
}

/// Quais mods ficariam sem uso só se sabe depois da rede, já sem a trava. Por isso a leitura
/// confere como voltam os pedidos e todos os mods que o grafo conhece; o plano usa o que precisa.
/// Destes, o que não se consegue conferir (um atalho para fora do pack) não impede o plano.
fn read_for_removal(root: &Path, paths: &[String]) -> Result<RemovalRead, AppError> {
    let inventory = read_inventory(root).map_err(domain)?;
    let loader = warden_project::meta::read_meta(root)
        .map_err(domain)?
        .loader;
    let others: Vec<_> = inventory
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::Mod && item.state == ItemState::Ok)
        .collect();
    let ways = warden_project::remove::recovery_with_others(root, &inventory, paths, &others)
        .map_err(domain)?;
    Ok(RemovalRead {
        inventory,
        loader,
        ways,
    })
}

/// Lê o pack com a trava e a solta antes das consultas do grafo, que recebem o que foi lido e
/// podem usar a rede pelas dependências dos mods sem jar na instância (ADR-0078).
pub(crate) async fn remove_plan_impl(
    state: &AppState,
    pack_id: PackId,
    paths: &[String],
) -> Result<RemovalPlan, AppError> {
    ensure_paths(paths)?;
    let (root, read) = {
        let _lock = state.locks.read(pack_id).await;
        let root = pack_root(state, pack_id)?;
        let (pack, wanted) = (root.clone(), paths.to_vec());
        // Fora das tarefas do Tokio: compara os arquivos inteiros com as versões salvas.
        let read = tauri::async_runtime::spawn_blocking(move || read_for_removal(&pack, &wanted))
            .await
            .map_err(|error| AppError::internal(error.to_string()))??;
        (root, read)
    };
    let RemovalRead {
        inventory,
        loader,
        ways,
    } = read;
    let (affected, orphans) = crate::commands::versions_change::removal_queries(
        state,
        pack_id,
        &root,
        &inventory,
        loader.as_deref(),
        paths,
    )
    .await?;
    warden_project::remove::removal_plan(&inventory, paths, &affected, orphans, &ways).map_err(domain)
}

/// Remove os itens (tira da pasta o `.pw.toml` ou o arquivo local e atualiza o índice). Devolve
/// os arquivos que saíram.
#[tauri::command]
#[specta::specta]
pub(crate) async fn items_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
) -> Result<Vec<String>, AppError> {
    let cli = packwiz(&state)?;
    remove_and_notify(&state, &cli, pack_id, &paths, system_trash, |areas| {
        notify_changed(&app, pack_id, areas);
    })
    .await
}

/// Remove e passa a `notify` as partes do pack que mudaram. Avisa também no erro: quando a
/// Lixeira recusa um arquivo, os outros já saíram e o ponto de segurança já existe.
async fn remove_and_notify(
    state: &AppState,
    cli: &Packwiz,
    pack_id: PackId,
    paths: &[String],
    send_to_trash: impl Fn(&Path) -> Result<(), String> + Send + 'static,
    notify: impl FnOnce(Vec<PackArea>),
) -> Result<Vec<String>, AppError> {
    let result = remove_impl_with(state, cli, pack_id, paths, send_to_trash).await;
    let mut areas = vec![PackArea::Inventory];
    if paths.iter().collect::<BTreeSet<_>>().len() > 1 {
        // Remover vários cria um ponto de segurança, que o Histórico lista.
        areas.push(PackArea::History);
    }
    notify(areas);
    result
}

pub(crate) async fn remove_impl(
    state: &AppState,
    cli: &Packwiz,
    pack_id: PackId,
    paths: &[String],
) -> Result<Vec<String>, AppError> {
    remove_impl_with(state, cli, pack_id, paths, system_trash).await
}

/// [`remove_impl`] com a Lixeira de quem chama (nenhum teste usa a do sistema).
async fn remove_impl_with(
    state: &AppState,
    cli: &Packwiz,
    pack_id: PackId,
    paths: &[String],
    send_to_trash: impl Fn(&Path) -> Result<(), String> + Send + 'static,
) -> Result<Vec<String>, AppError> {
    ensure_paths(paths)?;
    let handle = state.operations.start(REMOVE, Some(pack_id), false);
    let result = async {
        let _lock = state.locks.write_for(pack_id, &handle).await;
        let root = pack_root(state, pack_id)?;
        warden_project::remove::remove_with(&root, paths, cli, handle.token(), send_to_trash)
            .await
            .map_err(domain)
    }
    .await;
    handle.finish(result)
}

/// "Incluir no pack": põe no índice os arquivos que estão nas pastas do pack mas fora dele
/// (um `packwiz refresh`, que respeita o `.packwizignore`).
#[tauri::command]
#[specta::specta]
pub(crate) async fn inventory_include_outside(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<(), AppError> {
    let cli = packwiz(&state)?;
    let handle = state.operations.start(INCLUDE, Some(pack_id), false);
    let result = async {
        let _lock = state.locks.write_for(pack_id, &handle).await;
        let root = pack_root(&state, pack_id)?;
        PackTransaction::new(root)
            .commit(&cli, handle.token())
            .await
            .map(|_| ())
            .map_err(domain)
    }
    .await;
    let result = handle.finish(result);
    notify_changed(&app, pack_id, vec![PackArea::Inventory]);
    result
}

/// "Abrir no editor de texto": abre um arquivo do pack no programa padrão do sistema.
#[tauri::command]
#[specta::specta]
pub(crate) fn item_open_file(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
) -> Result<(), AppError> {
    let file = file_inside(&state, pack_id, &path)?;
    app.opener()
        .open_path(file.to_string_lossy(), None::<&str>)
        .map_err(|error| AppError::internal(format!("abrir o arquivo do pack: {error}")))
}

fn file_inside(state: &AppState, pack_id: PackId, path: &str) -> Result<PathBuf, AppError> {
    let root = pack_root(state, pack_id)?;
    let file = resolve_inside(&root, path)
        .map_err(|_| AppError::new(ProjectErrorCode::InvalidInput).with_param("field", "path"))?;
    if !file.is_file() {
        return Err(AppError::new(ProjectErrorCode::InvalidInput).with_param("field", "path"));
    }
    Ok(file)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::sync::Arc;

    use warden_project::remove::Recovery;
    use warden_project::registry::PackRecord;

    use super::*;
    use crate::error::ErrorCode;
    use crate::state::tests::test_state;

    /// Servidor HTTP local no lugar do Modrinth que só responde (`[]`) depois de liberado.
    /// Avisa quando a primeira requisição chega: o comando está esperando a rede. Serve para
    /// provar o que um comando segura (ou não) enquanto espera o Modrinth.
    pub(crate) async fn modrinth_gate() -> (
        String,
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v2/", listener.local_addr().unwrap());
        let (arrived_tx, arrived_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            let mut arrived = Some(arrived_tx);
            let mut release = Some(release_rx);
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let mut request = Vec::new();
                let mut buffer = [0_u8; 1024];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => request.extend_from_slice(&buffer[..n]),
                    }
                }
                if let Some(arrived) = arrived.take() {
                    let _ = arrived.send(());
                }
                if let Some(release) = release.take() {
                    let _ = release.await;
                }
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n[]",
                    )
                    .await;
                let _ = socket.shutdown().await;
            }
        });
        (base, arrived_rx, release_tx)
    }

    /// O sidecar do packwiz compilado (`cargo xtask build-packwiz`), ou `None`. Com
    /// `WARDEN_REQUIRE_EXTERNALS=1`, a falta dele é erro.
    pub(crate) fn packwiz_binary() -> Option<PathBuf> {
        let name = if cfg!(windows) {
            "packwiz-x86_64-pc-windows-msvc.exe"
        } else {
            "packwiz-x86_64-unknown-linux-gnu"
        };
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join(name);
        if path.is_file() {
            return Some(path);
        }
        assert_ne!(
            std::env::var_os("WARDEN_REQUIRE_EXTERNALS").as_deref(),
            Some(std::ffi::OsStr::new("1")),
            "sidecar packwiz ausente"
        );
        None
    }

    /// O packwiz real com as pastas do estado de teste.
    pub(crate) fn test_packwiz(state: &AppState, binary: PathBuf) -> Packwiz {
        Packwiz::new(
            binary,
            state.paths.packwiz_cache_dir(),
            state.paths.packwiz_config_file(),
        )
    }

    /// Um pack com `count` mods do Modrinth (metafiles e índice como o packwiz grava),
    /// registrado no estado. Devolve o ID e a pasta.
    pub(crate) async fn registered_pack(
        state: &AppState,
        dir: &Path,
        cli: &Packwiz,
        count: usize,
    ) -> (PackId, PathBuf) {
        let root = dir.join("pack");
        fs::create_dir_all(root.join("mods")).unwrap();
        let manifest = warden_packwiz::PackManifest::new("Vale", "1.20.1");
        fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
        fs::write(
            root.join("index.toml"),
            warden_packwiz::PackIndex::default().to_toml_string(),
        )
        .unwrap();
        for n in 0..count {
            let file = warden_packwiz::ModrinthFile {
                title: format!("Mod {n}"),
                project_id: format!("PROJ{n:04}"),
                version_id: format!("VERS{n:04}"),
                filename: format!("mod-{n}-1.0.0.jar"),
                url: format!("https://cdn.modrinth.com/data/PROJ{n:04}/mod-{n}.jar"),
                hash_format: warden_packwiz::HashFormat::Sha512,
                hash: "ab".repeat(64),
            };
            let metafile = warden_packwiz::Metafile::modrinth(&file, warden_packwiz::Side::Both);
            fs::write(
                root.join(format!("mods/mod-{n}.pw.toml")),
                metafile.to_toml_string(),
            )
            .unwrap();
        }
        PackTransaction::new(root.clone())
            .commit(cli, &warden_core::CancellationToken::new())
            .await
            .unwrap();
        let record = PackRecord {
            id: PackId::new(),
            name: "Vale".into(),
            path: root.clone(),
            last_test: None,
            extra: BTreeMap::new(),
        };
        let id = record.id;
        state.packs.insert(record).unwrap();
        (id, root)
    }

    #[test]
    fn pack_sem_pasta_e_caminho_vazio_explicam_o_problema() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let record = PackRecord {
            id: PackId::new(),
            name: "Sumiu".into(),
            path: dir.path().join("sumiu"),
            last_test: None,
            extra: BTreeMap::new(),
        };
        let id = record.id;
        state.packs.insert(record).unwrap();
        let missing = pack_root(&state, id).unwrap_err();
        assert_eq!(
            missing.code,
            ErrorCode::Project(ProjectErrorCode::FolderMissing)
        );
        let unknown = pack_root(&state, PackId::new()).unwrap_err();
        assert_eq!(
            unknown.code,
            ErrorCode::Project(ProjectErrorCode::PackNotFound)
        );
        let empty = ensure_paths(&[]).unwrap_err();
        assert_eq!(empty.params["field"], "paths");
    }

    #[test]
    fn abrir_arquivo_recusa_caminho_fora_do_pack() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let root = dir.path().join("pack");
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(root.join("mods/a.pw.toml"), "x").unwrap();
        fs::write(dir.path().join("fora.txt"), "x").unwrap();
        let record = PackRecord {
            id: PackId::new(),
            name: "Vale".into(),
            path: root.clone(),
            last_test: None,
            extra: BTreeMap::new(),
        };
        let id = record.id;
        state.packs.insert(record).unwrap();
        assert_eq!(
            file_inside(&state, id, "mods/a.pw.toml").unwrap(),
            root.join("mods/a.pw.toml")
        );
        for bad in ["../fora.txt", "mods/nao-existe.pw.toml", "mods"] {
            let error = file_inside(&state, id, bad).unwrap_err();
            assert_eq!(error.params["field"], "path", "{bad}");
        }
    }

    /// Pack com dois mods de loja e `mods/caseiro.jar`, versionado e sem versão salva.
    async fn pack_with_own_jar(state: &AppState, dir: &Path, cli: &Packwiz) -> (PackId, PathBuf) {
        let (id, root) = registered_pack(state, dir, cli, 2).await;
        fs::write(root.join("mods/caseiro.jar"), "feito em casa").unwrap();
        PackTransaction::new(root.clone())
            .commit(cli, &warden_core::CancellationToken::new())
            .await
            .unwrap();
        warden_versioning::PackRepo::init(
            &root,
            warden_versioning::InitialPoint::Created,
            &warden_versioning::Identity::for_pack("Autor", None),
            warden_versioning::Moment::new(1_790_787_600, -180),
        )
        .unwrap();
        (id, root)
    }

    /// O plano sabe como volta também o que ainda pode ser oferecido como sem uso.
    #[tokio::test]
    async fn a_leitura_do_plano_confere_os_pedidos_e_os_mods_que_podem_sair_junto() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (_, root) = pack_with_own_jar(&state, dir.path(), &cli).await;

        let read = read_for_removal(&root, &["mods/mod-0.pw.toml".to_owned()]).unwrap();
        let way = |path: &str| {
            read.ways
                .iter()
                .find(|item| item.path == path)
                .map(|item| item.way)
        };
        assert_eq!(way("mods/mod-0.pw.toml"), Some(Recovery::AddAgain));
        assert_eq!(way("mods/caseiro.jar"), Some(Recovery::Trash));
    }

    /// Um mod que é atalho para fora do pack não impede o plano dos outros; só o pedido dele
    /// mesmo é recusado.
    #[cfg(unix)]
    #[tokio::test]
    async fn um_atalho_para_fora_do_pack_nao_derruba_o_plano_dos_outros() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (_, root) = pack_with_own_jar(&state, dir.path(), &cli).await;
        let built = dir.path().join("compilado.jar");
        fs::rename(root.join("mods/caseiro.jar"), &built).unwrap();
        std::os::unix::fs::symlink(&built, root.join("mods/caseiro.jar")).unwrap();

        let read = read_for_removal(&root, &["mods/mod-0.pw.toml".to_owned()]).unwrap();
        assert!(
            read.inventory
                .items
                .iter()
                .any(|item| item.path == "mods/caseiro.jar" && item.state == ItemState::Ok)
        );
        let mut checked: Vec<&str> = read.ways.iter().map(|item| item.path.as_str()).collect();
        checked.sort_unstable();
        assert_eq!(checked, ["mods/mod-0.pw.toml", "mods/mod-1.pw.toml"]);

        let Err(error) = read_for_removal(&root, &["mods/caseiro.jar".to_owned()]) else {
            panic!("o atalho pedido tem de ser recusado");
        };
        assert_eq!(
            error.code,
            ErrorCode::Project(ProjectErrorCode::InvalidInput)
        );
    }

    /// Com a Lixeira recusando um arquivo, o resto já saiu e o ponto de segurança já existe: a
    /// lista e o Histórico precisam saber.
    #[tokio::test]
    async fn remocao_que_termina_com_erro_da_lixeira_avisa_inventario_e_historico() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = pack_with_own_jar(&state, dir.path(), &cli).await;
        let paths = [
            "mods/caseiro.jar".to_owned(),
            "mods/mod-0.pw.toml".to_owned(),
        ];
        let mut areas = Vec::new();

        let result = remove_and_notify(
            &state,
            &cli,
            id,
            &paths,
            |_| Err("arquivo em uso".to_owned()),
            |changed| areas = changed,
        )
        .await;

        assert_eq!(
            result.unwrap_err().code,
            ErrorCode::Project(ProjectErrorCode::TrashFailed)
        );
        assert!(root.join("mods/caseiro.jar").is_file());
        assert!(!root.join("mods/mod-0.pw.toml").exists());
        assert_eq!(areas, [PackArea::Inventory, PackArea::History]);
    }

    /// CA-T05-02: duas escritas disparadas em sequência rápida no mesmo pack rodam uma depois
    /// da outra (a segunda espera a trava) e o `index.toml` termina válido e coerente.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn escritas_seguidas_no_mesmo_pack_rodam_em_ordem_sem_corromper_o_indice() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = Arc::new(test_state(dir.path()));
        let cli = Arc::new(test_packwiz(&state, binary));
        let (id, root) = registered_pack(&state, dir.path(), &cli, 6).await;
        // "Alterar lado" dos cinco primeiros e "Remover" do sexto, disparados juntos.
        let all: Vec<String> = (0..5).map(|n| format!("mods/mod-{n}.pw.toml")).collect();

        let (side_state, side_cli) = (Arc::clone(&state), Arc::clone(&cli));
        let side_paths = all.clone();
        let side = tokio::spawn(async move {
            set_side_impl(&side_state, &side_cli, id, &side_paths, SideChoice::Client).await
        });
        let (remove_state, remove_cli) = (Arc::clone(&state), Arc::clone(&cli));
        let remove = tokio::spawn(async move {
            let paths = ["mods/mod-5.pw.toml".to_owned()];
            remove_impl(&remove_state, &remove_cli, id, &paths).await
        });
        let (side, remove) = (side.await.unwrap(), remove.await.unwrap());
        assert!(remove.unwrap().contains(&"mods/mod-5.pw.toml".to_owned()));
        // Os dois terminaram, um depois do outro (a trava de escrita pôs o segundo na fila).
        assert_eq!(
            side.unwrap()
                .iter()
                .filter(|p| p.ends_with(".pw.toml"))
                .count(),
            5
        );
        let read = warden_packwiz::read_pack(&root).unwrap();
        let index = read.index.as_ref().unwrap();
        assert_eq!(index.value.metafiles().len(), 5);
        assert!(!root.join("mods/mod-5.pw.toml").exists());
        assert!(read.errors().next().is_none());
        for (_, metafile) in read.valid_metafiles() {
            assert_eq!(metafile.side, warden_packwiz::Side::Client);
        }
        // O índice confere com o que o packwiz geraria: um refresh não muda nada.
        let before = fs::read(root.join("index.toml")).unwrap();
        PackTransaction::new(root.clone())
            .commit(&cli, &warden_core::CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(fs::read(root.join("index.toml")).unwrap(), before);
        // As duas escritas aparecem em Tarefas como concluídas.
        let kinds: Vec<String> = state
            .operations
            .list()
            .into_iter()
            .map(|op| op.kind.as_str().to_owned())
            .collect();
        assert!(kinds.contains(&"inventory.setSide".to_owned()));
        assert!(kinds.contains(&"inventory.remove".to_owned()));
    }
}
