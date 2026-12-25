//! Aceite da CurseForge em "Adicionar" (P1-10; SPEC T08): fonte da busca combinada, estados sem
//! chave e chave recusada, o mesmo mod nas duas fontes, dependências e gravação do `.pw.toml`
//! da CurseForge, e o link de arquivo lido pelo packwiz numa cópia do pack.
//!
//! O Modrinth simulado devolve respostas reais gravadas (`warden-modrinth`); a CurseForge
//! simulada é montada aqui, no formato da API (os termos da CurseForge proíbem guardar
//! respostas dela no repositório). Com o sidecar real do packwiz, o pack resultante passa na
//! conformidade (`check_conformance`: um `refresh` não mudaria nada).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use warden_core::CancellationToken;
use warden_curseforge::{CurseforgeClient, SecretString};
use warden_http::{HttpClient, HttpConfig};
use warden_modrinth::{MetadataCache, ModrinthClient};
use warden_packwiz::{
    CurseForgeFile, HashFormat, IndexEntry, Loader, Metafile, PackIndex, PackManifest, Side,
};
use warden_packwiz_cli::{Packwiz, RunContext, check_conformance};
use warden_project::add::curseforge::CurseforgeAdd;
use warden_project::add::modrinth::ModrinthAdd;
use warden_project::add::plan::{AddPlan, AddPlanRequest, NodeRole, add_plan};
use warden_project::add::{
    AddApplyRequest, AddChoice, AddSource, AddSources, ApplyItem, ChannelPolicy, SideNote,
    SourceProject, add_apply,
};
use warden_project::search::curseforge::CurseforgeSearch;
use warden_project::search::modrinth::ModrinthSearch;
use warden_project::search::{
    ActiveSource, InstalledKeys, PackTarget, ProjectKind, SearchPage, SearchRequest, SearchSort,
    SourceFilter, SourceId, SourceWarningReason, project_versions, search,
};
use warden_project::side::SideChoice;
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const MODRINTH_FIXTURES: &str = "../warden-modrinth/tests/fixtures/http";
const KEY: &str = "$2a$10$chaveFalsaDoWardenParaTestes0123456789abcdefghijkl";

const MODRINTH_SODIUM: &str = "AANobbMI";
/// Sodium na CurseForge (mesmo autor e mesmo slug do Modrinth).
const CF_SODIUM: u64 = 394_468;
/// SHA-1 do arquivo estável do Sodium para Fabric 1.21.1 no Modrinth (`SMxNOGZ6`).
const SODIUM_SHA1: &str = "003c114c85ca88ef3362e018deb6aca0c682d6a1";
/// Mod que só existe na CurseForge, e a biblioteca obrigatória dele.
const CF_ONLY: u64 = 900_001;
const CF_LIB: u64 = 900_002;
/// Mod com a distribuição por terceiros bloqueada.
const CF_BLOCKED: u64 = 900_003;

fn modrinth_fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MODRINTH_FIXTURES)
        .join(format!("2026-10-04-{name}.json"));
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn binary() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "packwiz-x86_64-pc-windows-msvc.exe"
    } else {
        "packwiz-x86_64-unknown-linux-gnu"
    };
    let path = std::env::var_os("WARDEN_PACKWIZ_BIN").map_or_else(
        || {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../apps/desktop/src-tauri/binaries")
                .join(name)
        },
        PathBuf::from,
    );
    if path.is_file() {
        Some(path)
    } else {
        assert_ne!(
            std::env::var_os("WARDEN_REQUIRE_EXTERNALS").as_deref(),
            Some(std::ffi::OsStr::new("1")),
            "sidecar packwiz ausente"
        );
        None
    }
}

fn packwiz(root: &Path) -> Option<Packwiz> {
    Some(Packwiz::new(
        binary()?,
        root.join(".packwiz-cache"),
        root.join(".packwiz-config.toml"),
    ))
}

fn write(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

/// Pack vazio do loader dado.
fn pack(root: &Path, minecraft: &str, loader: Loader) {
    let mut manifest = PackManifest::new("Teste", minecraft);
    manifest.set_loader_version(loader, "1.0.0");
    write(root, "pack.toml", &manifest.to_toml_string());
    let index = PackIndex {
        hash_format: "sha256".into(),
        files: Vec::new(),
    };
    write(root, "index.toml", &index.to_toml_string());
}

async fn refresh(root: &Path) {
    if let Some(cli) = packwiz(root) {
        cli.refresh(root, false, RunContext::new(&CancellationToken::new()))
            .await
            .unwrap();
    }
}

async fn assert_conforming(root: &Path) {
    let Some(cli) = packwiz(root) else { return };
    let staging = tempfile::tempdir().unwrap();
    let report = check_conformance(
        &cli,
        root,
        &staging.path().join("copia"),
        RunContext::new(&CancellationToken::new()),
    )
    .await
    .unwrap();
    assert!(report.is_conforming(), "{:#?}", report.differences);
}

fn http() -> HttpClient {
    let mut config = HttpConfig::for_version("1");
    config.max_retries = 0;
    HttpClient::new(config).unwrap()
}

// --- A CurseForge simulada --------------------------------------------------------------

/// Versão do Minecraft e loader de um arquivo simulado: nome no `gameVersions` e o tipo da
/// CurseForge (1 Forge, 4 Fabric).
#[derive(Clone, Copy)]
struct On {
    minecraft: &'static str,
    loader: &'static str,
    loader_type: u32,
}

const FABRIC_1_21_1: On = On {
    minecraft: "1.21.1",
    loader: "Fabric",
    loader_type: 4,
};
const FORGE_1_20_1: On = On {
    minecraft: "1.20.1",
    loader: "Forge",
    loader_type: 1,
};
const FORGE_1_7_10: On = On {
    minecraft: "1.7.10",
    loader: "Forge",
    loader_type: 1,
};
/// Como os arquivos antigos da CurseForge vêm de verdade (o NEI 1.7.10, por exemplo): só a
/// versão do Minecraft em `gameVersions`, sem nenhuma tag de loader.
const SEM_TAG_1_7_10: On = On {
    minecraft: "1.7.10",
    loader: "",
    loader_type: 1,
};
const FABRIC_1_7_10: On = On {
    minecraft: "1.7.10",
    loader: "Fabric",
    loader_type: 4,
};

fn cf_file(mod_id: u64, file_id: u64, name: &str, sha1: &str, deps: &[(u64, u32)]) -> Value {
    cf_file_on(FABRIC_1_21_1, mod_id, file_id, name, sha1, deps)
}

fn cf_file_on(
    on: On,
    mod_id: u64,
    file_id: u64,
    name: &str,
    sha1: &str,
    deps: &[(u64, u32)],
) -> Value {
    let (tags, sortable) = if on.loader.is_empty() {
        (
            json!([on.minecraft]),
            json!([{"gameVersionName": on.minecraft, "gameVersion": on.minecraft, "gameVersionTypeId": 5}]),
        )
    } else {
        (
            json!(["Client", on.minecraft, on.loader, "Server"]),
            json!([
                {"gameVersionName": on.minecraft, "gameVersion": on.minecraft, "gameVersionTypeId": 75125},
                {"gameVersionName": on.loader, "gameVersion": "", "gameVersionTypeId": 68441}
            ]),
        )
    };
    json!({
        "id": file_id, "gameId": 432, "modId": mod_id, "isAvailable": true,
        "displayName": name, "fileName": name, "releaseType": 1, "fileStatus": 4,
        "hashes": [{"value": sha1, "algo": 1}],
        "fileDate": "2026-09-19T11:47:57.347Z", "fileLength": 1000, "downloadCount": 7,
        "downloadUrl": format!("https://edge.forgecdn.net/files/{file_id}/{name}"),
        "gameVersions": tags,
        "sortableGameVersions": sortable,
        "dependencies": deps.iter()
            .map(|(id, relation)| json!({"modId": id, "relationType": relation}))
            .collect::<Vec<_>>(),
        "isServerPack": false, "fileFingerprint": file_id
    })
}

fn cf_project(id: u64, slug: &str, name: &str, author: &str, blocked: bool) -> Value {
    cf_project_on(FABRIC_1_21_1, id, slug, name, author, blocked)
}

fn cf_project_on(on: On, id: u64, slug: &str, name: &str, author: &str, blocked: bool) -> Value {
    json!({
        "id": id, "gameId": 432, "name": name, "slug": slug,
        "links": {"websiteUrl": format!("https://www.curseforge.com/minecraft/mc-mods/{slug}")},
        "summary": format!("Resumo de {name}"), "status": 4, "downloadCount": 1_000,
        "classId": 6, "primaryCategoryId": 423, "authors": [{"id": 1, "name": author}],
        "logo": {"thumbnailUrl": "https://media.forgecdn.net/x.png", "url": "https://media.forgecdn.net/x.png"},
        "latestFilesIndexes": [{
            "gameVersion": on.minecraft, "fileId": id * 10, "filename": "a.jar",
            "releaseType": 1, "modLoader": on.loader_type
        }],
        "dateCreated": "2020-01-01T00:00:00Z", "dateModified": "2026-10-01T00:00:00Z",
        "allowModDistribution": !blocked, "isAvailable": true
    })
}

fn cf_projects() -> Vec<Value> {
    vec![
        cf_project(CF_SODIUM, "sodium", "Sodium", "jellysquid3", false),
        cf_project(
            CF_ONLY,
            "mod-so-da-curseforge",
            "Mod Só da CurseForge",
            "Autora",
            false,
        ),
        cf_project(
            CF_LIB,
            "biblioteca-curseforge",
            "Biblioteca da CurseForge",
            "Autora",
            false,
        ),
        cf_project(CF_BLOCKED, "mod-bloqueado", "Mod Bloqueado", "Outro", true),
    ]
}

fn cf_files() -> Vec<Value> {
    vec![
        cf_file(
            CF_SODIUM,
            CF_SODIUM * 10,
            "sodium-fabric-0.6.0+mc1.21.1.jar",
            SODIUM_SHA1,
            &[],
        ),
        cf_file(
            CF_ONLY,
            CF_ONLY * 10,
            "mod-so-da-curseforge-1.0.jar",
            "1111111111111111111111111111111111111111",
            &[(CF_LIB, 3), (CF_BLOCKED, 2)],
        ),
        cf_file(
            CF_LIB,
            CF_LIB * 10,
            "biblioteca-1.0.jar",
            "2222222222222222222222222222222222222222",
            &[],
        ),
        cf_file(
            CF_BLOCKED,
            CF_BLOCKED * 10,
            "mod-bloqueado-1.0.jar",
            "3333333333333333333333333333333333333333",
            &[],
        ),
    ]
}

fn ids_in_body(request: &Request, field: &str) -> Vec<u64> {
    let body: Value = serde_json::from_slice(&request.body).unwrap();
    body[field]
        .as_array()
        .map(|ids| ids.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default()
}

/// Status da CurseForge simulada.
#[derive(Clone, Copy, PartialEq)]
enum Cf {
    Ok,
    ServerError,
    KeyRefused,
}

async fn curseforge_server(behavior: Cf) -> MockServer {
    let server = MockServer::start().await;
    match behavior {
        Cf::ServerError => {
            Mock::given(path_regex("^/v1/.*"))
                .respond_with(ResponseTemplate::new(500))
                .mount(&server)
                .await;
            return server;
        }
        Cf::KeyRefused => {
            Mock::given(path_regex("^/v1/.*"))
                .respond_with(ResponseTemplate::new(403))
                .mount(&server)
                .await;
            return server;
        }
        Cf::Ok => {}
    }
    curseforge_mock(&server, cf_projects(), cf_files()).await;
    server
}

/// A CurseForge simulada com estes projetos e arquivos: a busca (filtrada pelo slug, quando há
/// um, como a API faz), os projetos e os arquivos, em lote e um a um (os do packwiz).
async fn curseforge_mock(server: &MockServer, projects: Vec<Value>, files: Vec<Value>) {
    let all = projects.clone();
    Mock::given(method("GET"))
        .and(path("/v1/mods/search"))
        .respond_with(move |request: &Request| {
            let slug = request
                .url
                .query_pairs()
                .find(|(key, _)| key == "slug")
                .map(|(_, value)| value.into_owned());
            let found: Vec<&Value> = all
                .iter()
                .filter(|project| slug.as_ref().is_none_or(|slug| project["slug"] == slug.as_str()))
                .collect();
            ResponseTemplate::new(200).set_body_json(json!({
                "data": found,
                "pagination": {"index": 0, "pageSize": 20, "resultCount": found.len(), "totalCount": found.len()}
            }))
        })
        .mount(server)
        .await;
    let all = projects.clone();
    Mock::given(method("POST"))
        .and(path("/v1/mods"))
        .respond_with(move |request: &Request| {
            let ids = ids_in_body(request, "modIds");
            let found: Vec<&Value> = all
                .iter()
                .filter(|project| ids.contains(&project["id"].as_u64().unwrap()))
                .collect();
            ResponseTemplate::new(200).set_body_json(json!({ "data": found }))
        })
        .mount(server)
        .await;
    let all = projects;
    Mock::given(method("GET"))
        .and(path_regex(r"^/v1/mods/\d+$"))
        .respond_with(move |request: &Request| {
            let id: u64 = request
                .url
                .path()
                .split('/')
                .nth(3)
                .unwrap()
                .parse()
                .unwrap();
            all.iter().find(|project| project["id"] == id).map_or_else(
                || ResponseTemplate::new(404),
                |project| ResponseTemplate::new(200).set_body_json(json!({ "data": project })),
            )
        })
        .mount(server)
        .await;
    let all = files.clone();
    Mock::given(method("POST"))
        .and(path("/v1/mods/files"))
        .respond_with(move |request: &Request| {
            let ids = ids_in_body(request, "fileIds");
            let found: Vec<&Value> = all
                .iter()
                .filter(|file| ids.contains(&file["id"].as_u64().unwrap()))
                .collect();
            ResponseTemplate::new(200).set_body_json(json!({ "data": found }))
        })
        .mount(server)
        .await;
    let all = files.clone();
    Mock::given(method("GET"))
        .and(path_regex(r"^/v1/mods/\d+/files$"))
        .respond_with(move |request: &Request| {
            let id: u64 = request.url.path().split('/').nth(3).unwrap().parse().unwrap();
            let found: Vec<&Value> = all.iter().filter(|file| file["modId"] == id).collect();
            ResponseTemplate::new(200).set_body_json(json!({
                "data": found,
                "pagination": {"index": 0, "pageSize": 50, "resultCount": found.len(), "totalCount": found.len()}
            }))
        })
        .mount(server)
        .await;
    let all = files;
    Mock::given(method("GET"))
        .and(path_regex(r"^/v1/mods/\d+/files/\d+$"))
        .respond_with(move |request: &Request| {
            let mut parts = request.url.path().split('/');
            let project: u64 = parts.nth(3).unwrap().parse().unwrap();
            let file: u64 = parts.nth(1).unwrap().parse().unwrap();
            all.iter()
                .find(|found| found["modId"] == project && found["id"] == file)
                .map_or_else(
                    || ResponseTemplate::new(404),
                    |found| ResponseTemplate::new(200).set_body_json(json!({ "data": found })),
                )
        })
        .mount(server)
        .await;
}

fn curseforge_client(server: &MockServer, key: Option<&str>) -> CurseforgeClient {
    CurseforgeClient::with_base_url(
        http(),
        &format!("{}/v1", server.uri()),
        key.map(|key| SecretString::from(key.to_owned())),
    )
    .unwrap()
}

// --- O Modrinth simulado ----------------------------------------------------------------

/// Um Modrinth que não acha nada (os mods de Forge dos testes só existem na CurseForge).
async fn modrinth_empty() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "hits": [], "offset": 0, "limit": 20, "total_hits": 0
        })))
        .mount(&server)
        .await;
    server
}

