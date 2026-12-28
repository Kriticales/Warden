//! Comandos dos itens repetidos entre mods (SPEC T32; ARCHITECTURE §21.5; W-09).
//!
//! - `duplicates_get`: a página "Itens repetidos entre mods"; `None` enquanto o pack nunca foi
//!   verificado neste computador ou nenhum jar dele está aqui.
//! - `duplicates_run`: "Verificar agora": lê os jars e devolve a página. Aparece nas Tarefas
//!   ([`READ`]).
//!
//! Finos: a leitura é da `warden-jarmeta` (`materials`, com cache por hash) e a análise da
//! `warden-diagnostics` (`duplicates`). Só fica gravado quando e como foi a última verificação
//! ([`Checked`]): a análise é refeita a cada pedido, do cache, e acompanha na hora um mod
//! adicionado ou uma config mudada. A passagem completa do diagnóstico ("Verificar agora" da
//! seção Problemas e a "Verificação final" do Testar) também lê os itens, por
//! [`after_full_check`], e uma falha ali só vai para o log: isto é um conselho.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;
use warden_core::{PackId, Progress, ProgressSink as _};
use warden_diagnostics::duplicates::{DuplicatesInput, DuplicatesReport, PackMod, analyze};
use warden_instance::InstanceDirs;
use warden_jarmeta::Limits;
use warden_jarmeta::index::{JarIndexCache, PackJar};
use warden_jarmeta::materials::{JarMaterials, MaterialsCache, read_pack_materials};
use warden_project::inventory::{InventoryItem, ItemKind, ItemState};

use crate::commands::diagnostics::report::reports_dir;
use crate::commands::graph::{existing, jar_locations, loader_of};
use crate::commands::inventory::pack_root;
use crate::error::AppError;
use crate::operations::{OperationHandle, OperationKind};
use crate::state::AppState;

/// Tipo da tarefa "Verificar itens repetidos".
pub(crate) const READ: OperationKind = OperationKind::new("duplicates.read");

/// Como a última verificação aconteceu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum DuplicatesOrigin {
    /// Na verificação final de um teste.
    Test,
    /// Por um "Verificar agora".
    Check,
}

/// A última verificação, gravada em `<dados>/diagnostics/duplicates/<pack>.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Checked {
    at_ms: u64,
    origin: DuplicatesOrigin,
}

/// A página "Itens repetidos entre mods".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DuplicatesView {
    /// Quando os arquivos foram verificados.
    #[specta(type = specta_typescript::Number)]
    pub(crate) checked_at_ms: u64,
    /// Num teste ou por um "Verificar agora".
    pub(crate) origin: DuplicatesOrigin,
    /// O loader do pack (`forge`), como está no `pack.toml`.
    pub(crate) loader: Option<String>,
    /// Mods cujo jar não está neste computador ou não pôde ser lido.
    pub(crate) unread: u32,
    /// A análise.
    pub(crate) report: DuplicatesReport,
}

