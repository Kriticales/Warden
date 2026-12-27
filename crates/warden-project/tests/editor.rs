//! Aceite do editor do pack (P1-08): inventário, detalhes, lado, remover e informações, com o
//! sidecar real do packwiz quando disponível e sem rede (porta fechada no lugar das APIs).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use warden_catalog::Loader;
use warden_core::CancellationToken;
use warden_curseforge::{CurseforgeClient, SecretString};
use warden_http::{HttpClient, HttpConfig};
use warden_modrinth::{MetadataCache, ModrinthClient, Project, UnixClock, Version};
use warden_packwiz::{
    CurseForgeFile, HashFormat, IndexEntry, Metafile, ModrinthFile, PackIndex, PackManifest, Side,
};
use warden_packwiz_cli::{Packwiz, RunContext};
use warden_project::ProjectErrorCode as Code;
use warden_project::create::{CreatePack, create};
use warden_project::details::{DescriptionFormat, DetailsSource, item_details};
use warden_project::inventory::{ItemSide, ItemSource, ItemState, inventory};
use warden_project::meta::{MetaUpdate, read_meta, update_meta};
use warden_project::registry::Registry;
use warden_project::remove::{
    ItemRecovery, Recovery, direct_dependencies, recovery, removal_plan, remove, remove_with,
};
use warden_project::side::{SideChoice, set_sides};
use warden_versioning::{Identity, Moment, PackRepo, SaveVersion, Snapshot};

const SODIUM_PROJECT: &str =
    include_str!("../../warden-modrinth/tests/fixtures/http/2026-10-04-project-sodium.json");
const SODIUM_VERSION: &str =
    include_str!("../../warden-modrinth/tests/fixtures/http/2026-10-04-version-SMxNOGZ6.json");
const PROJECTS_3: &str =
    include_str!("../../warden-modrinth/tests/fixtures/http/2026-10-04-projects-3.json");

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

/// Endereço local em que nada escuta: simula "sem internet".
fn closed_port() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    format!("http://127.0.0.1:{port}/")
}

fn offline_http() -> HttpClient {
    let mut config = HttpConfig::for_version("1");
    config.max_retries = 0;
    HttpClient::new(config).unwrap()
}

struct Offline {
    modrinth: ModrinthClient,
    cache: MetadataCache,
    now: Arc<AtomicI64>,
}

fn offline_modrinth() -> Offline {
    let now = Arc::new(AtomicI64::new(1_790_000_000));
    let reader = Arc::clone(&now);
    let clock: UnixClock = Arc::new(move || reader.load(Ordering::SeqCst));
    let cache = MetadataCache::in_memory(Some(clock)).unwrap();
    let modrinth =
        ModrinthClient::with_base_url(offline_http(), &closed_port(), Some(cache.clone())).unwrap();
    Offline {
        modrinth,
        cache,
        now,
    }
}

async fn put_project(cache: &MetadataCache, json: &str) {
    let project: Project = serde_json::from_str(json).unwrap();
    cache
        .put_projects(vec![(project, json.to_owned())])
        .await
        .unwrap();
}

async fn put_version(cache: &MetadataCache, json: &str) {
    let version: Version = serde_json::from_str(json).unwrap();
    cache
        .put_versions(vec![(version, json.to_owned())], true)
        .await
        .unwrap();
}

fn write(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

fn modrinth_metafile(title: &str, project: &str, version: &str, filename: &str) -> Metafile {
    Metafile::modrinth(
        &ModrinthFile {
            title: title.into(),
            project_id: project.into(),
            version_id: version.into(),
            filename: filename.into(),
            url: format!("https://cdn.modrinth.com/data/{project}/versions/{version}/{filename}"),
            hash_format: HashFormat::Sha512,
            hash: "ab".repeat(64),
        },
        Side::Both,
    )
}

fn curseforge_metafile() -> Metafile {
    Metafile::curseforge(
        &CurseForgeFile {
            name: "Just Enough Items (JEI)".into(),
            project_id: 238_222,
            file_id: 5_101_366,
            filename: "jei-1.20.1-forge-15.2.0.27.jar".into(),
            hash_format: HashFormat::Sha1,
            hash: "0123456789abcdef0123456789abcdef01234567".into(),
        },
        Side::Client,
    )
}

/// Pack escrito à mão (sem packwiz), com o índice listando os arquivos dados.
fn manual_pack(root: &Path, files: &[(&str, String)]) {
    write(
        root,
        "pack.toml",
        &PackManifest::new("Manual", "1.21.1").to_toml_string(),
    );
    let index = PackIndex {
        hash_format: "sha256".into(),
        files: files
            .iter()
            .map(|(path, _)| IndexEntry::new(path, "00"))
            .collect(),
    };
    write(root, "index.toml", &index.to_toml_string());
    for (path, text) in files {
        write(root, path, text);
    }
}

#[tokio::test]
async fn ca_t06_01_um_metafile_invalido_nao_derruba_os_outros_99() {
    let temp = tempfile::tempdir().unwrap();
    let mut files: Vec<(String, String)> = (0..99)
        .map(|n| {
            (
                format!("mods/mod{n:03}.pw.toml"),
                Metafile::url(
                    &format!("Mod {n:03}"),
                    &format!("https://example.org/mod{n:03}.jar"),
                    "00",
                )
                .unwrap()
                .to_toml_string(),
            )
        })
        .collect();
    files.push((
        "mods/quebrado.pw.toml".into(),
        "name = \"Quebrado\"\nfilename = \n".into(),
    ));
    let borrowed: Vec<(&str, String)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.clone()))
        .collect();
    manual_pack(temp.path(), &borrowed);
    let result = inventory(temp.path(), None).await.unwrap();
    assert_eq!(result.items.len(), 100);
    assert!(result.index_error.is_none());
    let invalid: Vec<_> = result
        .items
        .iter()
        .filter(|item| item.state == ItemState::Invalid)
        .collect();
    assert_eq!(invalid.len(), 1);
    assert_eq!(invalid[0].path, "mods/quebrado.pw.toml");
    assert!(invalid[0].error.is_some());
    let valid = result
        .items
        .iter()
        .filter(|item| item.state == ItemState::Ok)
        .count();
    assert_eq!(valid, 99);
    assert_eq!(result.items[0].name, "Mod 000");
    assert_eq!(result.items[0].version.as_deref(), Some("mod000"));
}

