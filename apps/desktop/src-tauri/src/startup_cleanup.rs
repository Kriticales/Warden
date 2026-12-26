//! Limpeza do que sobrou de um fechamento no meio, ao abrir o app (ARCHITECTURE §13).
//!
//! - `cache/staging/`: cópias temporárias de exportação, publicação, importação e downloads por
//!   link. A pasta é renomeada na hora (nada a usa ainda) e apagada em segundo plano.
//! - `.warden-creating-<id>` na pasta padrão dos packs: um pack que não terminou de ser criado ou
//!   importado.
//!
//! Só pastas de verdade são apagadas (link simbólico e junção ficam), e uma falha só vira aviso
//! nos registros: a limpeza nunca impede o app de abrir.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use warden_core::{OperationId, PackId};

use crate::commands::packs::create_defaults;
use crate::commands::storage::{contains, protected_paths};
use crate::state::AppState;

/// Nome da pasta das cópias temporárias, dentro do cache.
const STAGING: &str = "staging";
/// Começo do nome de uma `staging` que espera ser apagada.
const DISCARDED: &str = "staging-descarte-";
/// Começo do nome da pasta onde um pack é montado (`warden-project::create`,
/// `warden-import::apply`).
const CREATING: &str = ".warden-creating-";
/// Idade mínima de uma `.warden-creating-<id>` para ser sobra. A pasta padrão dos packs pode ser
/// sincronizada ou de rede, com outro computador criando um pack nela agora.
const CREATING_MIN_AGE: Duration = Duration::from_hours(24);

/// Começa a limpeza. Chamar logo depois de abrir o estado, antes de qualquer operação poder criar
/// uma cópia. Devolve a thread que apaga (`None`: não há o que fazer).
///
/// Não faz nada se a lista de packs foi recuperada nesta abertura: sem ela inteira, não dá para
/// saber se uma pasta é de um pack.
pub(crate) fn start(state: &AppState) -> Option<JoinHandle<()>> {
    if state.packs.recovery().is_some() {
        return None;
    }
    let cache = state.paths.cache_dir();
    set_staging_aside(&cache, state);
    let packs_dir = create_defaults(state).packs_dir;
    let registered: HashSet<PackId> = state.packs.records().iter().map(|pack| pack.id).collect();
    let now = SystemTime::now();
    let thread = std::thread::Builder::new()
        .name("startup-cleanup".to_owned())
        .spawn(move || {
            remove_dirs(&cache, |name| name.starts_with(DISCARDED));
            // Fora da thread principal também para listar: a pasta pode ser de rede.
            remove_dirs(&packs_dir, |name| {
                creating_id(name).is_some_and(|id| !registered.contains(&id) && is_old(id, now))
            });
        });
    match thread {
        Ok(thread) => Some(thread),
        Err(error) => {
            tracing::warn!(%error, "limpeza ao abrir não começou");
            None
        }
    }
}

/// Tira `cache/staging` do caminho com outro nome, na mesma pasta (renomear é imediato; apagar um
/// pack grande não). Fica como está se um pack da lista morar nela.
fn set_staging_aside(cache: &Path, state: &AppState) {
    let staging = cache.join(STAGING);
    // Vazia é o normal: as operações apagam a cópia delas e deixam a pasta.
    if !is_real_dir(&staging)
        || !fs::read_dir(&staging).is_ok_and(|mut copies| copies.next().is_some())
    {
        return;
    }
    if protected_paths(state)
        .iter()
        .any(|path| contains(&staging, path))
    {
        tracing::warn!("a pasta das cópias temporárias contém uma pasta de packs e ficou");
        return;
    }
    let discarded = cache.join(format!("{DISCARDED}{}", OperationId::new()));
    if let Err(error) = fs::rename(&staging, &discarded) {
        tracing::warn!(%error, "cópias temporárias antigas não apagadas; ficam para a próxima abertura");
    }
}

/// Apaga as pastas de `parent` cujo nome `is_leftover` reconhece.
fn remove_dirs(parent: &Path, is_leftover: impl Fn(&str) -> bool) {
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => {
            tracing::warn!(%error, dir = %parent.display(), "sobras não procuradas");
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_name().to_str().is_some_and(&is_leftover) || !is_real_dir(&path) {
            continue;
        }
        match fs::remove_dir_all(&path) {
            Ok(()) => tracing::info!(dir = %path.display(), "sobra apagada"),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(%error, dir = %path.display(), "sobra não apagada; fica para a próxima abertura");
            }
        }
    }
}

