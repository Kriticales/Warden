//! Cliente do Modrinth e a trava do pack (ADR-0078): cada método que pode usar a rede avisa o
//! detector antes de olhar o cache.

// Nos auxiliares dos testes, `unwrap`, `expect` e `panic!` são a forma idiomática de falhar
// (o `clippy.toml` só os libera dentro das funções `#[test]`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// O detector só existe com `debug_assertions`.
#![cfg(debug_assertions)]

use std::panic::Location;

use warden_core::lock_watch::{self, Access};
use warden_core::{CancellationToken, PackId};
use warden_http::{HttpClient, HttpConfig};
use warden_modrinth::{
    HashAlgorithm, MetadataCache, ModrinthClient, SearchQuery, UpdateFilter, VersionFilter,
};

/// Cliente sem servidor nenhum: o teste não usa a rede.
fn client() -> ModrinthClient {
    let http = HttpClient::new(HttpConfig::for_version("1")).unwrap();
    let cache = MetadataCache::in_memory(None).unwrap();
    ModrinthClient::with_base_url(http, "http://127.0.0.1:1/v2", Some(cache)).unwrap()
}

/// As etapas acusadas para o pack, sem o servidor (esse aviso é da `warden-http`).
fn steps(pack: PackId) -> Vec<String> {
    lock_watch::violations_of(pack)
        .into_iter()
        .map(|violation| violation.what)
        .filter(|what| what.starts_with("modrinth."))
        .collect()
}

#[tokio::test]
async fn avisa_antes_do_cache_que_responde_sozinho() {
    let client = client();
    let raw = include_str!("fixtures/http/2026-10-04-project-sodium.json");
    let project = serde_json::from_str(raw).unwrap();
    let cache = client.cache().unwrap();
    cache
        .put_projects(vec![(project, raw.to_string())])
        .await
        .unwrap();
    let pack = PackId::new();
    let _hold = lock_watch::hold(pack, Access::Read, Location::caller());

    client.project("sodium", None).await.unwrap();
    let ids = ["AANobbMI".to_owned()];
    assert_eq!(client.projects(&ids, None).await.unwrap().len(), 1);

    assert_eq!(client.request_count(), 0, "o cache não respondeu sozinho");
    assert_eq!(steps(pack), ["modrinth.project", "modrinth.projects"]);
}

#[tokio::test]
async fn lista_vazia_nao_espera_a_rede() {
    let client = client();
    let pack = PackId::new();
    let _hold = lock_watch::hold(pack, Access::Read, Location::caller());
    client.projects(&[], None).await.unwrap();
    client.versions(&[], None).await.unwrap();
    client
        .version_files(&[], HashAlgorithm::Sha1, None)
        .await
        .unwrap();
    client
        .version_files_update(&[], HashAlgorithm::Sha1, &UpdateFilter::default(), None)
        .await
        .unwrap();
    assert_eq!(lock_watch::violations_of(pack), []);
}

/// Com o pedido já cancelado, nenhum método chega à rede; todos avisam.
#[tokio::test]
async fn todo_metodo_com_rede_avisa() {
    let client = client();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let cancel = Some(&cancel);
    let ids = ["AANobbMI".to_owned()];
    let sha1 = HashAlgorithm::Sha1;
    let filter = UpdateFilter::default();
    let pack = PackId::new();
    let _hold = lock_watch::hold(pack, Access::Write, Location::caller());

    let query = SearchQuery::new("sodium");
    client.search(&query, cancel).await.unwrap_err();
    client.project(&ids[0], cancel).await.unwrap_err();
    client.projects(&ids, cancel).await.unwrap_err();
    let versions = VersionFilter::default();
    client
        .project_versions(&ids[0], &versions, cancel)
        .await
        .unwrap_err();
    client.version(&ids[0], cancel).await.unwrap_err();
    client.versions(&ids, cancel).await.unwrap_err();
    client.version_files(&ids, sha1, cancel).await.unwrap_err();
    client
        .version_files_update(&ids, sha1, &filter, cancel)
        .await
        .unwrap_err();
    client.loaders(cancel).await.unwrap_err();
    client.game_versions(cancel).await.unwrap_err();
    client.categories(cancel).await.unwrap_err();

    assert_eq!(
        steps(pack),
        [
            "modrinth.search",
            "modrinth.project",
            "modrinth.projects",
            "modrinth.project_versions",
            "modrinth.version",
            "modrinth.versions",
            "modrinth.version_files",
            "modrinth.version_files_update",
            "modrinth.loader",
            "modrinth.game_version",
            "modrinth.category",
        ]
    );
}