fn looks_like_internal_id(version: &str) -> bool {
    (version.len() == 8 && version.chars().all(|c| c.is_ascii_alphanumeric()))
        || version.chars().all(|c| c.is_ascii_digit())
}

#[tokio::test]
async fn ca_t06_02_versao_legivel_do_cache_e_nunca_um_id() {
    let temp = tempfile::tempdir().unwrap();
    let offline = offline_modrinth();
    put_project(&offline.cache, SODIUM_PROJECT).await;
    put_version(&offline.cache, SODIUM_VERSION).await;
    // Cache vencido e sem internet: o inventário usa o que houver.
    offline.now.fetch_add(48 * 60 * 60, Ordering::SeqCst);
    manual_pack(
        temp.path(),
        &[
            (
                "mods/sodium.pw.toml",
                modrinth_metafile(
                    "Sodium",
                    "AANobbMI",
                    "SMxNOGZ6",
                    "sodium-fabric-0.8.13+mc1.21.1.jar",
                )
                .to_toml_string(),
            ),
            (
                "mods/lithium.pw.toml",
                modrinth_metafile(
                    "Lithium",
                    "gvQqBUqZ",
                    "Abc12345",
                    "lithium-fabric-0.15.0+mc1.21.1.jar",
                )
                .to_toml_string(),
            ),
            ("mods/jei.pw.toml", curseforge_metafile().to_toml_string()),
        ],
    );
    let result = inventory(temp.path(), Some(&offline.modrinth))
        .await
        .unwrap();
    let by_path = |path: &str| result.items.iter().find(|i| i.path == path).unwrap();
    let sodium = by_path("mods/sodium.pw.toml");
    assert_eq!(sodium.version.as_deref(), Some("mc1.21.1-0.8.13-fabric"));
    assert!(
        sodium
            .summary
            .as_deref()
            .unwrap()
            .starts_with("A high-performance")
    );
    assert!(sodium.icon_url.is_some());
    assert_eq!(sodium.key, "modrinth:AANobbMI");
    // Sem cache da versão: o nome do arquivo, não o ID.
    let lithium = by_path("mods/lithium.pw.toml");
    assert_eq!(
        lithium.version.as_deref(),
        Some("lithium-fabric-0.15.0+mc1.21.1")
    );
    let jei = by_path("mods/jei.pw.toml");
    assert_eq!(jei.source, ItemSource::Curseforge);
    assert_eq!(jei.version.as_deref(), Some("jei-1.20.1-forge-15.2.0.27"));
    assert_eq!(jei.side, ItemSide::Client);
    for item in &result.items {
        let version = item.version.as_deref().unwrap();
        assert!(!looks_like_internal_id(version), "{version}");
    }
}

/// acab-39: sem internet, um mod sem cópia no cache custa uma ida à rede por minuto, não uma (ou
/// duas, com a versão) a cada releitura da lista.
#[tokio::test]
async fn sem_internet_reler_a_lista_nao_tenta_a_rede_de_novo() {
    let temp = tempfile::tempdir().unwrap();
    let offline = offline_modrinth();
    put_project(&offline.cache, SODIUM_PROJECT).await;
    put_version(&offline.cache, SODIUM_VERSION).await;
    let metafile = |title, project, version, file| {
        modrinth_metafile(title, project, version, file).to_toml_string()
    };
    manual_pack(
        temp.path(),
        &[
            (
                "mods/sodium.pw.toml",
                metafile("Sodium", "AANobbMI", "SMxNOGZ6", "sodium.jar"),
            ),
            (
                "mods/lithium.pw.toml",
                metafile("Lithium", "gvQqBUqZ", "Abc12345", "lithium.jar"),
            ),
        ],
    );
    for _ in 0..2 {
        let result = inventory(temp.path(), Some(&offline.modrinth))
            .await
            .unwrap();
        // O que está guardado aparece nas duas leituras.
        let [lithium, sodium] = result.items.as_slice() else {
            panic!("{:?}", result.items);
        };
        assert_eq!(sodium.version.as_deref(), Some("mc1.21.1-0.8.13-fabric"));
        assert!(sodium.summary.is_some());
        assert_eq!(lithium.version.as_deref(), Some("lithium"));
        assert_eq!(offline.modrinth.request_count(), 1);
    }
    // Passado um minuto, tenta de novo.
    offline.now.fetch_add(60, Ordering::SeqCst);
    inventory(temp.path(), Some(&offline.modrinth))
        .await
        .unwrap();
    assert_eq!(offline.modrinth.request_count(), 2);
}

#[tokio::test]
async fn ca_t07_02_sem_internet_modrinth_abre_do_cache_e_curseforge_mostra_o_pw_toml() {
    let temp = tempfile::tempdir().unwrap();
    let offline = offline_modrinth();
    put_project(&offline.cache, SODIUM_PROJECT).await;
    put_version(&offline.cache, SODIUM_VERSION).await;
    offline.now.fetch_add(48 * 60 * 60, Ordering::SeqCst);
    let jei = curseforge_metafile();
    manual_pack(
        temp.path(),
        &[
            (
                "mods/sodium.pw.toml",
                modrinth_metafile(
                    "Sodium",
                    "AANobbMI",
                    "SMxNOGZ6",
                    "sodium-fabric-0.8.13+mc1.21.1.jar",
                )
                .to_toml_string(),
            ),
            ("mods/jei.pw.toml", jei.to_toml_string()),
            ("mods/local.jar", "jar".into()),
        ],
    );
    let cf = CurseforgeClient::with_base_url(
        offline_http(),
        &closed_port(),
        Some(SecretString::from("chave-de-teste".to_owned())),
    )
    .unwrap();
    let details = item_details(
        temp.path(),
        "mods/sodium.pw.toml",
        Some(&offline.modrinth),
        Some(&cf),
        None,
    )
    .await
    .unwrap();
    assert_eq!(details.source, DetailsSource::Cache);
    assert_eq!(details.title, "Sodium");
    assert_eq!(
        details.page_url.as_deref(),
        Some("https://modrinth.com/mod/sodium")
    );
    assert_eq!(details.description_format, DescriptionFormat::Markdown);
    assert!(details.description.is_some());
    let version = details.version.unwrap();
    assert_eq!(version.number, "mc1.21.1-0.8.13-fabric");
    assert_eq!(version.loaders, ["fabric"]);
    assert_eq!(version.size_bytes, Some(1_574_609.0));
    assert!(details.changelog.is_some());
    assert_eq!(details.file.unwrap().hash_format, "sha512");

    let details = item_details(
        temp.path(),
        "mods/jei.pw.toml",
        Some(&offline.modrinth),
        Some(&cf),
        None,
    )
    .await
    .unwrap();
    assert_eq!(details.source, DetailsSource::Offline);
    assert_eq!(details.title, "Just Enough Items (JEI)");
    assert_eq!(details.item.side, ItemSide::Client);
    assert_eq!(details.description_format, DescriptionFormat::Html);
    let file = details.file.unwrap();
    assert_eq!(file.file_name, "jei-1.20.1-forge-15.2.0.27.jar");
    assert_eq!(file.hash_format, "sha1");
    assert_eq!(file.hash, jei.download.hash);

    // Sem chave da CurseForge.
    let no_key = CurseforgeClient::with_base_url(offline_http(), &closed_port(), None).unwrap();
    let details = item_details(temp.path(), "mods/jei.pw.toml", None, Some(&no_key), None)
        .await
        .unwrap();
    assert_eq!(details.source, DetailsSource::NoKey);
    assert!(details.file.is_some());

    // Arquivo local: sem fonte, com o hash do índice.
    let details = item_details(temp.path(), "mods/local.jar", None, None, None)
        .await
        .unwrap();
    assert_eq!(details.source, DetailsSource::None);
    assert_eq!(details.file.unwrap().hash_format, "sha256");

    let error = item_details(temp.path(), "mods/nada.pw.toml", None, None, None)
        .await
        .unwrap_err();
    assert_eq!(error.code, Code::ItemNotFound);
    assert_eq!(error.params["path"], "mods/nada.pw.toml");
}

