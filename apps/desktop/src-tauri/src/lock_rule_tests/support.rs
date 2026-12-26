//! O estado do app e os packs dos casos.
//!
//! As rotas de cada fonte ficam com quem as usa: o caso registra as respostas dele no portão
//! ([`NetGate::answer`]). No portão, o Modrinth responde em `/v2/`, a CurseForge em `/v1/` e o
//! catálogo em `/catalog/`.

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use secrecy::SecretString;
use warden_catalog::{Catalog, CatalogCache, Endpoints};
use warden_core::PackId;
use warden_http::{HttpClient, HttpConfig};
use warden_java::adoptium::AdoptiumClient;
use warden_java::mojang::MojangRuntimeClient;
use warden_java::{JavaRuntimes, JavaRuntimesConfig, ProcessProbe};
use warden_modrinth::{MetadataCache, ModrinthClient};
use warden_packwiz::{IndexEntry, Loader, Metafile, ModrinthFile, PackIndex, PackManifest, Side};
use warden_packwiz_cli::Packwiz;
use warden_secrets::SecretKind;
use warden_versioning::github::GithubEndpoints;

use super::gate::NetGate;
use crate::commands::inventory::pack_root;
use crate::commands::inventory::tests::{packwiz_binary, test_packwiz};
use crate::commands::modpacks::tests::register_pack;
use crate::state::AppState;
use crate::state::tests::test_state;
use crate::test_session::TestSessions;

/// Um estado novo com o Modrinth, o catálogo e a CurseForge apontados para o portão e os caches
/// vazios. O Java (`state.java`) continua com os endereços oficiais ([`java_on_gate`] o troca).
pub(crate) fn case_state(root: &Path, gate: &NetGate) -> AppState {
    let http = || HttpClient::new(HttpConfig::for_version("teste")).unwrap();
    let mut state = test_state(root);
    state.modrinth = ModrinthClient::with_base_url(
        http(),
        &gate.url("/v2/"),
        Some(MetadataCache::in_memory(None).unwrap()),
    )
    .unwrap();
    state.catalog = Catalog::with_endpoints(
        http(),
        Endpoints::single(&gate.url("/catalog/")).unwrap(),
        CatalogCache::in_memory(None).unwrap(),
    );
    // As sessões guardam um clone do catálogo: nascem depois dele.
    state.tests = Arc::new(
        TestSessions::new(&state.paths, &state.catalog).with_curseforge_base(gate.url("/v1/")),
    );
    state
}

/// Aponta o Java para o portão: o Temurin em `/java/` e o da Mojang em `/java/mojang.json`.
pub(crate) fn java_on_gate(state: &mut AppState, gate: &NetGate) {
    let http = HttpClient::new(HttpConfig::for_version("teste")).unwrap();
    state.java = JavaRuntimes::with_clients(
        JavaRuntimesConfig::for_app(&state.paths).unwrap(),
        http.clone(),
        AdoptiumClient::with_base_url(http.clone(), &gate.url("/java/")).unwrap(),
        MojangRuntimeClient::with_index_url(http, &gate.url("/java/mojang.json")).unwrap(),
        Arc::new(ProcessProbe::default()),
    )
    .unwrap();
}

/// Aponta o GitHub para o portão, com um token no cofre de teste: a API em `/github/`, o servidor
/// git em `/git/` e os arquivos crus em `/raw/`.
pub(crate) fn github_on_gate(state: &mut AppState, gate: &NetGate) {
    let endpoints = GithubEndpoints::new(
        &gate.url("/github/"),
        &gate.url("/git/"),
        &gate.url("/raw/"),
    );
    state.github_endpoints = Some(endpoints.unwrap());
    let token = SecretString::from("ghp_tokenDoPortao00000000000000000000");
    state.secrets.set(SecretKind::Github, &token).unwrap();
}

/// Troca o Java e o jogo pelos simulados: o caso passa por eles sem rede e sem abrir nada. O
/// programa não existe, então o caso tem de acabar antes de o jogo abrir.
pub(crate) fn simulate_game(state: &mut AppState, root: &Path, gate: &NetGate) {
    let missing = root.join("sem-java");
    state.tests = Arc::new(
        TestSessions::with_fake_game(&root.join("shared"), missing.clone(), missing, 17)
            .with_curseforge_base(gate.url("/v1/")),
    );
}

/// Guarda uma chave da CurseForge no cofre de teste. Cada chamada usa outra chave: a memória de
/// chave recusada é do processo, e um caso não pode desligar a CurseForge dos outros.
pub(crate) fn save_curseforge_key(state: &AppState) {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    state
        .secrets
        .set(
            SecretKind::Curseforge,
            &SecretString::from(format!("chave-de-teste-{number}")),
        )
        .unwrap();
}

/// Um pack Fabric 1.20.1 registrado, com `count` mods do Modrinth sem jar na instância:
/// `mods/mod-<n>.pw.toml`, projeto `PROJ<nnnn>`, versão `VERS<nnnn>`. Não precisa do packwiz.
pub(crate) fn pack_with_mods(state: &AppState, dir: &Path, count: usize) -> PackId {
    let pack = register_pack(state, dir);
    let root = pack_root(state, pack).unwrap();
    let mut manifest = PackManifest::new("Vale", "1.20.1");
    manifest.set_loader_version(Loader::Fabric, "0.16.10");
    std::fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
    std::fs::create_dir_all(root.join("mods")).unwrap();
    let mut index = PackIndex::default();
    for n in 0..count {
        let metafile = Metafile::modrinth(
            &ModrinthFile {
                title: format!("Mod {n}"),
                project_id: format!("PROJ{n:04}"),
                version_id: format!("VERS{n:04}"),
                filename: format!("mod-{n}-1.0.0.jar"),
                url: format!("https://cdn.modrinth.com/data/PROJ{n:04}/mod-{n}.jar"),
                hash_format: warden_packwiz::HashFormat::Sha512,
                hash: "ab".repeat(64),
            },
            Side::Both,
        )
        .to_toml_string();
        let file = format!("mods/mod-{n}.pw.toml");
        std::fs::write(root.join(&file), &metafile).unwrap();
        let mut entry = IndexEntry::new(
            &file,
            &crate::bisect_session::tests::sha256(metafile.as_bytes()),
        );
        entry.metafile = true;
        index.files.push(entry);
    }
    std::fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
    pack
}

/// O packwiz real, com as pastas do estado de teste. Sem ele o caso falha: nunca pula.
pub(crate) fn packwiz(state: &AppState) -> Packwiz {
    let binary = packwiz_binary().expect("falta o packwiz: rode `cargo xtask build-packwiz`");
    test_packwiz(state, binary)
}

/// Ocupa as `count` portas seguintes à do portão, para o comando que também as sonda não
/// alcançar outro programa (`None`: alguma já está ocupada, e o caso pede outro portão).
pub(crate) fn hold_next_ports(gate: &NetGate, count: u16) -> Option<Vec<TcpListener>> {
    let port = warden_http::parse_url(&gate.url("/")).unwrap().port()?;
    (1..=count)
        .map(|offset| TcpListener::bind(("127.0.0.1", port.checked_add(offset)?)).ok())
        .collect()
}
