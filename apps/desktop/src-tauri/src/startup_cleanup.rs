//! Limpeza do que sobrou de um fechamento no meio, ao abrir o app (ARCHITECTURE §13).
//!
//! - `cache/staging/` (cópias temporárias de exportação, publicação e importação) e
//!   `cache/links/` (downloads por link que não foram adicionados): o que há dentro ao abrir é
//!   anotado na hora (nada o usa ainda) e apagado em segundo plano; o de operações novas tem
//!   outro nome e não entra.
//! - `.warden-creating-<id>` na pasta padrão dos packs: um pack que não terminou de ser criado ou
//!   importado.
//!
//! Só pastas de verdade são apagadas (link simbólico e junção ficam), nunca a que é ou contém a
//! pasta de um pack da lista. Uma falha só vira aviso nos registros: a limpeza nunca impede o app
//! de abrir.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use warden_core::PackId;

use crate::commands::packs::create_defaults;
use crate::commands::storage::{contains, protected_paths};
use crate::state::AppState;

/// Pastas do cache cujo conteúdo não sobrevive a um fechamento.
const TEMPORARY: [&str; 2] = ["staging", "links"];
/// Começo do nome da pasta onde um pack é montado (`warden-project::create`,
/// `warden-import::apply`).
const CREATING: &str = ".warden-creating-";
/// Idade mínima de uma `.warden-creating-<id>` para ser sobra. A pasta padrão dos packs pode ser
/// sincronizada ou de rede, com outro computador criando um pack nela agora.
const CREATING_MIN_AGE: Duration = Duration::from_hours(24);

/// Começa a limpeza. Chamar logo depois de abrir o estado, antes de qualquer operação poder criar
/// uma cópia. Devolve a thread que apaga (`None`: não há o que fazer).
///
/// Não faz nada se a lista de packs foi recuperada nesta abertura: os packs que saíram dela ainda
/// não tiveram a chance de voltar. É só nesta: a cópia da lista estragada fica guardada para
/// sempre, e esperar por ela deixaria as sobras se acumularem.
pub(crate) fn start(state: &AppState) -> Option<JoinHandle<()>> {
    if state.packs.recovery().is_some() {
        return None;
    }
    let temporary: Vec<(PathBuf, Vec<PathBuf>)> = TEMPORARY
        .iter()
        .map(|name| state.paths.cache_dir().join(name))
        .filter(|parent| is_real_dir(parent))
        .map(|parent| {
            let copies = real_dirs(&parent);
            (parent, copies)
        })
        .filter(|(_, copies)| !copies.is_empty())
        .collect();
    let packs_dir = create_defaults(state).packs_dir;
    let registered: HashSet<PackId> = state.packs.records().iter().map(|pack| pack.id).collect();
    let protected = protected_paths(state);
    let now = SystemTime::now();
    // Na thread fica tudo o que toca na pasta dos packs ou na de um pack: ela pode ser de rede, e a
    // janela não espera por isso.
    let thread = std::thread::Builder::new()
        .name("startup-cleanup".to_owned())
        .spawn(move || {
            for (parent, copies) in &temporary {
                if holds_any(parent, &protected) {
                    tracing::warn!(dir = %parent.display(), "contém uma pasta de packs e ficou");
                } else {
                    remove_dirs(copies, &protected);
                }
            }
            let mut unfinished = real_dirs(&packs_dir);
            unfinished.retain(|dir| {
                creating_id(dir).is_some_and(|id| !registered.contains(&id) && is_old(id, now))
            });
            remove_dirs(&unfinished, &protected);
        });
    match thread {
        Ok(thread) => Some(thread),
        Err(error) => {
            tracing::warn!(%error, "limpeza ao abrir não começou");
            None
        }
    }
}

/// As pastas de verdade dentro de `parent`; nenhuma se ela não existe.
fn real_dirs(parent: &Path) -> Vec<PathBuf> {
    match fs::read_dir(parent) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| is_real_dir(path))
            .collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            tracing::warn!(%error, dir = %parent.display(), "sobras não procuradas");
            Vec::new()
        }
    }
}

/// Se `dir` é ou contém uma das pastas `protected`.
fn holds_any(dir: &Path, protected: &[PathBuf]) -> bool {
    protected.iter().any(|path| contains(dir, path))
}

/// Apaga `dirs`, menos a que é ou contém uma das pastas `protected`: o id no nome não basta, porque
/// uma pasta aberta por "Abrir ou importar…" pode estar na lista com outro.
fn remove_dirs(dirs: &[PathBuf], protected: &[PathBuf]) {
    for dir in dirs {
        if holds_any(dir, protected) {
            tracing::warn!(dir = %dir.display(), "sobra é de um pack da lista e ficou");
            continue;
        }
        match fs::remove_dir_all(dir) {
            Ok(()) => tracing::info!(dir = %dir.display(), "sobra apagada"),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(%error, dir = %dir.display(), "sobra não apagada; fica para a próxima abertura");
            }
        }
    }
}

/// O pack que ia nascer em `.warden-creating-<id>`; só o nome exato que o Warden usa.
fn creating_id(dir: &Path) -> Option<PackId> {
    let text = dir.file_name()?.to_str()?.strip_prefix(CREATING)?;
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
        write(cache.join("downloads/a.jar"));
        write(cache.join("tmp/b"));

        let thread = start(&state).unwrap();
        // Uma operação que comece com a limpeza em andamento não perde a cópia dela.
        write(cache.join("staging/nova/pack.toml"));
        thread.join().unwrap();

        assert_eq!(names(&cache.join("staging")), ["nova"]);
        assert!(cache.join("staging/nova/pack.toml").exists());
        assert!(cache.join("downloads/a.jar").exists());
        assert!(cache.join("tmp/b").exists());
    }

    /// pa-34: o download por link cortado some ao abrir, sem esperar outro download por link.
    #[test]
    fn download_por_link_cortado_some_ao_abrir() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let cache = state.paths.cache_dir();
        write(cache.join("links/01J/x.jar"));

        let thread = start(&state);
        // Um download que comece com a limpeza em andamento não perde o arquivo dele.
        write(cache.join("links/novo/y.jar"));
        if let Some(thread) = thread {
            thread.join().unwrap();
        }

        assert_eq!(names(&cache.join("links")), ["novo"]);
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

    // Uma `.warden-creating-<id>` aberta por "Abrir ou importar…" sem `project.toml` legível entra
    // na lista com outro id: o nome da pasta não diz de quem ela é.
    #[test]
    fn pack_da_lista_com_id_diferente_do_nome_da_pasta_fica() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let packs = state.paths.default_packs_dir().to_path_buf();
        let pack = packs.join(".warden-creating-01J9ZQ0000000000000000000A");
        write(pack.join("pack.toml"));
        state.packs.insert(record(PackId::new(), &pack)).unwrap();
        let leftover = packs.join(".warden-creating-01J9ZQ0000000000000000000B");
        write(leftover.join("pack.toml"));

        clean(&state);

        assert!(pack.join("pack.toml").exists());
        assert!(!leftover.exists());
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
        clean(&state);
        assert!(outside.join("01J/a").exists());

        fs::remove_file(cache.join("staging")).unwrap();
        fs::create_dir(cache.join("staging")).unwrap();
        std::os::unix::fs::symlink(&outside, cache.join("staging/01J")).unwrap();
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
