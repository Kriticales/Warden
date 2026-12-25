//! Materialização e a trava do pack (ADR-0078): os downloads rodam em tarefas filhas, que o
//! detector não liga a quem segura a trava; o aviso sai antes de criá-las.

// Nos auxiliares dos testes, `unwrap`, `expect` e `panic!` são a forma idiomática de falhar
// (o `clippy.toml` só os libera dentro das funções `#[test]`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// O detector só existe com `debug_assertions`.
#![cfg(debug_assertions)]

mod conformance_support;

use std::panic::Location;

use conformance_support::{TestMod, TestPack, dirs, materialize_ok, sources, temp_dir};
use warden_core::PackId;
use warden_core::lock_watch::{self, Access};
use warden_instance::MaterializeOptions;
use wiremock::MockServer;

fn whats(pack: PackId) -> Vec<String> {
    lock_watch::violations_of(pack)
        .into_iter()
        .map(|violation| violation.what)
        .collect()
}

#[tokio::test]
async fn avisa_so_quando_ha_o_que_baixar() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = TestPack::default().with_mod(TestMod::new("lithium"));
    pack.serve(&server).await;
    let root = dir.path().join("pack");
    pack.write_to(&root, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let options = MaterializeOptions::default();

    let downloading = PackId::new();
    let hold = lock_watch::hold(downloading, Access::Read, Location::caller());
    let first = materialize_ok(&sources, &root, &dirs(&dir.path().join("a")), &options).await;
    drop(hold);
    assert_eq!(first.downloaded, 1);
    assert_eq!(whats(downloading), ["instance.downloads"]);

    // Tudo no cache: copiar com a trava na mão pode.
    let cached = PackId::new();
    let _hold = lock_watch::hold(cached, Access::Read, Location::caller());
    let second = materialize_ok(&sources, &root, &dirs(&dir.path().join("b")), &options).await;
    assert_eq!((second.written, second.downloaded), (1, 0));
    assert_eq!(whats(cached), Vec::<String>::new());
}