async fn modrinth_server(down: bool) -> MockServer {
    let server = MockServer::start().await;
    if down {
        Mock::given(path_regex("^/v2/.*"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        return server;
    }
    Mock::given(method("GET"))
        .and(path("/v2/search"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(modrinth_fixture("search-sodium-fabric-1.21.1")),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/projects"))
        .respond_with(ResponseTemplate::new(200).set_body_json(modrinth_fixture("projects-3")))
        .mount(&server)
        .await;
    let versions = modrinth_fixture("project-sodium-versions-fabric-1.21.1");
    Mock::given(method("GET"))
        .and(path(format!("/v2/project/{MODRINTH_SODIUM}/version")))
        .respond_with(ResponseTemplate::new(200).set_body_json(&versions))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/versions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&versions))
        .mount(&server)
        .await;
    server
}

fn modrinth_client(server: &MockServer) -> ModrinthClient {
    ModrinthClient::with_base_url(
        http(),
        &format!("{}/v2", server.uri()),
        Some(MetadataCache::in_memory(None).unwrap()),
    )
    .unwrap()
}

// --- Auxiliares de busca e plano --------------------------------------------------------

fn fabric_target(root: &Path) -> PackTarget {
    pack(root, "1.21.1", Loader::Fabric);
    PackTarget::read(root).unwrap()
}

async fn run_search(sources: &[ActiveSource], target: &PackTarget) -> SearchPage {
    search_for(sources, target, "sodium").await
}

async fn search_for(sources: &[ActiveSource], target: &PackTarget, query: &str) -> SearchPage {
    search(
        sources,
        target,
        &InstalledKeys::new(),
        &SearchRequest {
            query: query.into(),
            kind: ProjectKind::Mod,
            sort: SearchSort::Relevance,
            source: SourceFilter::All,
            environment: None,
            include_incompatible: false,
            category: None,
            cursor: None,
        },
        &CancellationToken::new(),
    )
    .await
    .unwrap()
}

fn both(modrinth: &MockServer, curseforge: &MockServer, key: Option<&str>) -> Vec<ActiveSource> {
    vec![
        ActiveSource::Ready(Arc::new(ModrinthSearch::new(modrinth_client(modrinth)))),
        ActiveSource::Ready(Arc::new(CurseforgeSearch::new(curseforge_client(
            curseforge, key,
        )))),
    ]
}

fn add_sources(modrinth: &MockServer, curseforge: &MockServer) -> AddSources {
    AddSources::new()
        .with(Arc::new(ModrinthAdd::new(modrinth_client(modrinth))))
        .with(Arc::new(CurseforgeAdd::new(curseforge_client(
            curseforge,
            Some(KEY),
        ))))
}

fn choice(source: SourceId, project: impl std::fmt::Display) -> AddChoice {
    AddChoice {
        source,
        project_id: format!("{project}"),
        version_id: None,
    }
}

async fn plan_of(sources: &AddSources, root: &Path, items: Vec<AddChoice>) -> AddPlan {
    add_plan(
        root,
        sources,
        ChannelPolicy::default(),
        &AddPlanRequest { items },
        &CancellationToken::new(),
    )
    .await
    .unwrap()
}

fn confirm_default(plan: &AddPlan) -> AddApplyRequest {
    AddApplyRequest {
        items: plan
            .nodes
            .iter()
            .filter(|node| node.role != NodeRole::Optional)
            .map(|node| ApplyItem {
                source: node.source,
                project_id: node.project_id.clone(),
                version_id: node.version_id.clone(),
                side: None,
                replaces: None,
            })
            .collect(),
    }
}

async fn curseforge_requests(server: &MockServer) -> usize {
    server.received_requests().await.unwrap_or_default().len()
}

// --- Busca combinada --------------------------------------------------------------------

/// CA-T08-06: sem chave, só o Modrinth, com o aviso, e nenhuma requisição à CurseForge.
#[tokio::test]
async fn ca_t08_06_sem_chave_so_modrinth_e_nenhuma_requisicao_a_curseforge() {
    let modrinth = modrinth_server(false).await;
    let curseforge = curseforge_server(Cf::Ok).await;
    let temp = tempfile::tempdir().unwrap();
    let target = fabric_target(temp.path());

    // O app deixa a fonte de fora (sem chave): nem o cliente chega a existir.
    let off = [
        ActiveSource::Ready(Arc::new(ModrinthSearch::new(modrinth_client(&modrinth)))),
        ActiveSource::Off(SourceId::Curseforge, SourceWarningReason::KeyMissing),
    ];
    let page = run_search(&off, &target).await;
    assert!(!page.items.is_empty());
    assert!(page.items.iter().all(|item| item.sources.len() == 1));
    assert_eq!(page.sources, [SourceId::Modrinth]);
    assert_eq!(page.warnings.len(), 1);
    assert_eq!(page.warnings[0].source, SourceId::Curseforge);
    assert_eq!(page.warnings[0].reason, SourceWarningReason::KeyMissing);
    assert_eq!(curseforge_requests(&curseforge).await, 0);

    // Mesmo que a fonte estivesse ligada, o cliente sem chave falha antes de qualquer rede.
    let sources = both(&modrinth, &curseforge, None);
    let page = run_search(&sources, &target).await;
    assert_eq!(page.warnings[0].reason, SourceWarningReason::KeyMissing);
    assert_eq!(curseforge_requests(&curseforge).await, 0);
}

/// Chave recusada: o aviso certo, os resultados do Modrinth.
#[tokio::test]
async fn chave_recusada_vira_aviso_de_chave() {
    let modrinth = modrinth_server(false).await;
    let curseforge = curseforge_server(Cf::KeyRefused).await;
    let temp = tempfile::tempdir().unwrap();
    let target = fabric_target(temp.path());
    let page = run_search(&both(&modrinth, &curseforge, Some(KEY)), &target).await;
    assert!(!page.items.is_empty());
    assert_eq!(page.warnings.len(), 1);
    assert_eq!(page.warnings[0].reason, SourceWarningReason::KeyRejected);
    let detail = page.warnings[0].detail.clone().unwrap_or_default();
    assert!(!detail.contains(KEY), "a chave nunca vai para o aviso");
}

/// CA-T08-09: uma fonte com erro não derruba a outra.
#[tokio::test]
async fn ca_t08_09_uma_fonte_com_erro_mostra_a_outra_com_aviso() {
    let temp = tempfile::tempdir().unwrap();
    let target = fabric_target(temp.path());

    let modrinth = modrinth_server(false).await;
    let curseforge = curseforge_server(Cf::ServerError).await;
    let page = run_search(&both(&modrinth, &curseforge, Some(KEY)), &target).await;
    assert!(!page.items.is_empty());
    assert!(page.items.iter().all(|item| item.sources.len() == 1));
    assert_eq!(page.warnings.len(), 1);
    assert_eq!(page.warnings[0].source, SourceId::Curseforge);
    assert_eq!(page.warnings[0].reason, SourceWarningReason::Unavailable);

    let modrinth = modrinth_server(true).await;
    let curseforge = curseforge_server(Cf::Ok).await;
    let page = run_search(&both(&modrinth, &curseforge, Some(KEY)), &target).await;
    assert!(!page.items.is_empty());
    assert!(
        page.items
            .iter()
            .all(|item| item.sources[0].source == SourceId::Curseforge)
    );
    assert_eq!(page.warnings.len(), 1);
    assert_eq!(page.warnings[0].source, SourceId::Modrinth);
    assert_eq!(page.warnings[0].reason, SourceWarningReason::Unavailable);
}

/// CA-T08-08: o mesmo mod nas duas fontes aparece uma vez; o que só a CurseForge tem vem
/// marcado; a distribuição bloqueada vira "Download manual necessário".
#[tokio::test]
async fn ca_t08_08_mesmo_mod_nas_duas_fontes_aparece_uma_vez() {
    let modrinth = modrinth_server(false).await;
    let curseforge = curseforge_server(Cf::Ok).await;
    let temp = tempfile::tempdir().unwrap();
    let target = fabric_target(temp.path());
    let page = run_search(&both(&modrinth, &curseforge, Some(KEY)), &target).await;

    let sodium: Vec<_> = page
        .items
        .iter()
        .filter(|item| item.title == "Sodium")
        .collect();
    assert_eq!(sodium.len(), 1, "{:#?}", page.items);
    let sources: Vec<SourceId> = sodium[0].sources.iter().map(|s| s.source).collect();
    assert_eq!(sources, [SourceId::Modrinth, SourceId::Curseforge]);
    assert_eq!(sodium[0].key, format!("modrinth:{MODRINTH_SODIUM}"));

    let only = page
        .items
        .iter()
        .find(|item| item.key == format!("curseforge:{CF_ONLY}"))
        .unwrap();
    assert_eq!(only.sources.len(), 1);
    assert_eq!(only.sources[0].source, SourceId::Curseforge);
    assert!(!only.manual_download);

    let blocked = page
        .items
        .iter()
        .find(|item| item.key == format!("curseforge:{CF_BLOCKED}"))
        .unwrap();
    assert!(blocked.manual_download);
    assert!(blocked.compatible);

    // A busca pediu os filtros travados do pack à CurseForge: classe, versão e loader.
    let requests = curseforge.received_requests().await.unwrap();
    let query: Vec<(String, String)> = requests
        .iter()
        .find(|request| request.url.path() == "/v1/mods/search")
        .unwrap()
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let param = |name: &str| {
        query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(param("classId"), Some("6"));
    assert_eq!(param("gameVersion"), Some("1.21.1"));
    assert_eq!(param("modLoaderType"), Some("4"));
    assert!(
        requests
            .iter()
            .all(|request| request.headers.get("x-api-key").is_some_and(|k| k == KEY)),
        "toda requisição leva a chave do usuário"
    );
}

/// O seletor de versão traz o SHA-1 de cada fonte: o mesmo arquivo confere nas duas (SPEC T08).
#[tokio::test]
async fn versoes_das_duas_fontes_trazem_o_mesmo_sha1() {
    let modrinth = modrinth_server(false).await;
    let curseforge = curseforge_server(Cf::Ok).await;
    let temp = tempfile::tempdir().unwrap();
    let target = fabric_target(temp.path());
    let sources = add_sources(&modrinth, &curseforge);
    let cancel = CancellationToken::new();
    let from_modrinth = project_versions(
        &sources,
        &target,
        ChannelPolicy::default(),
        SourceId::Modrinth,
        MODRINTH_SODIUM,
        &cancel,
    )
    .await
    .unwrap();
    let from_curseforge = project_versions(
        &sources,
        &target,
        ChannelPolicy::default(),
        SourceId::Curseforge,
        &CF_SODIUM.to_string(),
        &cancel,
    )
    .await
    .unwrap();
    assert_eq!(from_curseforge.versions.len(), 1);
    let default = from_curseforge.default_id.clone().unwrap();
    assert_eq!(default, (CF_SODIUM * 10).to_string());
    let modrinth_default = from_modrinth
        .versions
        .iter()
        .find(|version| Some(&version.id) == from_modrinth.default_id.as_ref())
        .unwrap();
    assert_eq!(modrinth_default.sha1.as_deref(), Some(SODIUM_SHA1));
    assert_eq!(
        from_curseforge.versions[0].sha1.as_deref(),
        Some(SODIUM_SHA1)
    );
}

// --- Plano e gravação -------------------------------------------------------------------

/// CA-T08-08: escolher a fonte CurseForge grava `mode = "metadata:curseforge"`; a Modrinth
/// grava `[update.modrinth]`.
#[tokio::test]
async fn ca_t08_08_cada_fonte_grava_o_seu_metafile() {
    let modrinth = modrinth_server(false).await;
    let curseforge = curseforge_server(Cf::Ok).await;
    let sources = add_sources(&modrinth, &curseforge);

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fabric_target(root);
    refresh(root).await;
    let plan = plan_of(
        &sources,
        root,
        vec![choice(SourceId::Curseforge, CF_SODIUM)],
    )
    .await;
    assert_eq!(plan.nodes.len(), 1);
    let node = &plan.nodes[0];
    assert_eq!(node.source, SourceId::Curseforge);
    assert_eq!(node.version_id, (CF_SODIUM * 10).to_string());
    assert_eq!(node.side, SideChoice::Both);
    assert_eq!(node.side_note, Some(SideNote::Unknown));
    if let Some(cli) = packwiz(root) {
        let result = add_apply(
            root,
            &sources,
            &confirm_default(&plan),
            &cli,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(result.added[0].path, "mods/sodium.pw.toml");
        let text = fs::read_to_string(root.join("mods/sodium.pw.toml")).unwrap();
        assert!(text.contains("mode = \"metadata:curseforge\""), "{text}");
        assert!(text.contains("hash-format = \"sha1\""), "{text}");
        assert!(
            text.contains(&format!("hash = \"{SODIUM_SHA1}\"")),
            "{text}"
        );
        assert!(
            text.contains(&format!("project-id = {CF_SODIUM}")),
            "{text}"
        );
        assert!(text.contains("side = \"both\""), "{text}");
        assert!(!text.contains("[update.modrinth]"), "{text}");
        assert!(!text.contains("https://"), "nenhum endereço da CDN: {text}");
        assert_conforming(root).await;
    }

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fabric_target(root);
    refresh(root).await;
    let plan = plan_of(
        &sources,
        root,
        vec![choice(SourceId::Modrinth, MODRINTH_SODIUM)],
    )
    .await;
    if let Some(cli) = packwiz(root) {
        add_apply(
            root,
            &sources,
            &confirm_default(&plan),
            &cli,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        let text = fs::read_to_string(root.join("mods/sodium.pw.toml")).unwrap();
        assert!(text.contains("[update.modrinth]"), "{text}");
        assert!(!text.contains("metadata:curseforge"), "{text}");
        assert_conforming(root).await;
    }
}

/// O item da CurseForge que o usuário clicou entra, com a dependência obrigatória dele (pela
/// CurseForge) e a opcional de fora; uma gravação, um `refresh`.
#[tokio::test]
async fn mod_so_da_curseforge_entra_com_a_dependencia_obrigatoria() {
    let modrinth = modrinth_server(false).await;
    let curseforge = curseforge_server(Cf::Ok).await;
    let sources = add_sources(&modrinth, &curseforge);
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fabric_target(root);
    refresh(root).await;

    let plan = plan_of(&sources, root, vec![choice(SourceId::Curseforge, CF_ONLY)]).await;
    let role = |id: u64| {
        plan.nodes
            .iter()
            .find(|node| node.project_id == id.to_string())
            .map(|node| node.role)
    };
    assert_eq!(role(CF_ONLY), Some(NodeRole::Chosen));
    assert_eq!(role(CF_LIB), Some(NodeRole::Required));
    assert_eq!(role(CF_BLOCKED), Some(NodeRole::Optional));
    let lib = plan
        .nodes
        .iter()
        .find(|node| node.project_id == CF_LIB.to_string())
        .unwrap();
    assert_eq!(lib.required_by, [format!("curseforge:{CF_ONLY}")]);

    let Some(cli) = packwiz(root) else { return };
    let result = add_apply(
        root,
        &sources,
        &confirm_default(&plan),
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let paths: Vec<&str> = result.added.iter().map(|item| item.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "mods/mod-so-da-curseforge.pw.toml",
            "mods/biblioteca-curseforge.pw.toml"
        ]
    );
    let text = fs::read_to_string(root.join("mods/mod-so-da-curseforge.pw.toml")).unwrap();
    assert!(text.contains("name = \"Mod Só da CurseForge\""), "{text}");
    assert!(text.contains("mode = \"metadata:curseforge\""), "{text}");
    let index = fs::read_to_string(root.join("index.toml")).unwrap();
    assert!(
        index.contains("mods/biblioteca-curseforge.pw.toml"),
        "{index}"
    );
    assert_conforming(root).await;

    // Pedir de novo o que já entrou pela mesma fonte não grava nada.
    let again = add_apply(
        root,
        &sources,
        &confirm_default(&plan),
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(again.added.is_empty());
    assert_eq!(again.skipped.len(), 2);
}

/// NEI, a biblioteca dele e dois resultados parecidos, todos de Forge 1.7.10 e só na CurseForge.
const CF_NEI: u64 = 910_001;
const CF_CCC: u64 = 910_002;
const CF_NEI_ADDONS: u64 = 910_003;
const CF_REI: u64 = 910_004;

fn nei_projects() -> Vec<Value> {
    let on = FORGE_1_7_10;
    vec![
        cf_project_on(
            on,
            CF_NEI_ADDONS,
            "nei-addons",
            "NEI Addons",
            "Outro",
            false,
        ),
        cf_project_on(
            on,
            CF_REI,
            "roughly-enough-items",
            "Roughly Enough Items",
            "Outra",
            false,
        ),
        cf_project_on(
            on,
            CF_NEI,
            "notenoughitems",
            "Not Enough Items",
            "chicken_bones",
            false,
        ),
        cf_project_on(
            on,
            CF_CCC,
            "codechickencore",
            "CodeChickenCore",
            "chicken_bones",
            false,
        ),
    ]
}

fn nei_files() -> Vec<Value> {
    let on = FORGE_1_7_10;
    let sha1 = |digit: char| digit.to_string().repeat(40);
    vec![
        // O NEI e o CodeChickenCore vêm como na API real: sem a tag "Forge".
        cf_file_on(
            SEM_TAG_1_7_10,
            CF_NEI,
            CF_NEI * 10,
            "NotEnoughItems-1.7.10-1.0.5.120-universal.jar",
            &sha1('a'),
            &[(CF_CCC, 3)],
        ),
        cf_file_on(
            SEM_TAG_1_7_10,
            CF_CCC,
            CF_CCC * 10,
            "CodeChickenCore-1.7.10-1.0.7.47-universal.jar",
            &sha1('b'),
            &[],
        ),
        cf_file_on(
            on,
            CF_NEI_ADDONS,
            CF_NEI_ADDONS * 10,
            "neiaddons-1.7.10-1.12.jar",
            &sha1('c'),
            &[(CF_NEI, 3)],
        ),
        cf_file_on(on, CF_REI, CF_REI * 10, "rei-1.7.10.jar", &sha1('d'), &[]),
    ]
}

/// CA-T08-02: num pack Forge 1.7.10, buscar "not enough items" e escolher o NEI (resultado da
/// CurseForge) adiciona o NEI, e não outro resultado; a biblioteca obrigatória entra junto.
#[tokio::test]
async fn ca_t08_02_nei_da_curseforge_num_pack_forge_1_7_10() {
    let modrinth = modrinth_empty().await;
    let curseforge = MockServer::start().await;
    curseforge_mock(&curseforge, nei_projects(), nei_files()).await;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    pack(root, "1.7.10", Loader::Forge);
    refresh(root).await;
    let target = PackTarget::read(root).unwrap();

    let page = search_for(
        &both(&modrinth, &curseforge, Some(KEY)),
        &target,
        "not enough items",
    )
    .await;
    let titles: Vec<&str> = page.items.iter().map(|item| item.title.as_str()).collect();
    assert!(titles.contains(&"Roughly Enough Items"), "{titles:?}");
    let nei = page
        .items
        .iter()
        .find(|item| item.title == "Not Enough Items")
        .unwrap();
    assert_eq!(nei.key, format!("curseforge:{CF_NEI}"));
    assert_eq!(nei.sources.len(), 1);
    assert_eq!(nei.sources[0].source, SourceId::Curseforge);
    assert!(nei.compatible);
    // A busca pediu à CurseForge os filtros do pack: Minecraft 1.7.10 e Forge.
    let requests = curseforge.received_requests().await.unwrap();
    let query = requests
        .iter()
        .find(|request| request.url.path() == "/v1/mods/search")
        .unwrap()
        .url
        .query()
        .unwrap_or_default()
        .to_owned();
    assert!(
        query.contains("gameVersion=1.7.10") && query.contains("modLoaderType=1"),
        "{query}"
    );

    // Escolher o NEI: o plano é o NEI e a biblioteca dele, nada mais.
    let sources = add_sources(&modrinth, &curseforge);
    let plan = plan_of(
        &sources,
        root,
        vec![choice(SourceId::Curseforge, &nei.sources[0].project_id)],
    )
    .await;
    let nodes: Vec<(String, NodeRole)> = plan
        .nodes
        .iter()
        .map(|node| (node.project_id.clone(), node.role))
        .collect();
    assert_eq!(
        nodes,
        [
            (CF_NEI.to_string(), NodeRole::Chosen),
            (CF_CCC.to_string(), NodeRole::Required)
        ]
    );
    assert_eq!(plan.nodes[0].version_id, (CF_NEI * 10).to_string());

    let Some(cli) = packwiz(root) else { return };
    let result = add_apply(
        root,
        &sources,
        &confirm_default(&plan),
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let paths: Vec<&str> = result.added.iter().map(|item| item.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "mods/notenoughitems.pw.toml",
            "mods/codechickencore.pw.toml"
        ]
    );
    let text = fs::read_to_string(root.join("mods/notenoughitems.pw.toml")).unwrap();
    assert!(text.contains("name = \"Not Enough Items\""), "{text}");
    assert!(
        text.contains("filename = \"NotEnoughItems-1.7.10-1.0.5.120-universal.jar\""),
        "{text}"
    );
    assert!(text.contains(&format!("project-id = {CF_NEI}")), "{text}");
    assert!(
        text.contains(&format!("file-id = {}", CF_NEI * 10)),
        "{text}"
    );
    let index = fs::read_to_string(root.join("index.toml")).unwrap();
    assert!(!index.contains("roughly-enough-items"), "{index}");
    assert!(!index.contains("nei-addons"), "{index}");
    assert_conforming(root).await;
}

/// Num pack Forge 1.7.10, o arquivo da CurseForge sem nenhuma tag de loader (como os antigos
/// vêm de verdade) é compatível e é gravado; o arquivo marcado só "Fabric" continua de fora,
/// sem versão para o pack.
#[tokio::test]
async fn arquivo_sem_tag_de_loader_entra_num_pack_forge_1_7_10_e_o_so_fabric_nao() {
    let modrinth = modrinth_empty().await;
    let curseforge = MockServer::start().await;
    let sha1 = |digit: char| digit.to_string().repeat(40);
    curseforge_mock(
        &curseforge,
        vec![
            cf_project_on(
                SEM_TAG_1_7_10,
                CF_NEI,
                "notenoughitems",
                "Not Enough Items",
                "chicken_bones",
                false,
            ),
            cf_project_on(
                FABRIC_1_7_10,
                CF_REI,
                "so-fabric",
                "Só Fabric",
                "Outra",
                false,
            ),
        ],
        vec![
            cf_file_on(
                SEM_TAG_1_7_10,
                CF_NEI,
                CF_NEI * 10,
                "NotEnoughItems-1.7.10-1.0.5.120-universal.jar",
                &sha1('a'),
                &[],
            ),
            cf_file_on(
                FABRIC_1_7_10,
                CF_REI,
                CF_REI * 10,
                "so-fabric-1.7.10.jar",
                &sha1('d'),
                &[],
            ),
        ],
    )
    .await;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    pack(root, "1.7.10", Loader::Forge);
    refresh(root).await;

    let sources = add_sources(&modrinth, &curseforge);
    let plan = plan_of(
        &sources,
        root,
        vec![
            choice(SourceId::Curseforge, CF_NEI),
            choice(SourceId::Curseforge, CF_REI),
        ],
    )
    .await;
    let nodes: Vec<(String, String)> = plan
        .nodes
        .iter()
        .map(|node| (node.project_id.clone(), node.version_id.clone()))
        .collect();
    assert_eq!(nodes, [(CF_NEI.to_string(), (CF_NEI * 10).to_string())]);
    let missing: Vec<&str> = plan.missing.iter().map(|item| item.key.as_str()).collect();
    assert_eq!(missing, [format!("curseforge:{CF_REI}")]);

    let Some(cli) = packwiz(root) else { return };
    let result = add_apply(
        root,
        &sources,
        &confirm_default(&plan),
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let paths: Vec<&str> = result.added.iter().map(|item| item.path.as_str()).collect();
    assert_eq!(paths, ["mods/notenoughitems.pw.toml"]);
    let text = fs::read_to_string(root.join("mods/notenoughitems.pw.toml")).unwrap();
    assert!(
        text.contains(&format!("file-id = {}", CF_NEI * 10)),
        "{text}"
    );
    assert!(!root.join("mods/so-fabric.pw.toml").exists());
    assert_conforming(root).await;
}

/// Sem a CurseForge ligada (sem chave), pedir um item dela é `SEARCH_SOURCE_UNAVAILABLE` e nada
/// é gravado.
#[tokio::test]
async fn item_da_curseforge_sem_a_fonte_ligada_e_recusado() {
    let modrinth = modrinth_server(false).await;
    let sources = AddSources::new().with(Arc::new(ModrinthAdd::new(modrinth_client(&modrinth))));
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fabric_target(root);
    let error = add_plan(
        root,
        &sources,
        ChannelPolicy::default(),
        &AddPlanRequest {
            items: vec![choice(SourceId::Curseforge, CF_ONLY)],
        },
        &CancellationToken::new(),
    )
    .await
    .unwrap_err();
    assert_eq!(
        error.code,
        warden_project::ProjectErrorCode::SearchSourceUnavailable
    );
    assert_eq!(
        error.params.get("source").map(String::as_str),
        Some("CurseForge")
    );
}

/// O `.pw.toml` da CurseForge é o que o packwiz escreveria (formato do `curseforge add`).
#[tokio::test]
async fn metafile_da_curseforge_tem_o_formato_do_packwiz() {
    let curseforge = curseforge_server(Cf::Ok).await;
    let source = CurseforgeAdd::new(curseforge_client(&curseforge, Some(KEY)));
    let cancel = CancellationToken::new();
    let project = source
        .projects(&[CF_ONLY.to_string()], &cancel)
        .await
        .unwrap()
        .remove(0);
    let version = source
        .versions(&[(CF_ONLY * 10).to_string()], &cancel)
        .await
        .unwrap()
        .remove(0);
    let text = source
        .metafile(&project, &version, SideChoice::Both)
        .unwrap()
        .to_toml_string();
    assert_eq!(
        text,
        format!(
            "name = \"Mod Só da CurseForge\"\n\
             filename = \"mod-so-da-curseforge-1.0.jar\"\n\
             side = \"both\"\n\
             \n\
             [download]\n\
             hash-format = \"sha1\"\n\
             hash = \"1111111111111111111111111111111111111111\"\n\
             mode = \"metadata:curseforge\"\n\
             \n\
             [update]\n\
             [update.curseforge]\n\
             file-id = {}\n\
             project-id = {CF_ONLY}\n",
            CF_ONLY * 10
        )
    );
}

// --- Link da CurseForge -----------------------------------------------------------------

mod link {
    use warden_core::{CoreErrorCode, DomainCode, DomainError as _};
    use warden_packwiz_cli::PackwizCliErrorCode;
    use warden_project::add::link_curseforge::{
        CurseforgeLink, LinkError, import_file_link, import_project_file, parse_link,
        resolve_project,
    };

    use super::*;

    /// JEI na CurseForge: duas versões de Forge 1.20.1 (a mais nova é a padrão).
    const CF_JEI: u64 = 238_222;
    const JEI_NEW: u64 = 4_712_345;
    const JEI_OLD: u64 = 4_600_001;
    const JEI_NEW_SHA1: &str = "abcdef0123456789abcdef0123456789abcdef01";

    fn jei_project() -> Value {
        let mut project = cf_project_on(
            FORGE_1_20_1,
            CF_JEI,
            "jei",
            "Just Enough Items (JEI)",
            "mezz",
            false,
        );
        project["latestFilesIndexes"][0]["fileId"] = json!(JEI_NEW);
        project
    }

    fn jei_files() -> Vec<Value> {
        let mut old = cf_file_on(
            FORGE_1_20_1,
            CF_JEI,
            JEI_OLD,
            "jei-1.20.1-forge-15.2.0.27.jar",
            "0123456789012345678901234567890123456789",
            &[],
        );
        old["fileDate"] = json!("2026-01-10T10:00:00.000Z");
        vec![
            cf_file_on(
                FORGE_1_20_1,
                CF_JEI,
                JEI_NEW,
                "jei-1.20.1-forge-15.20.0.106.jar",
                JEI_NEW_SHA1,
                &[],
            ),
            old,
        ]
    }

    async fn jei_server() -> MockServer {
        let server = MockServer::start().await;
        curseforge_mock(&server, vec![jei_project()], jei_files()).await;
        server
    }

    /// O packwiz real (sidecar), com a CurseForge apontada para o servidor simulado.
    fn real_packwiz(dir: &Path, server: &MockServer) -> Option<Packwiz> {
        Some(
            Packwiz::new(
                binary()?,
                dir.join("packwiz-cache"),
                dir.join("packwiz-config.toml"),
            )
            .with_curseforge_api(format!("{}/v1", server.uri())),
        )
    }

    fn key() -> SecretString {
        SecretString::from(KEY.to_owned())
    }

    /// Pack Forge 1.20.1 vazio e já com o `refresh` do packwiz.
    async fn forge_pack(root: &Path, cli: &Packwiz) {
        pack(root, "1.20.1", Loader::Forge);
        cli.refresh(root, false, RunContext::new(&CancellationToken::new()))
            .await
            .unwrap();
    }

    fn jei_sources(curseforge: &MockServer, modrinth: &MockServer) -> AddSources {
        add_sources(modrinth, curseforge)
    }

    /// Grava no pack, pelo caminho normal, o que o plano pede.
    async fn apply(root: &Path, sources: &AddSources, items: Vec<AddChoice>, cli: &Packwiz) {
        let plan = plan_of(sources, root, items).await;
        add_apply(
            root,
            sources,
            &confirm_default(&plan),
            cli,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    }

    fn requested(requests: &[Request], wanted: &str) -> bool {
        requests.iter().any(|request| request.url.path() == wanted)
    }

    /// CA-T08-03: colar o link do projeto do JEI num pack Forge 1.20.1 abre a pré-visualização
    /// (projeto achado pelo slug, versão padrão a mais nova); a versão escolhida é lida pelo
    /// packwiz real (`--addon-id`/`--file-id`) numa cópia do pack e entra pelo caminho normal. O
    /// resultado é idêntico ao de adicionar o JEI pela busca da CurseForge.
    #[tokio::test]
    async fn ca_t08_03_link_de_projeto_passa_pelo_packwiz_e_da_o_mesmo_que_a_busca() {
        let curseforge = jei_server().await;
        let modrinth = modrinth_empty().await;
        let temp = tempfile::tempdir().unwrap();
        let Some(cli) = real_packwiz(temp.path(), &curseforge) else {
            return;
        };
        let sources = jei_sources(&curseforge, &modrinth);
        let cancel = CancellationToken::new();

        // Pelo link.
        let by_link = temp.path().join("pelo-link");
        forge_pack(&by_link, &cli).await;
        let before = fs::read_to_string(by_link.join("index.toml")).unwrap();
        let link = parse_link("https://www.curseforge.com/minecraft/mc-mods/jei").unwrap();
        let target = resolve_project(&curseforge_client(&curseforge, Some(KEY)), &link, &cancel)
            .await
            .unwrap();
        assert_eq!(target.project_id, CF_JEI.to_string());
        assert_eq!(target.file_id, None);
        let versions = project_versions(
            &sources,
            &PackTarget::read(&by_link).unwrap(),
            ChannelPolicy::default(),
            SourceId::Curseforge,
            &target.project_id,
            &cancel,
        )
        .await
        .unwrap();
        assert_eq!(versions.versions.len(), 2);
        let chosen = versions.default_id.unwrap();
        assert_eq!(chosen, JEI_NEW.to_string());
        curseforge.reset().await;
        curseforge_mock(&curseforge, vec![jei_project()], jei_files()).await;

        let staging = temp.path().join("copia");
        let imported = import_project_file(
            &by_link,
            &staging,
            &cli,
            Some(&key()),
            &target.project_id,
            &chosen,
            &cancel,
        )
        .await
        .unwrap();
        assert_eq!(imported.project_id, CF_JEI.to_string());
        assert_eq!(imported.file_id, JEI_NEW.to_string());
        assert_eq!(imported.kind, ProjectKind::Mod);
        // Foi o packwiz que leu: ele pede o projeto e o arquivo um a um (o Warden pede em lote).
        let requests = curseforge.received_requests().await.unwrap();
        assert!(
            requested(&requests, &format!("/v1/mods/{CF_JEI}")),
            "{requests:?}"
        );
        assert!(requested(
            &requests,
            &format!("/v1/mods/{CF_JEI}/files/{JEI_NEW}")
        ));
        // A cópia foi apagada e o pack de verdade não foi tocado.
        assert!(!staging.join("pack.toml").exists());
        assert!(!by_link.join("mods").exists());
        assert_eq!(
            fs::read_to_string(by_link.join("index.toml")).unwrap(),
            before
        );
        apply(&by_link, &sources, vec![imported.choice()], &cli).await;
        let from_link = fs::read_to_string(by_link.join("mods/jei.pw.toml")).unwrap();

        // Pela busca da CurseForge.
        let by_search = temp.path().join("pela-busca");
        forge_pack(&by_search, &cli).await;
        let page = search_for(
            &both(&modrinth, &curseforge, Some(KEY)),
            &PackTarget::read(&by_search).unwrap(),
            "jei",
        )
        .await;
        let jei = page
            .items
            .iter()
            .find(|item| item.key == format!("curseforge:{CF_JEI}"))
            .unwrap();
        apply(
            &by_search,
            &sources,
            vec![choice(SourceId::Curseforge, &jei.sources[0].project_id)],
            &cli,
        )
        .await;
        let from_search = fs::read_to_string(by_search.join("mods/jei.pw.toml")).unwrap();

        assert_eq!(from_link, from_search);
        // E é o `.pw.toml` que o próprio packwiz escreveu na cópia (o lado padrão é o mesmo).
        assert_eq!(from_link, imported.metafile.to_toml_string());
        assert!(
            from_link.contains(&format!("file-id = {JEI_NEW}")),
            "{from_link}"
        );
        assert!(
            from_link.contains(&format!("hash = \"{JEI_NEW_SHA1}\"")),
            "{from_link}"
        );
        assert_conforming(&by_link).await;
        assert_conforming(&by_search).await;
    }

    /// O packwiz recebe a versão escolhida na pré-visualização, mesmo que não seja a mais nova:
    /// ele nunca escolhe a versão sozinho.
    #[tokio::test]
    async fn versao_escolhida_no_link_de_projeto_e_a_que_entra() {
        let curseforge = jei_server().await;
        let modrinth = modrinth_empty().await;
        let temp = tempfile::tempdir().unwrap();
        let Some(cli) = real_packwiz(temp.path(), &curseforge) else {
            return;
        };
        let root = temp.path().join("pack");
        forge_pack(&root, &cli).await;
        let imported = import_project_file(
            &root,
            &temp.path().join("copia"),
            &cli,
            Some(&key()),
            &CF_JEI.to_string(),
            &JEI_OLD.to_string(),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(imported.file_id, JEI_OLD.to_string());
        assert_eq!(imported.metafile.filename, "jei-1.20.1-forge-15.2.0.27.jar");
        apply(
            &root,
            &jei_sources(&curseforge, &modrinth),
            vec![imported.choice()],
            &cli,
        )
        .await;
        let text = fs::read_to_string(root.join("mods/jei.pw.toml")).unwrap();
        assert!(text.contains(&format!("file-id = {JEI_OLD}")), "{text}");
        assert_conforming(&root).await;
    }

    /// O link de arquivo também é lido pelo packwiz real numa cópia, e dá o mesmo `.pw.toml`.
    #[tokio::test]
    async fn link_de_arquivo_e_lido_pelo_packwiz_em_staging() {
        let curseforge = jei_server().await;
        let modrinth = modrinth_empty().await;
        let temp = tempfile::tempdir().unwrap();
        let Some(cli) = real_packwiz(temp.path(), &curseforge) else {
            return;
        };
        let root = temp.path().join("pack");
        forge_pack(&root, &cli).await;
        let before = fs::read_to_string(root.join("index.toml")).unwrap();
        let staging = temp.path().join("copia");
        let imported = import_file_link(
            &root,
            &staging,
            &cli,
            Some(&key()),
            &format!("https://www.curseforge.com/minecraft/mc-mods/jei/files/{JEI_NEW}"),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(imported.project_id, CF_JEI.to_string());
        assert_eq!(imported.file_id, JEI_NEW.to_string());
        assert_eq!(imported.target().title, "Just Enough Items (JEI)");
        assert_eq!(imported.choice().version_id, Some(JEI_NEW.to_string()));
        assert!(!staging.join("pack.toml").exists());
        assert!(!root.join("mods").exists());
        assert_eq!(fs::read_to_string(root.join("index.toml")).unwrap(), before);

        apply(
            &root,
            &jei_sources(&curseforge, &modrinth),
            vec![imported.choice()],
            &cli,
        )
        .await;
        let text = fs::read_to_string(root.join("mods/jei.pw.toml")).unwrap();
        assert_eq!(text, imported.metafile.to_toml_string());
        assert_conforming(&root).await;
    }

    /// Colar o link (ou escolher a versão) de um arquivo que já está no pack devolve o mesmo
    /// item, e a gravação o deixa de fora por já estar presente (packwiz-1).
    #[tokio::test]
    async fn link_do_arquivo_que_ja_esta_no_pack_e_o_item_presente() {
        let curseforge = jei_server().await;
        let modrinth = modrinth_empty().await;
        let temp = tempfile::tempdir().unwrap();
        let Some(cli) = real_packwiz(temp.path(), &curseforge) else {
            return;
        };
        let root = temp.path().join("pack");
        forge_pack(&root, &cli).await;
        let (staging, key, cancel) = (temp.path().join("copia"), key(), CancellationToken::new());
        let url = format!("https://www.curseforge.com/minecraft/mc-mods/jei/files/{JEI_NEW}");
        let first = import_file_link(&root, &staging, &cli, Some(&key), &url, &cancel)
            .await
            .unwrap();
        let sources = jei_sources(&curseforge, &modrinth);
        apply(&root, &sources, vec![first.choice()], &cli).await;
        let before = fs::read_to_string(root.join("mods/jei.pw.toml")).unwrap();

        let by_file = import_file_link(&root, &staging, &cli, Some(&key), &url, &cancel)
            .await
            .unwrap();
        assert_eq!(by_file, first);
        let (project, file) = (CF_JEI.to_string(), JEI_NEW.to_string());
        let by_version =
            import_project_file(&root, &staging, &cli, Some(&key), &project, &file, &cancel)
                .await
                .unwrap();
        assert_eq!(by_version, first);

        let request = AddApplyRequest {
            items: vec![ApplyItem {
                source: SourceId::Curseforge,
                project_id: by_file.project_id,
                version_id: by_file.file_id,
                side: None,
                replaces: None,
            }],
        };
        let result = add_apply(&root, &sources, &request, &cli, &cancel)
            .await
            .unwrap();
        assert_eq!(result.skipped, [format!("curseforge:{CF_JEI}")]);
        assert_eq!(
            fs::read_to_string(root.join("mods/jei.pw.toml")).unwrap(),
            before
        );
        assert_conforming(&root).await;
    }

    /// A cópia leva os metafiles do índice: o packwiz vê que a dependência já está no pack e não
    /// a consulta na rede. Uma config que o comando não lê não muda o resultado (packwiz-3).
    #[tokio::test]
    async fn dependencia_que_ja_esta_no_pack_nao_e_consultada_pelo_packwiz() {
        const LIBRARY: u64 = 500_001;
        let curseforge = MockServer::start().await;
        let mut files = jei_files();
        files[0]["dependencies"] = json!([{"modId": LIBRARY, "relationType": 3}]);
        curseforge_mock(&curseforge, vec![jei_project()], files).await;
        let temp = tempfile::tempdir().unwrap();
        let Some(cli) = real_packwiz(temp.path(), &curseforge) else {
            return;
        };
        let root = temp.path().join("pack");
        pack(&root, "1.20.1", Loader::Forge);
        write(
            &root,
            "mods/lib.pw.toml",
            &format!(
                "name = \"Lib\"\nfilename = \"lib.jar\"\nside = \"both\"\n\n[download]\n\
                 hash-format = \"sha1\"\nhash = \"{JEI_NEW_SHA1}\"\nmode = \"metadata:curseforge\"\n\n\
                 [update]\n[update.curseforge]\nfile-id = 7\nproject-id = {LIBRARY}\n"
            ),
        );
        let cancel = CancellationToken::new();
        cli.refresh(&root, false, RunContext::new(&cancel))
            .await
            .unwrap();
        write(&root, "config/fora-do-indice.txt", "x");
        let imported = import_project_file(
            &root,
            &temp.path().join("copia"),
            &cli,
            Some(&key()),
            &CF_JEI.to_string(),
            &JEI_NEW.to_string(),
            &cancel,
        )
        .await
        .unwrap();
        assert_eq!(imported.file_id, JEI_NEW.to_string());
        let requests = curseforge.received_requests().await.unwrap();
        assert!(!requested(&requests, "/v1/mods"), "{requests:?}");
    }

    /// Cancelado antes ou durante a cópia do pack: para ali, sem chegar ao packwiz (que aqui nem
    /// existe) e sem deixar a cópia (packwiz-3).
    #[tokio::test]
    async fn cancelar_na_copia_do_pack_nao_chega_ao_packwiz() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("pack");
        pack(&root, "1.20.1", Loader::Forge);
        let cli = Packwiz::new(
            temp.path().join("nao-existe"),
            temp.path().join("cache"),
            temp.path().join("config.toml"),
        );
        let staging = temp.path().join("copia");
        let cancel = CancellationToken::new();
        cancel.cancel();
        let error = import_file_link(
            &root,
            &staging,
            &cli,
            Some(&key()),
            "https://www.curseforge.com/minecraft/mc-mods/jei/files/1",
            &cancel,
        )
        .await
        .unwrap_err();
        let LinkError::Packwiz(error) = error else {
            panic!("{error:?}")
        };
        assert_eq!(error.code(), DomainCode::Core(CoreErrorCode::Cancelled));
        assert!(!staging.exists());
    }

    /// O packwiz não acha o arquivo: o erro dele chega, e nada fica no pack.
    #[tokio::test]
    async fn falha_do_packwiz_no_link_chega_como_erro_do_packwiz() {
        let curseforge = jei_server().await;
        let temp = tempfile::tempdir().unwrap();
        let Some(cli) = real_packwiz(temp.path(), &curseforge) else {
            return;
        };
        let root = temp.path().join("pack");
        forge_pack(&root, &cli).await;
        let error = import_project_file(
            &root,
            &temp.path().join("copia"),
            &cli,
            Some(&key()),
            &CF_JEI.to_string(),
            "1",
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
        assert!(matches!(error, LinkError::Packwiz(_)), "{error:?}");
        assert!(!root.join("mods").exists());
    }

    /// Sem chave, o packwiz falha antes de sair da máquina: nenhuma requisição à CurseForge.
    #[tokio::test]
    async fn sem_chave_o_link_nao_faz_requisicao() {
        let curseforge = jei_server().await;
        let temp = tempfile::tempdir().unwrap();
        let Some(cli) = real_packwiz(temp.path(), &curseforge) else {
            return;
        };
        let root = temp.path().join("pack");
        forge_pack(&root, &cli).await;
        let error = import_project_file(
            &root,
            &temp.path().join("copia"),
            &cli,
            None,
            &CF_JEI.to_string(),
            &JEI_NEW.to_string(),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
        let LinkError::Packwiz(error) = error else {
            panic!("{error:?}")
        };
        assert_eq!(
            error.code(),
            DomainCode::Domain(PackwizCliErrorCode::CurseForgeKeyMissing)
        );
        assert_eq!(curseforge_requests(&curseforge).await, 0);
    }

    /// IDs que não são da CurseForge são recusados antes do packwiz.
    #[tokio::test]
    async fn ids_invalidos_sao_recusados_antes_do_packwiz() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("pack");
        pack(&root, "1.20.1", Loader::Forge);
        let cli = Packwiz::new(
            temp.path().join("nao-existe"),
            temp.path().join("cache"),
            temp.path().join("config.toml"),
        );
        let error = import_project_file(
            &root,
            &temp.path().join("copia"),
            &cli,
            Some(&key()),
            "jei",
            "1",
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
        let LinkError::Project(error) = error else {
            panic!("{error:?}")
        };
        assert_eq!(error.code, warden_project::ProjectErrorCode::InvalidInput);
    }

    /// O link de projeto é achado na API pelo slug; a versão é escolhida na pré-visualização.
    #[tokio::test]
    async fn link_de_projeto_e_achado_pelo_slug() {
        let curseforge = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/mods/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [
                    cf_project(1, "sodium-extra", "Sodium Extra", "x", true),
                    cf_project(CF_SODIUM, "sodium", "Sodium", "jellysquid3", false)
                ],
                "pagination": {"index": 0, "pageSize": 5, "resultCount": 2, "totalCount": 2}
            })))
            .mount(&curseforge)
            .await;
        let client = curseforge_client(&curseforge, Some(KEY));
        let link = parse_link("https://www.curseforge.com/minecraft/mc-mods/sodium").unwrap();
        assert!(matches!(link, CurseforgeLink::Project { .. }));
        let target = resolve_project(&client, &link, &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(target.project_id, CF_SODIUM.to_string());
        assert_eq!(target.title, "Sodium");
        assert_eq!(target.file_id, None);
        assert_eq!(target.choice().version_id, None);
        assert!(!target.manual_download);
        let query: Vec<_> = curseforge
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|request| request.url.query().unwrap_or_default().to_owned())
            .collect();
        assert!(
            query[0].contains("slug=sodium") && query[0].contains("classId=6"),
            "{query:?}"
        );

        // O autor bloqueou downloads por outros apps: a pré-visualização do link avisa.
        let blocked = parse_link("https://www.curseforge.com/minecraft/mc-mods/sodium-extra");
        let target = resolve_project(&client, &blocked.unwrap(), &CancellationToken::new())
            .await
            .unwrap();
        assert!(target.manual_download);

        // Um modpack não entra pela página Adicionar.
        let modpack = parse_link("https://www.curseforge.com/minecraft/modpacks/algum").unwrap();
        let error = resolve_project(&client, &modpack, &CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(error.code, warden_project::ProjectErrorCode::InvalidInput);
    }
}

// --- Rede (`cargo xtask test-network`) ----------------------------------------------------

/// As APIs reais, com a chave do `.env` (`CURSEFORGE_API_KEY`) e o sidecar real do packwiz.
mod rede {
    use warden_project::add::link_curseforge::{import_project_file, parse_link, resolve_project};

    use super::*;

    fn key() -> SecretString {
        SecretString::from(std::env::var("CURSEFORGE_API_KEY").expect("CURSEFORGE_API_KEY ausente"))
    }

    fn real_sources() -> (Vec<ActiveSource>, AddSources, CurseforgeClient) {
        let modrinth =
            ModrinthClient::new(http(), Some(MetadataCache::in_memory(None).unwrap())).unwrap();
        let curseforge = CurseforgeClient::new(http(), Some(key())).unwrap();
        let search = vec![
            ActiveSource::Ready(Arc::new(ModrinthSearch::new(modrinth.clone()))),
            ActiveSource::Ready(Arc::new(CurseforgeSearch::new(curseforge.clone()))),
        ];
        let add = AddSources::new()
            .with(Arc::new(ModrinthAdd::new(modrinth)))
            .with(Arc::new(CurseforgeAdd::new(curseforge.clone())));
        (search, add, curseforge)
    }

    fn cli(dir: &Path) -> Packwiz {
        Packwiz::new(
            binary().expect("sidecar packwiz ausente"),
            dir.join("packwiz-cache"),
            dir.join("packwiz-config.toml"),
        )
    }

    async fn forge_pack(root: &Path, minecraft: &str, cli: &Packwiz) {
        pack(root, minecraft, Loader::Forge);
        cli.refresh(root, false, RunContext::new(&CancellationToken::new()))
            .await
            .unwrap();
    }

    async fn apply(root: &Path, sources: &AddSources, items: Vec<AddChoice>, cli: &Packwiz) {
        let plan = plan_of(sources, root, items).await;
        add_apply(
            root,
            sources,
            &confirm_default(&plan),
            cli,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    }

    /// CA-T08-02 com as APIs reais: "not enough items" num pack Forge 1.7.10 acha o NEI na
    /// CurseForge, e escolhê-lo grava o NEI (`notenoughitems`), não outro resultado.
    #[tokio::test]
    #[ignore = "rede"]
    async fn rede_ca_t08_02_nei_num_pack_forge_1_7_10() {
        let (search_sources, sources, _) = real_sources();
        let temp = tempfile::tempdir().unwrap();
        let cli = cli(temp.path());
        let root = temp.path().join("pack");
        forge_pack(&root, "1.7.10", &cli).await;
        let page = search_for(
            &search_sources,
            &PackTarget::read(&root).unwrap(),
            "not enough items",
        )
        .await;
        assert!(page.warnings.is_empty(), "{:?}", page.warnings);
        let nei = page
            .items
            .iter()
            .find_map(|item| {
                item.sources.iter().find(|source| {
                    source.source == SourceId::Curseforge && source.slug == "notenoughitems"
                })
            })
            .unwrap_or_else(|| panic!("NEI não veio da CurseForge: {:#?}", page.items))
            .clone();
        apply(
            &root,
            &sources,
            vec![choice(SourceId::Curseforge, &nei.project_id)],
            &cli,
        )
        .await;
        let text = fs::read_to_string(root.join("mods/notenoughitems.pw.toml")).unwrap();
        assert!(
            text.contains(&format!("project-id = {}", nei.project_id)),
            "{text}"
        );
        assert!(text.contains("mode = \"metadata:curseforge\""), "{text}");
        assert_conforming(&root).await;
    }

    /// CA-T08-03 com as APIs reais: o link do projeto do JEI num pack Forge 1.20.1, com a versão
    /// padrão lida pelo packwiz (`--addon-id`/`--file-id`), dá o mesmo `.pw.toml` que a busca.
    #[tokio::test]
    #[ignore = "rede"]
    async fn rede_ca_t08_03_link_do_jei_igual_a_busca() {
        let (search_sources, sources, client) = real_sources();
        let temp = tempfile::tempdir().unwrap();
        let cli = cli(temp.path());
        let cancel = CancellationToken::new();

        let by_link = temp.path().join("pelo-link");
        forge_pack(&by_link, "1.20.1", &cli).await;
        let link = parse_link("https://www.curseforge.com/minecraft/mc-mods/jei").unwrap();
        let target = resolve_project(&client, &link, &cancel).await.unwrap();
        assert_eq!(target.project_id, "238222");
        let versions = project_versions(
            &sources,
            &PackTarget::read(&by_link).unwrap(),
            ChannelPolicy::default(),
            SourceId::Curseforge,
            &target.project_id,
            &cancel,
        )
        .await
        .unwrap();
        let chosen = versions.default_id.unwrap();
        let imported = import_project_file(
            &by_link,
            &temp.path().join("copia"),
            &cli,
            Some(&key()),
            &target.project_id,
            &chosen,
            &cancel,
        )
        .await
        .unwrap();
        apply(&by_link, &sources, vec![imported.choice()], &cli).await;
        let from_link = fs::read_to_string(by_link.join("mods/jei.pw.toml")).unwrap();

        let by_search = temp.path().join("pela-busca");
        forge_pack(&by_search, "1.20.1", &cli).await;
        let page = search_for(
            &search_sources,
            &PackTarget::read(&by_search).unwrap(),
            "jei",
        )
        .await;
        let found = page
            .items
            .iter()
            .flat_map(|item| &item.sources)
            .find(|source| source.source == SourceId::Curseforge && source.project_id == "238222")
            .unwrap_or_else(|| panic!("JEI não veio da CurseForge: {:#?}", page.items))
            .clone();
        apply(
            &by_search,
            &sources,
            vec![choice(SourceId::Curseforge, &found.project_id)],
            &cli,
        )
        .await;
        let from_search = fs::read_to_string(by_search.join("mods/jei.pw.toml")).unwrap();
        assert_eq!(from_link, from_search);
        assert_eq!(from_link, imported.metafile.to_toml_string());
        assert_conforming(&by_link).await;
    }
}

// --- Loader estrito (ADR-0061) ----------------------------------------------------------

const CF_XAERO: u64 = 920_001;

const NEOFORGE_1_21_1: On = On {
    minecraft: "1.21.1",
    loader: "NeoForge",
    loader_type: 6,
};
const NEOFORGE_1_20_1: On = On {
    minecraft: "1.20.1",
    loader: "NeoForge",
    loader_type: 6,
};
const FORGE_1_21_1: On = On {
    minecraft: "1.21.1",
    loader: "Forge",
    loader_type: 1,
};

/// Um arquivo do "Xaero" simulado, com a data e, se `extra`, mais uma tag de loader.
fn xaero_file(on: On, file_id: u64, date: &str, extra: Option<&str>) -> Value {
    let name = format!("xaero-{}-{file_id}.jar", on.loader.to_ascii_lowercase());
    let sha1 = format!("{file_id:0>40}");
    let mut file = cf_file_on(on, CF_XAERO, file_id, &name, &sha1, &[]);
    file["fileDate"] = date.into();
    if let Some(tag) = extra {
        file["gameVersions"]
            .as_array_mut()
            .unwrap()
            .push(tag.into());
    }
    file
}

/// O plano do "Xaero" num pack NeoForge 1.21.1 com estes arquivos na CurseForge (a simulada
/// não filtra por loader: o Warden confere de novo o que a fonte devolve).
async fn xaero_plan(files: Vec<Value>) -> AddPlan {
    let modrinth = modrinth_empty().await;
    let curseforge = MockServer::start().await;
    let project = cf_project_on(
        NEOFORGE_1_21_1,
        CF_XAERO,
        "xaeros-minimap",
        "Xaero's Minimap",
        "xaero96",
        false,
    );
    curseforge_mock(&curseforge, vec![project], files).await;
    let temp = tempfile::tempdir().unwrap();
    pack(temp.path(), "1.21.1", Loader::NeoForge);
    let sources = add_sources(&modrinth, &curseforge);
    plan_of(
        &sources,
        temp.path(),
        vec![choice(SourceId::Curseforge, CF_XAERO)],
    )
    .await
}

#[tokio::test]
async fn neoforge_1211_escolhe_o_arquivo_neoforge_mesmo_com_um_forge_mais_novo() {
    let plan = xaero_plan(vec![
        xaero_file(FORGE_1_21_1, 9_002, "2026-09-30T10:00:00Z", None),
        xaero_file(NEOFORGE_1_21_1, 9_001, "2026-08-01T10:00:00Z", None),
    ])
    .await;
    let versions: Vec<&str> = plan.nodes.iter().map(|n| n.version_id.as_str()).collect();
    assert_eq!(versions, ["9001"], "{plan:#?}");
    assert!(plan.missing.is_empty());
}

#[tokio::test]
async fn neoforge_1211_so_com_arquivo_forge_fica_sem_versao_compativel() {
    let plan = xaero_plan(vec![xaero_file(
        FORGE_1_21_1,
        9_002,
        "2026-09-30T10:00:00Z",
        None,
    )])
    .await;
    assert!(plan.nodes.is_empty(), "{plan:#?}");
    let missing: Vec<&str> = plan.missing.iter().map(|item| item.key.as_str()).collect();
    assert_eq!(missing, [format!("curseforge:{CF_XAERO}")]);
}

#[tokio::test]
async fn arquivo_com_as_tags_forge_e_neoforge_e_aceito_como_neoforge() {
    let plan = xaero_plan(vec![
        xaero_file(
            FORGE_1_21_1,
            9_003,
            "2026-09-30T10:00:00Z",
            Some("NeoForge"),
        ),
        xaero_file(NEOFORGE_1_21_1, 9_001, "2026-08-01T10:00:00Z", None),
    ])
    .await;
    let versions: Vec<&str> = plan.nodes.iter().map(|n| n.version_id.as_str()).collect();
    assert_eq!(versions, ["9003"], "{plan:#?}");
    assert!(plan.nodes[0].compatible);
}

// --- O mesmo mod pedido pelas duas fontes (B1-B) ----------------------------------------

/// JEI e a biblioteca dele na CurseForge.
const CF_JEI: u64 = 920_001;
const CF_MEZZ: u64 = 920_002;
/// No Modrinth: o JEI, o `MezzConfig` (com outro nome e outro slug: só o SHA-1 os liga), um mod
/// que também exige o `MezzConfig` e o Jade, que tem o JEI como opcional.
const MR_JEI: &str = "mrJei0001";
const MR_MEZZ: &str = "mrMezz001";
const MR_MEZZ_GUI: &str = "mrGui0001";
const MR_JADE: &str = "mrJade001";
const JEI_SHA1: &str = "4444444444444444444444444444444444444444";
const MEZZ_SHA1: &str = "5555555555555555555555555555555555555555";

fn mezz_cf_projects() -> Vec<Value> {
    vec![
        cf_project(CF_JEI, "jei", "Just Enough Items (JEI)", "mezz", false),
        cf_project(CF_MEZZ, "mezzconfig", "MezzConfig", "mezz", false),
    ]
}

fn mezz_cf_files() -> Vec<Value> {
    vec![
        cf_file(
            CF_JEI,
            CF_JEI * 10,
            "jei-1.21.1-fabric-19.21.0.247.jar",
            JEI_SHA1,
            &[(CF_MEZZ, 3)],
        ),
        cf_file(
            CF_MEZZ,
            CF_MEZZ * 10,
            "mezzconfig-1.21.1-1.0.0.jar",
            MEZZ_SHA1,
            &[],
        ),
    ]
}

fn mr_project(id: &str, slug: &str, title: &str) -> Value {
    json!({
        "id": id, "slug": slug, "project_type": "mod", "title": title, "status": "approved",
        "client_side": "required", "server_side": "required"
    })
}

fn mr_version(
    id: &str,
    project: &str,
    number: &str,
    sha1: &str,
    environment: Option<&str>,
    deps: &[(&str, &str)],
) -> Value {
    json!({
        "id": id, "project_id": project, "name": number, "version_number": number,
        "game_versions": ["1.21.1"], "loaders": ["fabric"], "environment": environment,
        "version_type": "release", "status": "listed", "featured": false, "downloads": 1,
        "date_published": "2026-09-01T00:00:00Z",
        "files": [{
            "hashes": {"sha1": sha1, "sha512": "ab".repeat(64)},
            "url": format!("https://cdn.modrinth.com/data/{project}/versions/{id}/{project}.jar"),
            "filename": format!("{project}-{number}.jar"), "primary": true, "size": 1000
        }],
        "dependencies": deps.iter()
            .map(|(project, kind)| json!({"project_id": project, "version_id": null, "dependency_type": kind}))
            .collect::<Vec<_>>()
    })
}

fn mezz_mr_projects() -> Vec<Value> {
    vec![
        mr_project(MR_JEI, "jei", "Just Enough Items"),
        mr_project(MR_MEZZ, "mezz-lib", "Mezz Lib"),
        mr_project(MR_MEZZ_GUI, "mezzconfiggui", "MezzConfigGUI"),
        mr_project(MR_JADE, "jade", "Jade"),
    ]
}

fn mezz_mr_versions() -> Vec<Value> {
    vec![
        // O mesmo arquivo do JEI da CurseForge; o Modrinth informa o lado.
        mr_version(
            "vJei00001",
            MR_JEI,
            "19.21.0.247",
            JEI_SHA1,
            Some("client_and_server"),
            &[],
        ),
        mr_version("vMezz0001", MR_MEZZ, "1.0.0", MEZZ_SHA1, None, &[]),
        mr_version(
            "vGui00001",
            MR_MEZZ_GUI,
            "2.0.0",
            "6666666666666666666666666666666666666666",
            None,
            &[(MR_MEZZ, "required")],
        ),
        mr_version(
            "vJade0001",
            MR_JADE,
            "15.8.2",
            "7777777777777777777777777777777777777777",
            None,
            &[(MR_JEI, "optional")],
        ),
    ]
}

/// Um Modrinth com estes projetos e versões: projetos e versões em lote, as versões de um
/// projeto e a busca de arquivos pelo hash (`POST /version_files`).
async fn modrinth_mock(projects: Vec<Value>, versions: Vec<Value>) -> MockServer {
    let server = MockServer::start().await;
    let ids_of = |request: &Request| -> Vec<String> {
        request
            .url
            .query_pairs()
            .find(|(key, _)| key == "ids")
            .map(|(_, value)| serde_json::from_str(&value).unwrap())
            .unwrap_or_default()
    };
    let all = projects;
    Mock::given(method("GET"))
        .and(path("/v2/projects"))
        .respond_with(move |request: &Request| {
            let ids = ids_of(request);
            let found: Vec<&Value> = all
                .iter()
                .filter(|project| ids.iter().any(|id| project["id"] == id.as_str()))
                .collect();
            ResponseTemplate::new(200).set_body_json(found)
        })
        .mount(&server)
        .await;
    let all = versions.clone();
    Mock::given(method("GET"))
        .and(path("/v2/versions"))
        .respond_with(move |request: &Request| {
            let ids = ids_of(request);
            let found: Vec<&Value> = all
                .iter()
                .filter(|version| ids.iter().any(|id| version["id"] == id.as_str()))
                .collect();
            ResponseTemplate::new(200).set_body_json(found)
        })
        .mount(&server)
        .await;
    let all = versions.clone();
    Mock::given(method("GET"))
        .and(path_regex(r"^/v2/project/[^/]+/version$"))
        .respond_with(move |request: &Request| {
            let project = request.url.path().split('/').nth(3).unwrap().to_owned();
            let found: Vec<&Value> = all
                .iter()
                .filter(|version| version["project_id"] == project.as_str())
                .collect();
            ResponseTemplate::new(200).set_body_json(found)
        })
        .mount(&server)
        .await;
    let all = versions;
    Mock::given(method("POST"))
        .and(path("/v2/version_files"))
        .respond_with(move |request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let mut found = serde_json::Map::new();
            for hash in body["hashes"].as_array().unwrap() {
                let hash = hash.as_str().unwrap();
                if let Some(version) = all
                    .iter()
                    .find(|version| version["files"][0]["hashes"]["sha1"] == hash)
                {
                    found.insert(hash.to_owned(), version.clone());
                }
            }
            ResponseTemplate::new(200).set_body_json(Value::Object(found))
        })
        .mount(&server)
        .await;
    server
}

async fn mezz_sources() -> (MockServer, MockServer, AddSources) {
    let modrinth = modrinth_mock(mezz_mr_projects(), mezz_mr_versions()).await;
    let curseforge = MockServer::start().await;
    curseforge_mock(&curseforge, mezz_cf_projects(), mezz_cf_files()).await;
    let sources = add_sources(&modrinth, &curseforge);
    (modrinth, curseforge, sources)
}

/// P1: o JEI da CurseForge e o `MezzConfigGUI` do Modrinth exigem o mesmo `MezzConfig`, cada um
/// pela sua fonte (o mesmo arquivo, pelo SHA-1, com nomes diferentes): um nó só, o do
/// Modrinth (ADR-0027), com os dois pais. O JEI escolhido pela CurseForge não reaparece como
/// opcional do Jade vindo do Modrinth, e ganha o lado que o Modrinth informa. A versão da
/// CurseForge aparece legível.
#[tokio::test]
async fn dependencia_comum_pelas_duas_fontes_vira_um_no() {
    let (_modrinth, _curseforge, sources) = mezz_sources().await;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fabric_target(root);
    refresh(root).await;

    let plan = plan_of(
        &sources,
        root,
        vec![
            choice(SourceId::Curseforge, CF_JEI),
            choice(SourceId::Modrinth, MR_MEZZ_GUI),
            choice(SourceId::Modrinth, MR_JADE),
        ],
    )
    .await;
    let keys: Vec<(&str, NodeRole)> = plan
        .nodes
        .iter()
        .map(|node| (node.key.as_str(), node.role))
        .collect();
    let jei = format!("curseforge:{CF_JEI}");
    let gui = format!("modrinth:{MR_MEZZ_GUI}");
    let jade = format!("modrinth:{MR_JADE}");
    let mezz = format!("modrinth:{MR_MEZZ}");
    assert_eq!(
        keys,
        [
            (jei.as_str(), NodeRole::Chosen),
            (gui.as_str(), NodeRole::Chosen),
            (jade.as_str(), NodeRole::Chosen),
            (mezz.as_str(), NodeRole::Required),
        ],
        "{plan:#?}"
    );
    let library = &plan.nodes[3];
    assert_eq!(library.required_by, [gui.clone(), jei.clone()]);
    assert!(plan.missing.is_empty() && plan.installed.is_empty());

    let chosen_jei = &plan.nodes[0];
    assert_eq!(chosen_jei.optional_for, [jade]);
    assert_eq!(chosen_jei.version_number, "19.21.0.247");
    assert_eq!(chosen_jei.side, SideChoice::Both);
    assert_eq!(chosen_jei.side_note, None, "o lado veio do Modrinth");
}

/// A dependência comum pela CurseForge também cai no nó do Modrinth quando só a CurseForge a
/// pede num nível e o Modrinth no seguinte (fica o do Modrinth, com os dois pais).
#[tokio::test]
async fn no_da_curseforge_cede_ao_do_modrinth_no_nivel_seguinte() {
    let mut projects = mezz_mr_projects();
    projects.push(mr_project("mrMid0001", "meio", "Meio"));
    let mut versions = mezz_mr_versions();
    // O `MezzConfigGUI` pede o `MezzConfig` por um intermediário: um nível depois do JEI.
    versions[2] = mr_version(
        "vGui00001",
        MR_MEZZ_GUI,
        "2.0.0",
        "6666666666666666666666666666666666666666",
        None,
        &[("mrMid0001", "required")],
    );
    versions.push(mr_version(
        "vMid00001",
        "mrMid0001",
        "1.0",
        "8888888888888888888888888888888888888888",
        None,
        &[(MR_MEZZ, "required")],
    ));
    let modrinth = modrinth_mock(projects, versions).await;
    let curseforge = MockServer::start().await;
    curseforge_mock(&curseforge, mezz_cf_projects(), mezz_cf_files()).await;
    let sources = add_sources(&modrinth, &curseforge);
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fabric_target(root);
    refresh(root).await;

    let plan = plan_of(
        &sources,
        root,
        vec![
            choice(SourceId::Curseforge, CF_JEI),
            choice(SourceId::Modrinth, MR_MEZZ_GUI),
        ],
    )
    .await;
    let libraries: Vec<_> = plan
        .nodes
        .iter()
        .filter(|node| node.role == NodeRole::Required && node.project_id != "mrMid0001")
        .collect();
    assert_eq!(libraries.len(), 1, "{plan:#?}");
    assert_eq!(libraries[0].key, format!("modrinth:{MR_MEZZ}"));
    assert_eq!(
        libraries[0].required_by,
        [
            format!("curseforge:{CF_JEI}"),
            "modrinth:mrMid0001".to_owned()
        ]
    );
}

/// O pedido com o mesmo mod pelas duas fontes grava um `.pw.toml` só.
#[tokio::test]
async fn gravar_dois_itens_equivalentes_grava_um_so() {
    let (_modrinth, _curseforge, sources) = mezz_sources().await;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fabric_target(root);
    refresh(root).await;
    let Some(cli) = packwiz(root) else { return };
    let request = AddApplyRequest {
        items: vec![
            ApplyItem {
                source: SourceId::Modrinth,
                project_id: MR_MEZZ.into(),
                version_id: "vMezz0001".into(),
                side: None,
                replaces: None,
            },
            ApplyItem {
                source: SourceId::Curseforge,
                project_id: CF_MEZZ.to_string(),
                version_id: (CF_MEZZ * 10).to_string(),
                side: None,
                replaces: None,
            },
        ],
    };
    let result = add_apply(root, &sources, &request, &cli, &CancellationToken::new())
        .await
        .unwrap();
    let paths: Vec<&str> = result.added.iter().map(|item| item.path.as_str()).collect();
    assert_eq!(paths, ["mods/mezz-lib.pw.toml"]);
    let mods: Vec<String> = fs::read_dir(root.join("mods"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(mods, ["mezz-lib.pw.toml"]);
    assert_conforming(root).await;
}

/// proj-add-6: num pack que aceita dois loaders (NeoForge 1.20.1 também roda mods de Forge), a
/// CurseForge é consultada uma vez por loader, ao mesmo tempo. O servidor só responde depois de
/// receber as duas consultas: em série, a primeira nunca teria resposta.
#[tokio::test]
async fn curseforge_consulta_os_loaders_ao_mesmo_tempo() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1/", listener.local_addr().unwrap());
    let server = async move {
        let mut waiting = Vec::new();
        let mut asked = Vec::new();
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut head = Vec::new();
            while !head.windows(4).any(|end| end == b"\r\n\r\n") {
                assert_ne!(stream.read_buf(&mut head).await.unwrap(), 0);
            }
            let head = String::from_utf8(head).unwrap();
            asked.push(head.lines().next().unwrap().to_owned());
            waiting.push(stream);
        }
        for (request, mut stream) in asked.into_iter().zip(waiting) {
            // `modLoaderType`: 1 é o Forge, 6 é o NeoForge.
            let (on, file_id) = if request.contains("modLoaderType=6") {
                (NEOFORGE_1_20_1, 9_006)
            } else {
                assert!(request.contains("modLoaderType=1"), "{request}");
                (FORGE_1_20_1, 9_001)
            };
            let file = xaero_file(on, file_id, "2026-08-01T10:00:00Z", None);
            let body = json!({
                "data": [file],
                "pagination": {"index": 0, "pageSize": 50, "resultCount": 1, "totalCount": 1}
            })
            .to_string();
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(answer.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        }
    };
    let temp = tempfile::tempdir().unwrap();
    pack(temp.path(), "1.20.1", Loader::NeoForge);
    let target = PackTarget::read(temp.path()).unwrap();
    let client =
        CurseforgeClient::with_base_url(http(), &base, Some(SecretString::from(KEY.to_owned())))
            .unwrap();
    let source = CurseforgeAdd::new(client);
    let project = SourceProject {
        source: SourceId::Curseforge,
        id: CF_XAERO.to_string(),
        slug: "xaeros-minimap".into(),
        title: "Xaero's Minimap".into(),
        summary: String::new(),
        kind: Some(ProjectKind::Mod),
        icon_url: None,
        side: None,
    };
    let cancel = CancellationToken::new();
    // O prazo só serve para o teste acabar quando as consultas não andam juntas.
    let (versions, ()) = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        tokio::join!(
            source.compatible_versions(&project, &target, &cancel),
            server
        )
    })
    .await
    .expect("as consultas por loader não foram feitas ao mesmo tempo");
    let ids: Vec<String> = versions.unwrap().into_iter().map(|v| v.id).collect();
    assert_eq!(ids, ["9006", "9001"], "o loader do pack primeiro");
}

// --- Nomes iguais entre tipos diferentes (proj-add-4) -------------------------------------

/// Um resource pack da CurseForge com o nome do JEI e outro com o nome da "Mezz Lib": nenhum
/// deles é o mod do Modrinth.
fn pack_with_namesakes(root: &Path) {
    pack(root, "1.21.1", Loader::Fabric);
    for (stem, name, id) in [("jei", "Just Enough Items", 1), ("mezz-lib", "Mezz Lib", 2)] {
        let metafile = Metafile::curseforge(
            &CurseForgeFile {
                name: name.into(),
                project_id: id,
                file_id: id * 10,
                filename: format!("{stem}.zip"),
                hash_format: HashFormat::Sha1,
                hash: format!("{id:0>40}"),
            },
            Side::Client,
        );
        write(
            root,
            &format!("resourcepacks/{stem}.pw.toml"),
            &metafile.to_toml_string(),
        );
    }
    let index = PackIndex {
        hash_format: "sha256".into(),
        files: ["jei", "mezz-lib"]
            .map(|stem| IndexEntry::new(&format!("resourcepacks/{stem}.pw.toml"), "00"))
            .into(),
    };
    write(root, "index.toml", &index.to_toml_string());
}

/// proj-add-4: a biblioteca que um mod exige entra mesmo que o pack tenha um resource pack com
/// o nome dela, e um mod não é oferecido para substituir um resource pack de mesmo nome.
#[tokio::test]
async fn resource_pack_de_mesmo_nome_nao_e_o_mod() {
    let (_modrinth, _curseforge, sources) = mezz_sources().await;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    pack_with_namesakes(root);

    let plan = plan_of(
        &sources,
        root,
        vec![
            choice(SourceId::Modrinth, MR_MEZZ_GUI),
            choice(SourceId::Modrinth, MR_JEI),
        ],
    )
    .await;
    assert_eq!(plan.pack_item_count, 2, "{plan:#?}");
    assert!(plan.installed.is_empty(), "{plan:#?}");
    let library = plan.nodes.iter().find(|node| node.project_id == MR_MEZZ);
    assert_eq!(
        library.map(|node| node.role),
        Some(NodeRole::Required),
        "{plan:#?}"
    );
    assert!(plan.duplicates.is_empty(), "{plan:#?}");
}

/// proj-add-4: um mod e um resource pack de mesmo nome escolhidos juntos são dois itens.
#[tokio::test]
async fn mod_e_resource_pack_de_mesmo_nome_escolhidos_juntos_sao_dois() {
    let modrinth = modrinth_mock(mezz_mr_projects(), mezz_mr_versions()).await;
    let curseforge = MockServer::start().await;
    let mut resource_pack = cf_project(920_100, "jade", "Jade", "outra", false);
    // Classe 12: resource packs.
    resource_pack["classId"] = 12.into();
    let file = cf_file(920_100, 9_201_000, "jade.zip", &"9".repeat(40), &[]);
    curseforge_mock(&curseforge, vec![resource_pack], vec![file]).await;
    let sources = add_sources(&modrinth, &curseforge);
    let temp = tempfile::tempdir().unwrap();
    fabric_target(temp.path());

    let plan = plan_of(
        &sources,
        temp.path(),
        vec![
            choice(SourceId::Modrinth, MR_JADE),
            choice(SourceId::Curseforge, 920_100),
        ],
    )
    .await;
    let kinds: Vec<(&str, ProjectKind)> = plan
        .nodes
        .iter()
        .filter(|node| node.role == NodeRole::Chosen)
        .map(|node| (node.title.as_str(), node.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Jade", ProjectKind::Mod),
            ("Jade", ProjectKind::ResourcePack)
        ],
        "{plan:#?}"
    );
}