#[tokio::test]
async fn detalhes_do_modrinth_dentro_da_validade_contam_como_atuais() {
    let temp = tempfile::tempdir().unwrap();
    let offline = offline_modrinth();
    put_project(&offline.cache, SODIUM_PROJECT).await;
    manual_pack(
        temp.path(),
        &[(
            "mods/sodium.pw.toml",
            modrinth_metafile("Sodium", "AANobbMI", "SMxNOGZ6", "sodium.jar").to_toml_string(),
        )],
    );
    let details = item_details(
        temp.path(),
        "mods/sodium.pw.toml",
        Some(&offline.modrinth),
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(details.source, DetailsSource::Live);
    // A versão não estava no cache e a rede falhou: o painel continua sem ela.
    assert!(details.version.is_none());
    assert_eq!(details.item.version.as_deref(), Some("sodium"));

    // Sem cache nenhum e sem internet.
    let empty = offline_modrinth();
    let details = item_details(
        temp.path(),
        "mods/sodium.pw.toml",
        Some(&empty.modrinth),
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(details.source, DetailsSource::Offline);
    assert_eq!(details.title, "Sodium");
}

#[tokio::test]
async fn dependencias_diretas_pelo_cache_do_modrinth() {
    let temp = tempfile::tempdir().unwrap();
    let offline = offline_modrinth();
    let projects: Vec<serde_json::Value> = serde_json::from_str(PROJECTS_3).unwrap();
    for project in &projects {
        put_project(&offline.cache, &project.to_string()).await;
    }
    // Versão real do Sodium com uma dependência obrigatória da Fabric API acrescentada.
    let mut sodium: serde_json::Value = serde_json::from_str(SODIUM_VERSION).unwrap();
    sodium["dependencies"] = serde_json::json!([
        { "project_id": "P7dR8mSH", "version_id": null, "file_name": null, "dependency_type": "required" },
        { "project_id": "gvQqBUqZ", "version_id": null, "file_name": null, "dependency_type": "optional" },
        { "project_id": "naoestaa", "version_id": null, "file_name": null, "dependency_type": "required" }
    ]);
    put_version(&offline.cache, &sodium.to_string()).await;
    manual_pack(
        temp.path(),
        &[
            (
                "mods/sodium.pw.toml",
                modrinth_metafile("Sodium", "AANobbMI", "SMxNOGZ6", "sodium.jar").to_toml_string(),
            ),
            (
                "mods/fabric-api.pw.toml",
                modrinth_metafile("Fabric API", "P7dR8mSH", "Fapi0001", "fabric-api.jar")
                    .to_toml_string(),
            ),
            (
                "mods/lithium.pw.toml",
                modrinth_metafile("Lithium", "gvQqBUqZ", "Lith0001", "lithium.jar")
                    .to_toml_string(),
            ),
        ],
    );
    let result = inventory(temp.path(), Some(&offline.modrinth))
        .await
        .unwrap();
    let deps = direct_dependencies(&result, Some(&offline.modrinth)).await;
    assert_eq!(deps["modrinth:AANobbMI"], ["modrinth:P7dR8mSH"]);
    assert!(!deps.contains_key("modrinth:gvQqBUqZ"));
    assert!(direct_dependencies(&result, None).await.is_empty());
    // As relações da API alimentam o grafo da D-07, que responde a cadeia (P1-15).
    let affected = graph_affected(&result, &deps, &["mods/fabric-api.pw.toml"]);
    let plan = removal_plan(
        &result,
        &["mods/fabric-api.pw.toml".into()],
        &affected,
        Vec::new(),
        &[],
    )
    .unwrap();
    assert_eq!(plan.targets[0].name, "Fabric API");
    assert_eq!(plan.dependents.len(), 1);
    assert_eq!(plan.dependents[0].name, "Sodium");
    assert_eq!(plan.dependents[0].needs, ["Fabric API"]);
    assert_eq!(plan.dependents[0].depth, 1);
}

/// O que deixa de funcionar sem `paths`, pelo grafo da D-07 montado com as relações da API.
fn graph_affected(
    inventory: &warden_project::inventory::Inventory,
    deps: &warden_project::remove::DependencyMap,
    paths: &[&str],
) -> Vec<warden_project::remove::AffectedItem> {
    use warden_diagnostics::graph::{Graph, GraphInput, GraphItem};
    let path_of = |key: &str| {
        inventory
            .items
            .iter()
            .find(|item| item.key == key)
            .map(|item| item.path.clone())
    };
    let items = inventory
        .items
        .iter()
        .map(|item| GraphItem {
            path: item.path.clone(),
            name: item.name.clone(),
            jar: None,
            api_required: deps
                .get(&item.key)
                .map(|needs| needs.iter().filter_map(|key| path_of(key)).collect())
                .unwrap_or_default(),
        })
        .collect();
    let graph = Graph::build(&GraphInput {
        loader: warden_jarmeta::Loader::Fabric,
        items,
        additions: None,
        inferred: Vec::new(),
    });
    let paths: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
    graph
        .dependents(&paths)
        .unwrap()
        .affected
        .into_iter()
        .map(|affected| warden_project::remove::AffectedItem {
            path: affected.item.path,
            depth: affected.depth,
            needs: affected.needs.into_iter().map(|n| n.name).collect(),
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Com o packwiz real.

fn services(root: &Path, binary: PathBuf) -> (Registry, Packwiz) {
    fs::create_dir_all(root.join("dados")).unwrap();
    (
        Registry::open(root.join("dados/packs.json")).unwrap(),
        Packwiz::new(
            binary,
            root.join("dados/cache"),
            root.join("dados/config.toml"),
        ),
    )
}

/// Pack criado pelo Warden (P1-07) com `count` mods do Modrinth, já indexados pelo packwiz.
async fn real_pack(root: &Path, binary: PathBuf, count: usize) -> (PathBuf, Packwiz) {
    let (registry, cli) = services(root, binary);
    let made = create(
        &CreatePack {
            name: "Pack Editor".into(),
            author: "Autor".into(),
            description: "Descrição".into(),
            destination: Some(root.join("pack")),
            minecraft: "1.20.1".into(),
            loader: Some(Loader::Fabric),
            loader_version: Some("0.16.14".into()),
        },
        root,
        &registry,
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    for n in 0..count {
        write(
            &made.path,
            &format!("mods/mod{n:02}.pw.toml"),
            &modrinth_metafile(
                &format!("Mod {n:02}"),
                &format!("proj{n:04}"),
                &format!("vers{n:04}"),
                &format!("mod{n:02}-1.0.{n}.jar"),
            )
            .to_toml_string(),
        );
    }
    refresh(&cli, &made.path).await;
    (made.path, cli)
}

async fn refresh(cli: &Packwiz, path: &Path) {
    cli.refresh(path, false, RunContext::new(&CancellationToken::new()))
        .await
        .unwrap();
}

/// Confere que um `refresh` seguinte não muda o manifesto nem o índice.
async fn assert_refresh_is_noop(cli: &Packwiz, path: &Path) {
    let manifest = fs::read(path.join("pack.toml")).unwrap();
    let index = fs::read(path.join("index.toml")).unwrap();
    refresh(cli, path).await;
    assert_eq!(fs::read(path.join("pack.toml")).unwrap(), manifest);
    assert_eq!(fs::read(path.join("index.toml")).unwrap(), index);
}

fn changed_lines(before: &str, after: &str) -> Vec<(String, String)> {
    let before: Vec<&str> = before.lines().collect();
    let after: Vec<&str> = after.lines().collect();
    assert_eq!(before.len(), after.len(), "número de linhas mudou");
    before
        .iter()
        .zip(&after)
        .filter(|(a, b)| a != b)
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

fn index_of(path: &Path) -> PackIndex {
    warden_packwiz::read_pack(path)
        .unwrap()
        .index
        .unwrap()
        .value
}

#[tokio::test]
async fn ca_t06_03_lado_de_10_mods_muda_so_a_linha_side_com_um_refresh() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli) = real_pack(temp.path(), binary, 10).await;
    let paths: Vec<String> = (0..10).map(|n| format!("mods/mod{n:02}.pw.toml")).collect();
    let before: Vec<String> = paths
        .iter()
        .map(|p| fs::read_to_string(pack.join(p)).unwrap())
        .collect();
    let index_before = index_of(&pack);
    let ignore_before = fs::read(pack.join(".packwizignore")).unwrap();
    let written = set_sides(
        &pack,
        &paths,
        SideChoice::Client,
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(written, paths);
    for (path, old) in paths.iter().zip(&before) {
        let new = fs::read_to_string(pack.join(path)).unwrap();
        assert_eq!(
            changed_lines(old, &new),
            [("side = \"both\"".to_owned(), "side = \"client\"".to_owned())],
            "{path}"
        );
    }
    let index_after = index_of(&pack);
    for path in &paths {
        assert_ne!(
            index_before.entry(path).unwrap().hash,
            index_after.entry(path).unwrap().hash,
            "{path}"
        );
    }
    assert_eq!(index_before.files.len(), index_after.files.len());
    assert_eq!(
        fs::read(pack.join(".packwizignore")).unwrap(),
        ignore_before
    );
    assert_refresh_is_noop(&cli, &pack).await;
    let listed = inventory(&pack, None).await.unwrap();
    assert!(
        listed
            .items
            .iter()
            .all(|item| item.side == ItemSide::Client)
    );
    // Pedir de novo o mesmo lado não muda nada.
    let again = set_sides(
        &pack,
        &paths,
        SideChoice::Client,
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(again.is_empty());
}

#[tokio::test]
async fn ca_t06_04_remover_apaga_o_pw_toml_e_a_entrada_do_indice() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli) = real_pack(temp.path(), binary, 3).await;
    let removed = remove(
        &pack,
        &["mods/mod01.pw.toml".into()],
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(removed, ["mods/mod01.pw.toml"]);
    assert!(!pack.join("mods/mod01.pw.toml").exists());
    let index = index_of(&pack);
    assert!(index.entry("mods/mod01.pw.toml").is_none());
    assert!(index.entry("mods/mod00.pw.toml").is_some());
    assert_refresh_is_noop(&cli, &pack).await;
    let error = remove(
        &pack,
        &["mods/mod01.pw.toml".into()],
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, Code::ItemNotFound);
}

/// ARCHITECTURE §11: remover dois ou mais itens guarda antes um ponto de segurança, com o que
/// ainda não estava em versão nenhuma (como um jar posto à mão).
#[tokio::test]
async fn remover_dois_itens_cria_antes_um_ponto_de_seguranca() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli) = real_pack(temp.path(), binary, 3).await;
    write(&pack, "mods/solto.jar", "conteúdo");
    let trash = temp.path().join("lixeira");
    fs::create_dir_all(&trash).unwrap();
    let cancel = CancellationToken::new();
    let repo = PackRepo::open(&pack).unwrap();

    // Um item só fica fora da lista da ARCHITECTURE, mesmo pedido duas vezes.
    let one = "mods/mod00.pw.toml".to_owned();
    remove(&pack, &[one.clone(), one], &cli, &cancel)
        .await
        .unwrap();
    assert!(repo.safety_points().unwrap().is_empty());

    let paths = ["mods/mod01.pw.toml".to_owned(), "mods/solto.jar".to_owned()];
    let removed = remove_with(&pack, &paths, &cli, &cancel, fake_trash(&trash))
        .await
        .unwrap();
    assert_eq!(removed, paths);
    let points = repo.safety_points().unwrap();
    assert_eq!(points.len(), 1, "{points:?}");
    assert_eq!(points[0].reason, "antes de remover 2 itens");
    let kept = repo
        .files_at(&Snapshot::SafetyPoint(points[0].name.clone()))
        .unwrap();
    for path in &paths {
        assert!(!pack.join(path).exists(), "{path}");
        assert!(kept.contains(path), "{path} fora do ponto: {kept:?}");
    }
}

/// Pack com `mods/caseiro.jar` no índice e uma regra do dono que deixa os jars fora do git, mais
/// a pasta que faz de Lixeira (nenhum teste toca na do sistema).
async fn pack_with_ignored_jar(root: &Path, binary: PathBuf) -> (PathBuf, Packwiz, PathBuf) {
    let (pack, cli) = real_pack(root, binary, 2).await;
    let mut rules = fs::read(pack.join(".gitignore")).unwrap();
    rules.extend_from_slice(b"*.jar\n");
    fs::write(pack.join(".gitignore"), rules).unwrap();
    write(&pack, "mods/caseiro.jar", "feito em casa");
    refresh(&cli, &pack).await;
    assert!(index_of(&pack).entry("mods/caseiro.jar").is_some());
    let trash = root.join("lixeira");
    fs::create_dir_all(&trash).unwrap();
    (pack, cli, trash)
}

/// Lixeira simulada: move o arquivo para a pasta `trash`.
fn fake_trash(trash: &Path) -> impl Fn(&Path) -> Result<(), String> + Send + 'static {
    let trash = trash.to_path_buf();
    move |path| fs::rename(path, trash.join(path.file_name().unwrap())).map_err(|e| e.to_string())
}

/// O que o `.gitignore` exclui não está em ponto nem versão nenhuma: apagar seria de vez
/// (ADR-0081).
#[tokio::test]
async fn remover_jar_local_ignorado_pelo_git_vai_para_a_lixeira() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_ignored_jar(temp.path(), binary).await;
    let paths = [
        "mods/caseiro.jar".to_owned(),
        "mods/mod00.pw.toml".to_owned(),
    ];

    let removed = remove_with(
        &pack,
        &paths,
        &cli,
        &CancellationToken::new(),
        fake_trash(&trash),
    )
    .await
    .unwrap();

    assert_eq!(removed, paths);
    assert_eq!(
        fs::read_to_string(trash.join("caseiro.jar")).ok(),
        Some("feito em casa".to_owned())
    );
    // O que o ponto de segurança guarda não enche a Lixeira.
    assert!(!trash.join("mod00.pw.toml").exists());
    let index = index_of(&pack);
    for path in &paths {
        assert!(!pack.join(path).exists(), "{path}");
        assert!(index.entry(path).is_none(), "{path} ainda no índice");
    }
    assert_refresh_is_noop(&cli, &pack).await;
}

#[tokio::test]
async fn remover_so_um_jar_ignorado_pelo_git_tambem_vai_para_a_lixeira() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_ignored_jar(temp.path(), binary).await;
    let path = "mods/caseiro.jar".to_owned();

    let removed = remove_with(
        &pack,
        std::slice::from_ref(&path),
        &cli,
        &CancellationToken::new(),
        fake_trash(&trash),
    )
    .await
    .unwrap();

    assert_eq!(removed, [path.as_str()]);
    assert_eq!(
        fs::read_to_string(trash.join("caseiro.jar")).ok(),
        Some("feito em casa".to_owned())
    );
    assert!(index_of(&pack).entry(&path).is_none());
    // Um item só continua sem criar ponto (ARCHITECTURE §11).
    let repo = PackRepo::open(&pack).unwrap();
    assert!(repo.safety_points().unwrap().is_empty());
}

/// Pack com `mods/caseiro.jar` no índice, sem regra que o deixe fora do git e sem versão salva,
/// mais a pasta que faz de Lixeira.
async fn pack_with_own_jar(root: &Path, binary: PathBuf) -> (PathBuf, Packwiz, PathBuf) {
    let (pack, cli) = real_pack(root, binary, 2).await;
    write(&pack, "mods/caseiro.jar", "feito em casa");
    refresh(&cli, &pack).await;
    assert!(index_of(&pack).entry("mods/caseiro.jar").is_some());
    let trash = root.join("lixeira");
    fs::create_dir_all(&trash).unwrap();
    (pack, cli, trash)
}

/// "Salvar versão" com o que está na pasta agora.
fn save_version(pack: &Path, version: &str) {
    PackRepo::open(pack)
        .unwrap()
        .save_version(&SaveVersion {
            version,
            tag_message: "mudanças",
            identity: &Identity::for_pack("Autor", None),
            when: Moment::now_utc(),
            mark_final: false,
        })
        .unwrap();
}

/// Decisão do dono de 25/12/2026 (ADR-0081): removido sozinho, nenhum ponto de segurança guarda
/// o arquivo; sem a Lixeira ele sumiria de vez.
#[tokio::test]
async fn remover_so_um_jar_nunca_salvo_vai_para_a_lixeira() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_own_jar(temp.path(), binary).await;
    let path = "mods/caseiro.jar".to_owned();

    let removed = remove_with(
        &pack,
        std::slice::from_ref(&path),
        &cli,
        &CancellationToken::new(),
        fake_trash(&trash),
    )
    .await
    .unwrap();

    assert_eq!(removed, [path.as_str()]);
    assert_eq!(
        fs::read_to_string(trash.join("caseiro.jar")).ok(),
        Some("feito em casa".to_owned())
    );
    assert!(!pack.join(&path).exists());
    assert!(index_of(&pack).entry(&path).is_none());
    let repo = PackRepo::open(&pack).unwrap();
    assert!(repo.safety_points().unwrap().is_empty());
    assert_refresh_is_noop(&cli, &pack).await;
}