/// A página, se o pack já foi verificado.
#[tauri::command]
#[specta::specta]
pub(crate) async fn duplicates_get(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Option<DuplicatesView>, AppError> {
    get_impl(&state, pack_id).await
}

/// "Verificar agora": lê os jars do pack que estão no computador.
#[tauri::command]
#[specta::specta]
pub(crate) async fn duplicates_run(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Option<DuplicatesView>, AppError> {
    run_impl(&state, pack_id).await
}

pub(crate) async fn get_impl(
    state: &AppState,
    pack_id: PackId,
) -> Result<Option<DuplicatesView>, AppError> {
    let Some(checked) = load_checked(state.paths.data_dir(), pack_id) else {
        pack_root(state, pack_id)?;
        return Ok(None);
    };
    read(state, pack_id, checked, None).await
}

pub(crate) async fn run_impl(
    state: &AppState,
    pack_id: PackId,
) -> Result<Option<DuplicatesView>, AppError> {
    let handle = state.operations.start(READ, Some(pack_id), false);
    let result = check(state, pack_id, DuplicatesOrigin::Check, Some(&handle)).await;
    handle.finish(result)
}

/// A leitura dos itens na passagem completa do diagnóstico (SPEC T13 passo 4). Nunca falha para
/// quem chama: não barra o teste nem a verificação.
pub(crate) async fn after_full_check(state: &AppState, pack_id: PackId, origin: DuplicatesOrigin) {
    if let Err(error) = check(state, pack_id, origin, None).await {
        tracing::warn!(pack = %pack_id, code = %error.code, "itens repetidos não verificados");
    }
}

/// Lê os jars e, se havia algum, grava que o pack foi verificado.
async fn check(
    state: &AppState,
    pack_id: PackId,
    origin: DuplicatesOrigin,
    operation: Option<&OperationHandle>,
) -> Result<Option<DuplicatesView>, AppError> {
    let checked = Checked {
        at_ms: now_ms(),
        origin,
    };
    let view = read(state, pack_id, checked, operation).await?;
    if view.is_some() {
        store_checked(state.paths.data_dir(), pack_id, checked);
    }
    Ok(view)
}

/// Um mod do pack.
struct PackItem {
    path: String,
    name: String,
    project_id: Option<String>,
    /// O jar, se está no computador.
    jar: Option<PathBuf>,
}

/// A análise dos jars de agora. `None` se nenhum mod do pack tem o jar no computador.
async fn read(
    state: &AppState,
    pack_id: PackId,
    checked: Checked,
    operation: Option<&OperationHandle>,
) -> Result<Option<DuplicatesView>, AppError> {
    let (root, inventory, meta) = {
        let _lock = state.locks.read(pack_id).await;
        let root = pack_root(state, pack_id)?;
        // Sem o Modrinth: nada do que ele acrescenta é usado, e com a trava não há rede (ADR-0078).
        let inventory = warden_project::inventory::inventory(&root, None)
            .await
            .map_err(|error| AppError::from_domain(&error))?;
        let meta = warden_project::meta::read_meta(&root)
            .map_err(|error| AppError::from_domain(&error))?;
        (root, inventory, meta)
    };
    let Some(minecraft) = meta.minecraft else {
        return Ok(None);
    };
    let game_dir = InstanceDirs::for_pack(&state.paths, pack_id).game_dir;
    let mods = pack_items(inventory.items, &root, &game_dir);
    let total = mods.iter().filter(|module| module.jar.is_some()).count();
    if total == 0 {
        return Ok(None);
    }

    let loader = loader_of(meta.loader.as_deref());
    let cache = MaterialsCache::new(JarIndexCache::in_cache_dir(&state.paths.cache_dir()));
    let (done, mut seen) = tokio::sync::watch::channel(0_usize);
    let work = tokio::task::spawn_blocking(move || {
        analyze_jars(
            &mods,
            &minecraft,
            loader,
            &cache,
            &[root, game_dir],
            &|count| {
                // As threads terminam fora de ordem; a barra só anda para a frente.
                done.send_if_modified(|last| {
                    let newer = count > *last;
                    *last = count.max(*last);
                    newer
                });
            },
        )
    });
    if let Some(operation) = operation {
        let items = |count: usize| u64::try_from(count).unwrap_or(u64::MAX);
        operation.progress(Progress::items(0, Some(items(total))));
        // Termina quando a leitura larga o canal.
        while seen.changed().await.is_ok() {
            let count = *seen.borrow_and_update();
            operation.progress(Progress::items(items(count), Some(items(total))));
        }
    }
    let (report, unread) = work
        .await
        .map_err(|error| AppError::internal(format!("itens repetidos: {error}")))??;
    Ok(Some(DuplicatesView {
        checked_at_ms: checked.at_ms,
        origin: checked.origin,
        loader: meta.loader,
        unread: u32::try_from(unread).unwrap_or(u32::MAX),
        report,
    }))
}

/// Os mods do pack, com o jar nos mesmos lugares do grafo de dependências.
fn pack_items(items: Vec<InventoryItem>, root: &Path, game_dir: &Path) -> Vec<PackItem> {
    items
        .into_iter()
        .filter(|item| item.kind == ItemKind::Mod && item.state == ItemState::Ok)
        .map(|item| {
            let places = jar_locations(&item, root, game_dir);
            PackItem {
                jar: existing(&places).map(|(path, _, _)| path.clone()),
                path: item.path,
                name: item.name,
                project_id: item.project_id,
            }
        })
        .collect()
}

/// A análise e quantos mods ficaram sem leitura (trabalho de disco: chamar em
/// `spawn_blocking`).
fn analyze_jars(
    mods: &[PackItem],
    minecraft: &str,
    loader: warden_jarmeta::Loader,
    cache: &MaterialsCache,
    config_roots: &[PathBuf],
    on_done: &(dyn Fn(usize) + Sync),
) -> Result<(DuplicatesReport, usize), AppError> {
    let jars: Vec<PackJar> = mods
        .iter()
        .filter_map(|module| Some(PackJar::new(module.path.clone(), module.jar.clone()?)))
        .collect();
    let read = read_pack_materials(&jars, Some(cache), &Limits::default(), on_done);
    for failure in &read.failures {
        tracing::info!(item = %failure.item, error = %failure.error, "jar fora dos itens repetidos");
    }
    for (item, _) in read.jars.iter().filter(|(_, found)| found.partial) {
        tracing::warn!(%item, "jar grande demais: itens repetidos lidos só em parte");
    }
    let materials: HashMap<&str, &JarMaterials> = read
        .jars
        .iter()
        .map(|(item, materials)| (item.as_str(), materials))
        .collect();
    let pack: Vec<PackMod<'_>> = mods
        .iter()
        .map(|module| PackMod {
            item: &module.path,
            name: &module.name,
            project_id: module.project_id.as_deref(),
            materials: materials.get(module.path.as_str()).copied(),
        })
        .collect();
    let report = analyze(&DuplicatesInput {
        minecraft,
        loader,
        mods: &pack,
        config_roots,
    })
    .map_err(|error| AppError::from_domain(&error))?;
    tracing::debug!(
        stats = ?read.stats,
        repeated = report.materials.len(),
        "itens repetidos entre mods"
    );
    Ok((report, mods.len() - materials.len()))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

fn checked_file(data_dir: &Path, pack_id: PackId) -> PathBuf {
    reports_dir(data_dir)
        .join("duplicates")
        .join(format!("{pack_id}.json"))
}

/// Ausente ou ilegível (de outra versão): nunca verificado.
fn load_checked(data_dir: &Path, pack_id: PackId) -> Option<Checked> {
    let bytes = std::fs::read(checked_file(data_dir, pack_id)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Falha de disco só fica no log: a página já tem a resposta.
fn store_checked(data_dir: &Path, pack_id: PackId, checked: Checked) {
    let path = checked_file(data_dir, pack_id);
    let result = serde_json::to_vec(&checked)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
            }
            warden_core::atomic_write(&path, &bytes).map_err(|error| error.to_string())
        });
    if let Err(error) = result {
        tracing::warn!(%error, "verificação dos itens repetidos não gravada");
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use warden_diagnostics::duplicates::UnifierSolution;

    use super::*;
    use crate::commands::inventory::tests::{packwiz_binary, registered_pack, test_packwiz};
    use crate::operations::tests::recording_registry;
    use crate::state::tests::test_state;

    /// Um jar do Forge com o próprio lingote de estanho.
    fn tin_jar(path: &Path, mod_id: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, text) in [
            (
                "META-INF/mods.toml",
                format!(
                    "modLoader=\"javafml\"\nloaderVersion=\"[1,)\"\nlicense=\"MIT\"\n[[mods]]\nmodId=\"{mod_id}\"\nversion=\"1.0\"\n"
                ),
            ),
            (
                "data/forge/tags/items/ingots/tin.json",
                format!(r#"{{"values": ["{mod_id}:tin_ingot"]}}"#),
            ),
            (
                "data/c/tags/items/tin_ingots.json",
                format!(r#"{{"values": ["{mod_id}:tin_ingot"]}}"#),
            ),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn verifica_mostra_e_acompanha_o_que_muda_no_pack() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let mut state = test_state(dir.path());
        let (registry, seen) = recording_registry();
        state.operations = registry;
        let cli = test_packwiz(&state, binary);
        let (id, _root) = registered_pack(&state, dir.path(), &cli, 3).await;
        let game_dir = InstanceDirs::for_pack(&state.paths, id).game_dir;
        let mods = game_dir.join("mods");

        // Sem nenhum jar no computador não há o que dizer, nem verificando.
        assert_eq!(get_impl(&state, id).await.unwrap(), None);
        assert_eq!(run_impl(&state, id).await.unwrap(), None);
        assert_eq!(get_impl(&state, id).await.unwrap(), None);

        tin_jar(&mods.join("mod-0-1.0.0.jar"), "mod0");
        tin_jar(&mods.join("mod-1-1.0.0.jar"), "mod1");
        // Os jars existem, mas ninguém verificou ainda.
        assert_eq!(get_impl(&state, id).await.unwrap(), None);

        let view = run_impl(&state, id).await.unwrap().unwrap();
        assert_eq!(view.origin, DuplicatesOrigin::Check);
        assert_eq!((view.report.mods, view.unread), (2, 1));
        let tin = &view.report.materials[0];
        assert_eq!((tin.id.as_str(), tin.item_mods), ("tin", 2));
        let paths: Vec<_> = tin.mods.iter().filter_map(|m| m.item.as_deref()).collect();
        assert_eq!(paths, ["mods/mod-0.pw.toml", "mods/mod-1.pw.toml"]);
        let last = seen.lock().unwrap().last().cloned().unwrap();
        assert_eq!(last.kind, READ);
        assert_eq!(last.progress, Some(Progress::items(2, Some(2))));

        // O mesmo resultado, sem verificar de novo.
        assert_eq!(get_impl(&state, id).await.unwrap(), Some(view));

        // Um teste é a última verificação.
        after_full_check(&state, id, DuplicatesOrigin::Test).await;
        let view = get_impl(&state, id).await.unwrap().unwrap();
        assert_eq!(view.origin, DuplicatesOrigin::Test);

        // Um jar estragado fica de fora e é contado; o material deixa de se repetir.
        std::fs::write(mods.join("mod-1-1.0.0.jar"), "não é um jar").unwrap();
        let view = get_impl(&state, id).await.unwrap().unwrap();
        assert_eq!((view.report.mods, view.unread), (1, 2));
        assert_eq!(view.report.materials, []);
        assert!(!matches!(
            view.report.solution,
            UnifierSolution::Installed { .. }
        ));
    }

    /// A versão do quadro "O `AlmostUnified` ... está no pack." é a que o jar declara, e não o nome
    /// do arquivo (`mod-0-1.0.0`).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_versao_do_unificador_e_a_do_jar() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, _root) = registered_pack(&state, dir.path(), &cli, 1).await;
        let game_dir = InstanceDirs::for_pack(&state.paths, id).game_dir;
        tin_jar(&game_dir.join("mods/mod-0-1.0.0.jar"), "almostunified");

        let view = run_impl(&state, id).await.unwrap().unwrap();
        let UnifierSolution::Installed { item, version, .. } = view.report.solution else {
            panic!("{:?}", view.report.solution)
        };
        assert_eq!(item, "mods/mod-0.pw.toml");
        assert_eq!(version.as_deref(), Some("1.0"));
    }

    /// CA-T32-05: a leitura que falha não devolve erro a quem verifica o pack nem deixa registro.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_leitura_que_falha_nao_barra_quem_verifica() {
        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cli = test_packwiz(&state, binary);
        let (id, root) = registered_pack(&state, dir.path(), &cli, 1).await;
        let game_dir = InstanceDirs::for_pack(&state.paths, id).game_dir;
        tin_jar(&game_dir.join("mods/mod-0-1.0.0.jar"), "mod0");
        let manifest = std::fs::read(root.join("pack.toml")).unwrap();
        std::fs::write(root.join("pack.toml"), "nada = [").unwrap();

        let failed = check(&state, id, DuplicatesOrigin::Test, None).await;
        assert!(failed.is_err(), "{failed:?}");
        after_full_check(&state, id, DuplicatesOrigin::Test).await;

        std::fs::write(root.join("pack.toml"), manifest).unwrap();
        assert_eq!(get_impl(&state, id).await.unwrap(), None);
    }
}
