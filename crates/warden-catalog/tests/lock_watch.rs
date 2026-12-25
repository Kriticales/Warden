//! Catálogo e a trava do pack (ADR-0078): as listas e o JSON da versão avisam o detector antes de
//! olhar o cache.

// Nos auxiliares dos testes, `unwrap`, `expect` e `panic!` são a forma idiomática de falhar
// (o `clippy.toml` só os libera dentro das funções `#[test]`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// O detector só existe com `debug_assertions`.
#![cfg(debug_assertions)]

use std::panic::Location;

use warden_catalog::{Catalog, CatalogCache, Endpoints, Refresh};
use warden_core::PackId;
use warden_core::lock_watch::{self, Access};
use warden_http::{HttpClient, HttpConfig};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// As etapas acusadas para o pack, sem o servidor (esse aviso é da `warden-http`).
fn steps(pack: PackId) -> Vec<String> {
    lock_watch::violations_of(pack)
        .into_iter()
        .map(|violation| violation.what)
        .filter(|what| what.starts_with("catalog."))
        .collect()
}

#[tokio::test]
async fn avisa_antes_do_cache_que_responde_sozinho() {
    let server = MockServer::start().await;
    for (route, body) in [
        (
            "/mc/game/version_manifest_v2.json",
            &include_bytes!("fixtures/http/2026-10-05-mojang-version_manifest_v2.json")[..],
        ),
        (
            "/v1/packages/ed5d8789ed29872ea2ef1c348302b0c55e3f3468/1.7.10.json",
            &include_bytes!("fixtures/http/2026-10-05-mojang-1.7.10.json")[..],
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(route))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .expect(1)
            .mount(&server)
            .await;
    }
    let catalog = Catalog::with_endpoints(
        HttpClient::new(HttpConfig::for_version("1")).unwrap(),
        Endpoints::single(&server.uri()).unwrap(),
        CatalogCache::in_memory(None).unwrap(),
    );
    catalog.version_json("1.7.10", None).await.unwrap();

    let lists = PackId::new();
    let hold = lock_watch::hold(lists, Access::Read, Location::caller());
    catalog
        .minecraft_versions(Refresh::IfStale, None)
        .await
        .unwrap();
    drop(hold);
    assert_eq!(steps(lists), ["catalog.list"]);

    let version = PackId::new();
    let _hold = lock_watch::hold(version, Access::Read, Location::caller());
    catalog.version_json("1.7.10", None).await.unwrap();
    assert_eq!(steps(version), ["catalog.version_json", "catalog.list"]);
}