#[tokio::test]
async fn jar_mudado_depois_da_versao_salva_vai_para_a_lixeira() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_own_jar(temp.path(), binary).await;
    save_version(&pack, "1.0.0");
    write(&pack, "mods/caseiro.jar", "feito em casa, de novo");

    remove_with(
        &pack,
        &["mods/caseiro.jar".to_owned()],
        &cli,
        &CancellationToken::new(),
        fake_trash(&trash),
    )
    .await
    .unwrap();

    assert_eq!(
        fs::read_to_string(trash.join("caseiro.jar")).ok(),
        Some("feito em casa, de novo".to_owned())
    );
}

/// O que uma versão salva devolve, mesmo que só uma antiga, não enche a Lixeira.
#[tokio::test]
async fn jar_igual_ao_de_uma_versao_salva_nao_enche_a_lixeira() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_own_jar(temp.path(), binary).await;
    let path = "mods/caseiro.jar".to_owned();
    save_version(&pack, "1.0.0");
    write(&pack, &path, "outra compilação");
    save_version(&pack, "1.1.0");

    for content in ["outra compilação", "feito em casa"] {
        write(&pack, &path, content);
        remove_with(
            &pack,
            std::slice::from_ref(&path),
            &cli,
            &CancellationToken::new(),
            fake_trash(&trash),
        )
        .await
        .unwrap();
        assert!(!pack.join(&path).exists(), "{content}");
        assert_eq!(fs::read_dir(&trash).unwrap().count(), 0, "{content}");
    }
}

