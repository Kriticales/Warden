//! Comandos sem rede: casos do pacote `conferir-comandos-sem-rede`.
//!
//! Cada caso roda o comando até o fim com a rede presa e confere o que ele fez: um comando que
//! desistisse antes do trabalho não provaria nada. O pack tem mods do Modrinth sem jar, os caches
//! estão vazios e há uma chave da CurseForge: quem quisesse consultar teria o que consultar.

use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::Arc;

use tempfile::TempDir;
use warden_core::{CancellationToken, PackId};
use warden_project::optional::OptionSettings;
use warden_project::side::SideChoice;
use warden_project::transaction::PackTransaction;
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion};

use super::setup;
use crate::commands::inventory::pack_root;
use crate::commands::{inventory, item_options};
use crate::error::AppError;
use crate::lock_rule_tests::gate::NetGate;
use crate::lock_rule_tests::support::{packwiz, save_curseforge_key};
use crate::lock_rule_tests::templates::{Failure, no_network};
use crate::state::AppState;

type Setup = (TempDir, NetGate, Arc<AppState>, PackId);

const MOD: &str = "mods/mod-0.pw.toml";
const CONFIG: &str = "config/vale-server.toml";
const SAVED: &str = "a = 1\n";

/// Um pack com `mods` mods do Modrinth, a config [`CONFIG`] e a versão 1.0.0 salva.
async fn pack_with_history(mods: usize) -> Setup {
    let setup = setup(mods).await;
    let (_, _, state, pack) = &setup;
    save_curseforge_key(state);
    let root = root(state, *pack);
    let identity = Identity::for_pack("Autor", None);
    let when = Moment::now_utc();
    let repo = PackRepo::init(&root, InitialPoint::Created, &identity, when).unwrap();
    let mut transaction = PackTransaction::new(root);
    transaction.write(CONFIG, SAVED.into()).unwrap();
    transaction
        .commit(&packwiz(state), &CancellationToken::new())
        .await
        .unwrap();
    repo.save_version(&SaveVersion {
        version: "1.0.0",
        tag_message: "## 1.0.0\n",
        identity: &identity,
        when,
        mark_final: false,
    })
    .unwrap();
    setup
}

fn root(state: &AppState, pack: PackId) -> PathBuf {
    pack_root(state, pack).unwrap()
}

fn read(state: &AppState, pack: PackId, path: &str) -> String {
    std::fs::read_to_string(root(state, pack).join(path)).unwrap()
}

/// Molde B no comando que `command` monta com o estado e o pack. Devolve o que ele devolveu.
async fn without_network<T: Debug + Send + 'static, F>(
    (_, gate, state, pack): &Setup,
    command: impl FnOnce(Arc<AppState>, PackId) -> F,
) -> Result<T, Failure>
where
    F: Future<Output = Result<T, AppError>> + Send + 'static,
{
    let command = command(Arc::clone(state), *pack);
    Ok(no_network(gate, *pack, command).await?.unwrap())
}

// Itens.

pub(crate) async fn set_side() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let changed = without_network(&setup, |state, pack| async move {
        let cli = packwiz(&state);
        inventory::set_side_impl(&state, &cli, pack, &[MOD.into()], SideChoice::Client).await
    })
    .await?;
    assert_eq!(changed, [MOD]);
    assert!(read(&setup.2, setup.3, MOD).contains("side = \"client\""));
    Ok(())
}

pub(crate) async fn set_pinned() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let changed = without_network(&setup, |state, pack| async move {
        let cli = packwiz(&state);
        item_options::set_pinned_impl(&state, &cli, pack, &[MOD.into()], true).await
    })
    .await?;
    assert_eq!(changed, [MOD]);
    assert!(read(&setup.2, setup.3, MOD).contains("pin = true"));
    Ok(())
}

pub(crate) async fn set_optional() -> Result<(), Failure> {
    let setup = pack_with_history(1).await;
    let changed = without_network(&setup, |state, pack| async move {
        let cli = packwiz(&state);
        let settings = OptionSettings {
            description: "Só se quiser".into(),
            default: false,
        };
        item_options::set_optional_impl(&state, &cli, pack, MOD, Some(&settings)).await
    })
    .await?;
    assert_eq!(changed, [MOD]);
    assert!(read(&setup.2, setup.3, MOD).contains("optional = true"));
    Ok(())
}

/// Dois mods: a remoção cria também o ponto de segurança. Estão na versão salva, então nenhum
/// vai para a Lixeira do sistema.
pub(crate) async fn remove_items() -> Result<(), Failure> {
    let setup = pack_with_history(2).await;
    let mods = [MOD.to_owned(), "mods/mod-1.pw.toml".to_owned()];
    let wanted = mods.clone();
    let removed = without_network(&setup, |state, pack| async move {
        inventory::remove_impl(&state, &packwiz(&state), pack, &wanted).await
    })
    .await?;
    assert_eq!(removed, mods);
    let root = root(&setup.2, setup.3);
    assert!(mods.iter().all(|path| !root.join(path).exists()));
    let points = PackRepo::open(&root).unwrap().safety_points().unwrap();
    assert_eq!(points.len(), 1);
    Ok(())
}

mod tests {
    #[tokio::test]
    async fn mudar_o_lado_nao_usa_a_rede() {
        super::set_side().await.unwrap();
    }

    #[tokio::test]
    async fn fixar_a_versao_nao_usa_a_rede() {
        super::set_pinned().await.unwrap();
    }

    #[tokio::test]
    async fn marcar_como_opcional_nao_usa_a_rede() {
        super::set_optional().await.unwrap();
    }

    #[tokio::test]
    async fn remover_mods_nao_usa_a_rede() {
        super::remove_items().await.unwrap();
    }
}
