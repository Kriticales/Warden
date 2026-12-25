//! Cliente da CurseForge e a trava do pack (ADR-0078): cada método que pode usar a rede avisa o
//! detector depois de conferir a chave (sem ela não há rede) e antes de olhar o cache.

// Nos auxiliares dos testes, `unwrap`, `expect` e `panic!` são a forma idiomática de falhar
// (o `clippy.toml` só os libera dentro das funções `#[test]`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// O detector só existe com `debug_assertions`.
#![cfg(debug_assertions)]

mod common;

use std::panic::Location;

use common::{JEI, data, file, project, setup, setup_with_key};
use warden_core::lock_watch::{self, Access};
use warden_core::{CancellationToken, PackId};
use warden_curseforge::{File, FilesQuery, SearchQuery};
use wiremock::Mock;
use wiremock::matchers::path;

/// As etapas acusadas para o pack, sem o servidor (esse aviso é da `warden-http`).
fn steps(pack: PackId) -> Vec<String> {
    lock_watch::violations_of(pack)
        .into_iter()
        .map(|violation| violation.what)
        .filter(|what| what.starts_with("curseforge."))
        .collect()
}

#[tokio::test]
async fn avisa_antes_do_cache_que_responde_sozinho() {
    let s = setup().await;
    Mock::given(path(format!("/v1/mods/{JEI}")))
        .respond_with(data(project(JEI, "jei", "JEI", true, vec![])))
        .expect(1)
        .mount(&s.server)
        .await;
    Mock::given(path(format!("/v1/mods/{JEI}/files/7")))
        .respond_with(data(file(JEI, 7, "jei.jar", None)))
        .expect(1)
        .mount(&s.server)
        .await;
    s.client.project(JEI, None).await.unwrap();
    s.client.file(JEI, 7, None).await.unwrap();
    let pack = PackId::new();
    let _hold = lock_watch::hold(pack, Access::Read, Location::caller());

    s.client.project(JEI, None).await.unwrap();
    s.client.projects(&[JEI], None).await.unwrap();
    s.client.file(JEI, 7, None).await.unwrap();
    s.client.files_by_id(&[7], None).await.unwrap();

    assert_eq!(s.client.request_count(), 2, "o cache não respondeu sozinho");
    assert_eq!(
        steps(pack),
        [
            "curseforge.project",
            "curseforge.projects",
            "curseforge.file",
            "curseforge.files_by_id",
        ]
    );
}

#[tokio::test]
async fn sem_chave_ou_com_lista_vazia_nao_espera_a_rede() {
    let pack = PackId::new();
    let _hold = lock_watch::hold(pack, Access::Read, Location::caller());
    let without_key = setup_with_key(None).await.client;
    without_key.project(JEI, None).await.unwrap_err();
    without_key.projects(&[JEI], None).await.unwrap_err();
    without_key.classes(None).await.unwrap_err();
    let client = setup().await.client;
    client.projects(&[], None).await.unwrap();
    client.files_by_id(&[], None).await.unwrap();
    client.fingerprints(&[], None).await.unwrap();
    client.distribution(&[], None).await.unwrap();
    assert_eq!(lock_watch::violations_of(pack), []);
}

/// Com o pedido já cancelado, nenhum método chega à rede; todos avisam.
#[tokio::test]
async fn todo_metodo_com_rede_avisa() {
    let client = setup().await.client;
    let cancel = CancellationToken::new();
    cancel.cancel();
    let cancel = Some(&cancel);
    let pack = PackId::new();
    let _hold = lock_watch::hold(pack, Access::Write, Location::caller());

    client.check_key(cancel).await.unwrap_err();
    let query = SearchQuery::new("jei");
    client.search(&query, cancel).await.unwrap_err();
    client.project(JEI, cancel).await.unwrap_err();
    client.projects(&[JEI], cancel).await.unwrap_err();
    client.description(JEI, cancel).await.unwrap_err();
    let files = FilesQuery::default();
    client.files(JEI, &files, cancel).await.unwrap_err();
    client.file(JEI, 7, cancel).await.unwrap_err();
    client.file_changelog(JEI, 7, cancel).await.unwrap_err();
    client.files_by_id(&[7], cancel).await.unwrap_err();
    client.download_url(JEI, 7, cancel).await.unwrap_err();
    client.fingerprints(&[7], cancel).await.unwrap_err();
    client.categories(None, cancel).await.unwrap_err();
    client.classes(cancel).await.unwrap_err();
    assert_eq!(
        steps(pack),
        [
            "curseforge.check_key",
            "curseforge.search",
            "curseforge.project",
            "curseforge.projects",
            "curseforge.description",
            "curseforge.files",
            "curseforge.file",
            "curseforge.file_changelog",
            "curseforge.files_by_id",
            "curseforge.download_url",
            "curseforge.fingerprints",
            "curseforge.categories",
            "curseforge.classes",
        ]
    );
}

/// `download_request` só usa a rede no arquivo bloqueado, para achar a página dele.
#[tokio::test]
async fn pedido_de_download_so_avisa_no_arquivo_bloqueado() {
    let client = setup().await.client;
    let cancel = CancellationToken::new();
    cancel.cancel();
    let dir = tempfile::tempdir().unwrap();
    let pack = PackId::new();
    let _hold = lock_watch::hold(pack, Access::Read, Location::caller());
    let allowed: File = serde_json::from_value(file(
        JEI,
        7,
        "jei.jar",
        Some("https://edge.forgecdn.net/jei.jar"),
    ))
    .unwrap();
    client
        .download_request(&allowed, dir.path().join("jei.jar"), Some(&cancel))
        .await
        .unwrap();
    assert_eq!(steps(pack), Vec::<String>::new());
    let blocked: File = serde_json::from_value(file(JEI, 7, "jei.jar", None)).unwrap();
    client
        .download_request(&blocked, dir.path().join("jei.jar"), Some(&cancel))
        .await
        .unwrap_err();
    assert_eq!(steps(pack), ["curseforge.project"]);
}