#[tokio::test]
async fn remover_varios_com_jar_nunca_salvo_usa_a_lixeira_e_o_ponto() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_own_jar(temp.path(), binary).await;
    let paths = [
        "mods/caseiro.jar".to_owned(),
        "mods/mod00.pw.toml".to_owned(),
    ];

    let removed = remove_with(
        &pack,
        &paths,
        &cli,
        &CancellationToken::new(),
        fake_trash(&trash),
    )
    .await
    .unwrap();

    assert_eq!(removed, paths);
    assert!(trash.join("caseiro.jar").is_file());
    // O mod de loja se baixa de novo.
    assert!(!trash.join("mod00.pw.toml").exists());
    let repo = PackRepo::open(&pack).unwrap();
    let points = repo.safety_points().unwrap();
    assert_eq!(points.len(), 1, "{points:?}");
    let kept = repo
        .files_at(&Snapshot::SafetyPoint(points[0].name.clone()))
        .unwrap();
    for path in &paths {
        assert!(kept.contains(path), "{path} fora do ponto: {kept:?}");
    }
}

/// Com o `.pw.toml` que não veio de loja se perderia o link, ou o texto escrito à mão.
#[tokio::test]
async fn metafile_so_com_link_nunca_salvo_vai_para_a_lixeira() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_own_jar(temp.path(), binary).await;
    write(&pack, "mods/link.pw.toml", LINK_METAFILE);
    write(&pack, "mods/quebrado.pw.toml", "name = ");
    refresh(&cli, &pack).await;

    for name in ["link.pw.toml", "quebrado.pw.toml"] {
        remove_with(
            &pack,
            &[format!("mods/{name}")],
            &cli,
            &CancellationToken::new(),
            fake_trash(&trash),
        )
        .await
        .unwrap();
        assert!(trash.join(name).is_file(), "{name}");
        assert!(!pack.join("mods").join(name).exists(), "{name}");
    }
}

