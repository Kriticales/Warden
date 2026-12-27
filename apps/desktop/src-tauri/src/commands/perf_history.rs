//! Histórico local da T33. Lê o Git diretamente, sem a resolução de nomes do Modrinth
//! do Histórico de alterações. Nenhuma impressão, assinatura ou árvore cruza o IPC.

use std::path::Path;

use tauri::State;
use warden_core::PackId;
use warden_perf::history::{self, PerfHistory, Version};
use warden_versioning::{PackRepo, Snapshot};

use super::inventory::pack_root;
use crate::error::AppError;
use crate::state::AppState;
use crate::test_profiles::profiles_of;
use crate::test_session::records::current_machine_hash;
use crate::test_session::{pack_tree_hash, pack_tree_hash_of};

/// Compara o perfil selecionado (por padrão o ativo) ou o da sessão do resultado do teste.
#[tauri::command]
#[specta::specta]
pub(crate) async fn perf_history(
    state: State<'_, AppState>,
    pack_id: PackId,
    profile: Option<String>,
    session: Option<String>,
) -> Result<PerfHistory, AppError> {
    load(&state, pack_id, profile, session).await
}

pub(crate) async fn load(
    state: &AppState,
    pack_id: PackId,
    profile: Option<String>,
    session: Option<String>,
) -> Result<PerfHistory, AppError> {
    let root = pack_root(state, pack_id)?;
    let profiles = profiles_of(state, pack_id)?;
    let file = state.paths.perf_file(pack_id);
    let guard = state.locks.read(pack_id).await;
    tauri::async_runtime::spawn_blocking(move || {
        let versions = saved_versions(&root).map_err(|error| AppError::from_domain(&error))?;
        let current = warden_packwiz::read_manifest(&root).ok().and_then(|pack| {
            let index = &pack.value.index.file;
            warden_packwiz::check_relative_path(index).ok()?;
            pack_tree_hash(&root, index).ok()
        });
        drop(guard);
        let machine = current_machine_hash()?;
        let mut lines = history::read(&file)
            .map_err(|error| AppError::internal(format!("histórico de desempenho: {error}")))?;
        for line in &mut lines {
            line.fill_name(|id| profiles.get(id).map(|p| p.name.clone()));
        }
        Ok(history::compare(
            &lines,
            &versions,
            current.as_deref(),
            profile.as_deref().unwrap_or(&profiles.active),
            &machine,
            session.as_deref(),
        ))
    })
    .await
    .map_err(|error| AppError::internal(format!("histórico de desempenho: {error}")))?
}

fn saved_versions(root: &Path) -> Result<Vec<Version>, warden_versioning::Error> {
    let repo = match PackRepo::open(root) {
        Ok(repo) => repo,
        Err(warden_versioning::Error::NotVersioned { .. }) => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut saved = repo.versions()?;
    saved.retain(|v| v.reachable);
    // A ordem do número, como no Histórico e no Sculk, da mais antiga à mais nova. A data da tag
    // depende do relógio e do fuso de quando se salvou.
    saved.reverse();
    Ok(saved
        .into_iter()
        .map(|v| Version {
            tree: tree_of(&repo, &Snapshot::Version(v.version.clone())),
            version: v.version,
            date: v.date,
        })
        .collect())
}

/// O mesmo hash da L-04. Uma tag importada sem pack ou índice ainda tem sua barra vazia.
fn tree_of(repo: &PackRepo, snapshot: &Snapshot) -> Option<String> {
    let pack = repo.read_file_at(snapshot, "pack.toml").ok()??;
    let manifest = warden_packwiz::PackManifest::parse(std::str::from_utf8(&pack).ok()?).ok()?;
    let file = manifest.value.index.file;
    let index = repo.read_file_at(snapshot, &file).ok()??;
    Some(pack_tree_hash_of(&pack, &file, &index))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use warden_packwiz::{PackIndex, PackManifest};
    use warden_versioning::{Identity, InitialPoint, Moment, SaveVersion};

    use super::*;

    /// As versões salvas em sequência, cada uma no momento dado; devolve a ordem lida.
    fn order_of(saved: &[(&str, Moment)]) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("index.toml"), PackIndex::default().to_toml_string()).unwrap();
        let manifest = PackManifest::new("Vale de Teste", "1.20.1").to_toml_string();
        std::fs::write(root.join("pack.toml"), manifest).unwrap();
        let identity = Identity::for_pack("Autor", None);
        let start = Moment::new(1_790_000_000, -180);
        let repo = PackRepo::init(root, InitialPoint::Created, &identity, start).unwrap();
        for (version, when) in saved {
            std::fs::write(root.join("README.md"), version).unwrap();
            repo.save_version(&SaveVersion {
                version,
                tag_message: "",
                identity: &identity,
                when: *when,
                mark_final: false,
            })
            .unwrap();
        }
        saved_versions(root)
            .unwrap()
            .into_iter()
            .map(|saved| saved.version)
            .collect()
    }

    /// A comparação é com a versão anterior pelo número, como no Histórico: a data da tag
    /// depende do relógio e do fuso de quando se salvou.
    #[test]
    fn a_ordem_das_versoes_e_a_do_numero_e_nao_a_da_data() {
        // A 1.0.0 foi salva com o relógio um dia adiantado.
        let clock = [
            ("1.0.0", Moment::new(1_790_090_000, -180)),
            ("1.1.0", Moment::new(1_790_003_600, -180)),
        ];
        assert_eq!(order_of(&clock), ["1.0.0", "1.1.0"]);
        // O fuso mudou: a 1.1.0 saiu uma hora depois, mas o texto da data dela é "menor".
        let zone = [
            ("1.0.0", Moment::new(1_790_000_000, 60)),
            ("1.1.0", Moment::new(1_790_003_600, -180)),
        ];
        assert_eq!(order_of(&zone), ["1.0.0", "1.1.0"]);
        // O número, não o texto: 1.10.0 vem depois de 1.9.0.
        let numbers = [
            ("1.9.0", Moment::new(1_790_003_600, -180)),
            ("1.10.0", Moment::new(1_790_007_200, -180)),
        ];
        assert_eq!(order_of(&numbers), ["1.9.0", "1.10.0"]);
    }
}