/// O pack que ia nascer em `.warden-creating-<id>`; só o nome exato que o Warden usa.
fn creating_id(name: &str) -> Option<PackId> {
    let text = name.strip_prefix(CREATING)?;
    let id: PackId = text.parse().ok()?;
    (id.to_string() == text).then_some(id)
}

/// Se o identificador, que guarda a hora em que nasceu, tem mais de [`CREATING_MIN_AGE`].
fn is_old(id: PackId, now: SystemTime) -> bool {
    let born = UNIX_EPOCH + Duration::from_millis(id.as_ulid().timestamp_ms());
    now.duration_since(born)
        .is_ok_and(|age| age > CREATING_MIN_AGE)
}

/// Pasta de verdade: link simbólico e junção não contam.
fn is_real_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|item| item.is_dir())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::state::tests::test_state;

    fn write(path: PathBuf) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    fn clean(state: &AppState) {
        if let Some(thread) = start(state) {
            thread.join().unwrap();
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn copias_de_um_fechamento_no_meio_somem_ao_abrir() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cache = state.paths.cache_dir();
        write(cache.join("staging/01J/pack.toml"));
        write(cache.join("staging-descarte-de-antes/01H/pack.toml"));
        write(cache.join("downloads/a.jar"));
        write(cache.join("tmp/b"));

        let thread = start(&state).unwrap();
        // Já sem as cópias antigas: uma operação que comece agora usa uma pasta nova.
        assert!(!cache.join("staging").exists());
        write(cache.join("staging/nova/pack.toml"));
        thread.join().unwrap();

        assert!(cache.join("staging/nova/pack.toml").exists());
        assert!(cache.join("downloads/a.jar").exists());
        assert!(cache.join("tmp/b").exists());
        assert!(!names(&cache).iter().any(|name| name.contains("descarte")));
    }

    #[test]
    fn pasta_de_um_pack_da_lista_nunca_e_apagada_com_as_copias() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let pack = state.paths.cache_dir().join("staging/meu-pack");
        write(pack.join("pack.toml"));
        state.packs.insert(record(PackId::new(), &pack)).unwrap();
        clean(&state);
        assert!(pack.join("pack.toml").exists());
    }

    #[test]
    fn pack_que_nao_terminou_de_ser_criado_some_e_o_resto_fica() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let packs = state.paths.default_packs_dir().to_path_buf();
        let registered: PackId = "01J9ZQ0000000000000000000B".parse().unwrap();
        state
            .packs
            .insert(record(registered, &packs.join("registrado")))
            .unwrap();
        let recent = format!(".warden-creating-{}", PackId::new());
        let kept = [
            // De um pack da lista, de agora há pouco, com outro nome e fora do formato.
            ".warden-creating-01J9ZQ0000000000000000000B",
            recent.as_str(),
            ".warden-creating-x",
            ".warden-creating-01j9zq0000000000000000000c",
            ".warden-restore-01J9ZQ0000000000000000000A.warden-tmp",
            "Meu pack",
        ];
        for name in kept {
            write(packs.join(name).join("pack.toml"));
        }
        let leftover = packs.join(".warden-creating-01J9ZQ0000000000000000000A");
        write(leftover.join("mods/a.pw.toml"));

        clean(&state);

        assert!(!leftover.exists());
        for name in kept {
            assert!(packs.join(name).join("pack.toml").exists(), "{name}");
        }
    }

    // Sem a lista inteira, uma pasta pode ser de um pack que saiu dela.
    #[test]
    fn com_a_lista_recuperada_nada_e_apagado() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path().join("config/packs.json"));
        let state = test_state(dir.path());
        assert!(state.packs.recovery().is_some());
        let copy = state.paths.cache_dir().join("staging/01J/pack.toml");
        write(copy.clone());
        assert!(start(&state).is_none());
        assert!(copy.exists());
    }

    #[cfg(unix)]
    #[test]
    fn link_no_lugar_das_copias_nao_e_seguido() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let outside = dir.path().join("fora");
        write(outside.join("01J/a"));
        let cache = state.paths.cache_dir();
        std::os::unix::fs::symlink(&outside, cache.join("staging")).unwrap();
        std::os::unix::fs::symlink(&outside, cache.join("staging-descarte-x")).unwrap();
        clean(&state);
        assert!(outside.join("01J/a").exists());
    }

    fn record(id: PackId, path: &Path) -> warden_project::registry::PackRecord {
        warden_project::registry::PackRecord {
            id,
            name: "Pack".to_owned(),
            path: path.to_path_buf(),
            last_test: None,
            extra: std::collections::BTreeMap::new(),
        }
    }
}