/// O que a confirmação diz de cada item é o que a remoção faria com ele.
#[tokio::test]
async fn recovery_diz_como_cada_item_volta() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, _) = pack_with_own_jar(temp.path(), binary).await;
    write(&pack, "mods/some-salvo.jar", "salvo");
    save_version(&pack, "1.0.0");
    let changed = modrinth_metafile("Mod 01", "proj0001", "outraver", "mod01-2.jar");
    write(&pack, "mods/mod01.pw.toml", &changed.to_toml_string());
    write(&pack, "mods/novo.jar", "novo");
    write(&pack, "mods/some-novo.jar", "some");
    write(&pack, "mods/link.pw.toml", LINK_METAFILE);
    write(&pack, "mods/quebrado.pw.toml", "name = ");
    refresh(&cli, &pack).await;
    fs::remove_file(pack.join("mods/some-salvo.jar")).unwrap();
    fs::remove_file(pack.join("mods/some-novo.jar")).unwrap();

    let expected = [
        ("mods/novo.jar", Recovery::Trash),
        ("mods/caseiro.jar", Recovery::History),
        ("mods/mod00.pw.toml", Recovery::History),
        ("mods/mod01.pw.toml", Recovery::AddAgain),
        ("mods/link.pw.toml", Recovery::Trash),
        ("mods/quebrado.pw.toml", Recovery::Trash),
        // Só o índice ainda os lista: não há conteúdo a mandar para a Lixeira.
        ("mods/some-salvo.jar", Recovery::History),
        ("mods/some-novo.jar", Recovery::AddAgain),
    ]
    .map(|(path, way)| ItemRecovery {
        path: path.to_owned(),
        way,
    });
    let paths: Vec<String> = expected.iter().map(|item| item.path.clone()).collect();
    let listed = inventory(&pack, None).await.unwrap();
    assert_eq!(recovery(&pack, &listed, &paths).unwrap(), expected);

    let error = recovery(&pack, &listed, &["mods/outro.jar".to_owned()]).unwrap_err();
    assert_eq!(error.code, Code::ItemNotFound);
}

/// O atalho para fora do pack é recusado antes de qualquer item sair.
#[cfg(unix)]
#[tokio::test]
async fn remover_com_um_atalho_entre_os_pedidos_nao_tira_nada() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_own_jar(temp.path(), binary).await;
    let built = temp.path().join("compilado.jar");
    fs::rename(pack.join("mods/caseiro.jar"), &built).unwrap();
    std::os::unix::fs::symlink(&built, pack.join("mods/caseiro.jar")).unwrap();

    let error = remove_with(
        &pack,
        &[
            "mods/mod00.pw.toml".to_owned(),
            "mods/caseiro.jar".to_owned(),
        ],
        &cli,
        &CancellationToken::new(),
        fake_trash(&trash),
    )
    .await
    .unwrap_err();

    assert_eq!(error.code, Code::InvalidInput);
    assert!(pack.join("mods/mod00.pw.toml").is_file());
    assert!(pack.join("mods/caseiro.jar").is_symlink());
    assert_eq!(fs::read_to_string(&built).unwrap(), "feito em casa");
}

/// `.pw.toml` de um arquivo baixado por link direto, sem loja.
const LINK_METAFILE: &str = "name = \"Do Link\"\nfilename = \"do-link.jar\"\nside = \"both\"\n\n[download]\nurl = \"https://example.com/do-link.jar\"\nhash-format = \"sha1\"\nhash = \"0123456789abcdef0123456789abcdef01234567\"\n";

/// Sem poder ler o que o git guarda, o arquivo local vai para a Lixeira em vez de ser apagado.
#[tokio::test]
async fn remover_arquivo_local_sem_repositorio_legivel_usa_a_lixeira() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_ignored_jar(temp.path(), binary).await;
    fs::rename(pack.join(".git"), temp.path().join("git-de-fora")).unwrap();

    remove_with(
        &pack,
        &["mods/caseiro.jar".to_owned()],
        &cli,
        &CancellationToken::new(),
        fake_trash(&trash),
    )
    .await
    .unwrap();

    assert!(trash.join("caseiro.jar").is_file());
    assert!(!pack.join("mods/caseiro.jar").exists());
}

/// Um arquivo que o índice lista e já não existe no disco não tem o que ir para a Lixeira: só
/// sai do índice.
#[tokio::test]
async fn remover_arquivo_local_que_sumiu_do_disco_so_atualiza_o_indice() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, trash) = pack_with_ignored_jar(temp.path(), binary).await;
    fs::remove_file(pack.join("mods/caseiro.jar")).unwrap();

    remove_with(
        &pack,
        &["mods/caseiro.jar".to_owned()],
        &cli,
        &CancellationToken::new(),
        fake_trash(&trash),
    )
    .await
    .unwrap();

    assert!(index_of(&pack).entry("mods/caseiro.jar").is_none());
    assert_eq!(fs::read_dir(&trash).unwrap().count(), 0);
}

#[tokio::test]
async fn lixeira_que_recusa_deixa_o_jar_no_disco() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli, _) = pack_with_ignored_jar(temp.path(), binary).await;
    let paths = [
        "mods/caseiro.jar".to_owned(),
        "mods/mod00.pw.toml".to_owned(),
    ];

    let error = remove_with(&pack, &paths, &cli, &CancellationToken::new(), |_| {
        Err("unidade sem Lixeira".into())
    })
    .await
    .unwrap_err();

    assert_eq!(error.code, Code::TrashFailed);
    assert_eq!(
        error.params.get("path").map(String::as_str),
        Some("mods/caseiro.jar")
    );
    assert_eq!(
        fs::read_to_string(pack.join("mods/caseiro.jar")).unwrap(),
        "feito em casa"
    );
    // O jar que ficou continua no índice; o resto da remoção vale.
    let index = index_of(&pack);
    assert!(index.entry("mods/caseiro.jar").is_some());
    assert!(index.entry("mods/mod00.pw.toml").is_none());
    assert!(!pack.join("mods/mod00.pw.toml").exists());
}

/// Sem poder guardar o ponto (repositório no meio de um merge), nada é apagado.
#[tokio::test]
async fn remover_varios_com_merge_em_andamento_recusa_sem_apagar() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli) = real_pack(temp.path(), binary, 2).await;
    write(
        &pack,
        ".git/MERGE_HEAD",
        "0123456789abcdef0123456789abcdef01234567\n",
    );
    let paths = [
        "mods/mod00.pw.toml".to_owned(),
        "mods/mod01.pw.toml".to_owned(),
    ];
    let error = remove(&pack, &paths, &cli, &CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(error.code, Code::ReadOnly);
    for path in &paths {
        assert!(pack.join(path).is_file(), "{path}");
    }
}

#[tokio::test]
async fn transacoes_seguidas_no_mesmo_pack_mantem_o_indice_valido() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli) = real_pack(temp.path(), binary, 4).await;
    // Um jar fora do índice, que o packwiz indexaria num refresh feito por fora.
    write(&pack, "mods/solto.jar", "conteúdo");
    let listed = inventory(&pack, None).await.unwrap();
    let solto = listed
        .items
        .iter()
        .find(|item| item.path == "mods/solto.jar")
        .unwrap();
    assert_eq!(solto.state, ItemState::OutsideIndex);
    let cancel = CancellationToken::new();
    remove(&pack, &["mods/mod00.pw.toml".into()], &cli, &cancel)
        .await
        .unwrap();
    set_sides(
        &pack,
        &["mods/mod02.pw.toml".into()],
        SideChoice::Server,
        &cli,
        &cancel,
    )
    .await
    .unwrap();
    let trash = temp.path().join("lixeira");
    fs::create_dir_all(&trash).unwrap();
    remove_with(
        &pack,
        &["mods/mod03.pw.toml".into(), "mods/solto.jar".into()],
        &cli,
        &cancel,
        fake_trash(&trash),
    )
    .await
    .unwrap();
    assert!(!pack.join("mods/solto.jar").exists());
    let index = index_of(&pack);
    let mods: Vec<&str> = index
        .files
        .iter()
        .map(|entry| entry.file.as_str())
        .filter(|file| file.starts_with("mods/"))
        .collect();
    assert_eq!(mods, ["mods/mod01.pw.toml", "mods/mod02.pw.toml"]);
    assert_refresh_is_noop(&cli, &pack).await;
    let listed = inventory(&pack, None).await.unwrap();
    assert_eq!(listed.items.len(), 2);
    assert_eq!(listed.items[1].side, ItemSide::Server);
}

#[tokio::test]
async fn ca_t11_01_mudar_o_nome_altera_so_a_linha_name() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (pack, cli) = real_pack(temp.path(), binary, 1).await;
    let before = fs::read_to_string(pack.join("pack.toml")).unwrap();
    let index_before = fs::read(pack.join("index.toml")).unwrap();
    let current = read_meta(&pack).unwrap();
    assert_eq!(current.loader.as_deref(), Some("fabric"));
    let meta = update_meta(
        &pack,
        &MetaUpdate {
            name: "Nome Novo".into(),
            author: current.author.clone(),
            description: current.description.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(meta.name, "Nome Novo");
    let after = fs::read_to_string(pack.join("pack.toml")).unwrap();
    assert_eq!(
        changed_lines(&before, &after),
        [(
            "name = \"Pack Editor\"".to_owned(),
            "name = \"Nome Novo\"".to_owned()
        )]
    );
    assert_eq!(fs::read(pack.join("index.toml")).unwrap(), index_before);
    assert_refresh_is_noop(&cli, &pack).await;
    assert_eq!(read_meta(&pack).unwrap().name, "Nome Novo");
}

#[tokio::test]
async fn ca_t31_01_02_04_05_notas_no_pack_historico_e_resumo() {
    use warden_project::annotations::{Edit, apply, read};
    use warden_versioning::{FileNames, RestoreTarget, changelog, changelog_notes::PATH};

    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (root, cli) = real_pack(temp.path(), binary, 1).await;
    let path = "mods/mod00.pw.toml";
    let moved = "mods/novo.pw.toml";
    let meta = fs::read(root.join(path)).unwrap();
    let index = fs::read(root.join("index.toml")).unwrap();
    let note = |text: &str| Edit::Note {
        path: path.into(),
        note: text.into(),
    };
    let groups = apply(&root, Edit::Create("Visual".into()))
        .await
        .unwrap()
        .groups;
    let id = groups[0].id.clone();
    apply(
        &root,
        Edit::Membership {
            paths: vec![path.into()],
            id: id.clone(),
            checked: true,
        },
    )
    .await
    .unwrap();
    apply(&root, note("Mais leve")).await.unwrap();
    assert_eq!(meta, fs::read(root.join(path)).unwrap());
    assert_eq!(index, fs::read(root.join("index.toml")).unwrap());
    refresh(&cli, &root).await;
    assert!(
        !fs::read_to_string(root.join("index.toml"))
            .unwrap()
            .contains(".warden/")
    );
    let repo = PackRepo::open(&root).unwrap();
    let changes = repo.changes_since_last_version(&FileNames).unwrap();
    assert!(!changelog::render_body("", &changes).contains("Mais leve"));
    assert!(changelog::render_summary("", &changes, true).contains("(Modrinth): Mais leve"));
    save_version(&root, "1.0.0");
    apply(&root, note("Mudou")).await.unwrap();
    assert!(
        repo.files_changed_since_last_version()
            .unwrap()
            .iter()
            .any(|file| file.path == PATH)
    );
    repo.restore(
        &RestoreTarget::Version("1.0.0".into()),
        &Identity::for_pack("Autor", None),
        Moment::now_utc(),
    )
    .unwrap();
    fs::rename(root.join(path), root.join(moved)).unwrap();
    refresh(&cli, &root).await;
    let entries = read(&root, &inventory(&root, None).await.unwrap().items);
    assert_eq!(entries.items[moved].note, "Mais leve");
    assert_eq!(entries.items[moved].groups, std::slice::from_ref(&id));
    // A próxima gravação leva a entrada para o nome novo no arquivo.
    let result = apply(
        &root,
        Edit::Rename {
            id: id.clone(),
            name: "Performance".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(result.groups[0].name, "Performance");
    let text = fs::read_to_string(root.join(PATH)).unwrap();
    assert!(text.contains("mods/novo.pw.toml") && !text.contains("mods/mod00.pw.toml"));
    remove(&root, &[moved.into()], &cli, &CancellationToken::new())
        .await
        .unwrap();
    let text = fs::read_to_string(root.join(PATH)).unwrap();
    assert!(!text.contains("Mais leve") && !text.contains("proj0000"));
    assert!(text.contains("Performance"));
    let changes = repo.changes_since_last_version(&FileNames).unwrap();
    assert!(!changelog::render_summary("", &changes, false).contains("Mais leve"));
    assert!(changelog::render_summary("", &changes, true).contains("(Modrinth): Mais leve"));
    let empty = apply(&root, Edit::Delete(id)).await.unwrap();
    assert!(empty.groups.is_empty());
}

#[tokio::test]
async fn ca_t31_03_valida_preserva_e_nao_substitui_arquivo_ilegivel() {
    use warden_project::annotations::{Edit, apply, read};
    use warden_versioning::changelog_notes::PATH;

    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (root, _) = real_pack(temp.path(), binary, 2).await;
    let path = "mods/mod00.pw.toml";
    let note = |text: &str| Edit::Note {
        path: path.into(),
        note: text.into(),
    };
    write(
        &root,
        PATH,
        "schemaVersion = 1\n# preservar\n[outra]\nx = 2\n",
    );
    let group = apply(&root, Edit::Create("  Visual ".into()))
        .await
        .unwrap()
        .groups
        .remove(0);
    for name in [String::new(), "VISUAL".into(), "á".repeat(33)] {
        assert!(apply(&root, Edit::Create(name)).await.is_err());
    }
    assert!(apply(&root, note(&"á".repeat(201))).await.is_err());
    apply(&root, note(&"á".repeat(200))).await.unwrap();
    let mut paths = vec![path.to_owned(), "mods/mod01.pw.toml".into()];
    let membership = |paths, checked| Edit::Membership {
        paths,
        id: group.id.clone(),
        checked,
    };
    assert_eq!(
        apply(&root, membership(paths.clone(), true))
            .await
            .unwrap()
            .items
            .len(),
        2
    );
    paths.push("sumiu".into());
    assert!(apply(&root, membership(paths, false)).await.is_err());
    let saved = apply(&root, Edit::Delete(group.id)).await.unwrap();
    assert!(saved.items[path].groups.is_empty());
    assert_eq!(saved.items.len(), 1);
    assert_eq!(inventory(&root, None).await.unwrap().items.len(), 2);
    assert!(
        fs::read_to_string(root.join(PATH))
            .unwrap()
            .contains("# preservar\n[outra]\nx = 2")
    );
    for text in ["schemaVersion = 2", "schemaVersion = 1\n[segredo"] {
        write(&root, PATH, text);
        let items = inventory(&root, None).await.unwrap().items;
        assert_eq!(items.len(), 2);
        let warning = read(&root, &items).error.unwrap();
        assert!(!warning.contains("segredo"));
        assert!(apply(&root, note("nova")).await.is_err());
        assert_eq!(fs::read_to_string(root.join(PATH)).unwrap(), text);
    }
}
