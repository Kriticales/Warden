//! Testes dos comandos do diagnóstico (D-03): montagem da entrada com o pack de verdade (o
//! packwiz real grava o índice), o relatório com os itens ligados, "Ignorar neste pack", a
//! marca de relatório velho, a redação do que vai para a tela e as correções "Adicionar
//! dependência" (o projeto da fonte) e "Mudar lado" (o mesmo "Alterar lado" da lista de Mods),
//! com um Modrinth simulado.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use warden_core::PackId;
use warden_diagnostics::{
    Evidence, Finding, ItemRef, RedactionProfile, Redactor, RuleCode, Severity, SuggestedFix,
};
use warden_packwiz_cli::Packwiz;
use warden_project::registry::PackRecord;
use warden_project::transaction::PackTransaction;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::report::{
    CheckPass, ItemNames, ReportItem, finding_id, parse_ignored, redact_finding, with_ignored,
};
use super::*;
use crate::commands::inventory::tests::{packwiz_binary, test_packwiz};
use crate::state::tests::test_state;

const MODRINTH_FIXTURES: &str = "../../../crates/warden-modrinth/tests/fixtures/http";

fn fixture(name: &str) -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MODRINTH_FIXTURES)
        .join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// Um jar Fabric com o `fabric.mod.json` dado.
fn fabric_jar(json: &serde_json::Value) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut bytes);
    zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(json.to_string().as_bytes()).unwrap();
    zip.finish().unwrap();
    bytes.into_inner()
}

/// O jar de "Meu Mod", que exige o Sodium (e o Fabric Loader, que vem com o loader).
fn meu_mod_jar() -> Vec<u8> {
    fabric_jar(&serde_json::json!({
        "schemaVersion": 1,
        "id": "meumod",
        "name": "Meu Mod",
        "version": "1.0.0",
        "environment": "*",
        "depends": { "fabricloader": ">=0.15", "sodium": "*" }
    }))
}

/// O metafile do Sodium (versão gravada `SMxNOGZ6`) com o lado dado.
fn sodium_metafile(side: &str) -> String {
    format!(
        "name = \"Sodium\"\nfilename = \"sodium-fabric-0.8.13+mc1.21.1.jar\"\nside = \"{side}\"\n\n\
         [download]\nurl = \"https://cdn.modrinth.com/data/AANobbMI/versions/SMxNOGZ6/sodium-fabric-0.8.13%2Bmc1.21.1.jar\"\n\
         hash-format = \"sha512\"\nhash = \"8614a374593698069a80ac74de8cd9c28f3928d16819a0e0d6320b538e823f7e54e8be06d5ea5a9c268beb0e02073209d1f831a02dede851588b972367680853\"\n\n\
         [update]\n[update.modrinth]\nmod-id = \"AANobbMI\"\nversion = \"SMxNOGZ6\"\n"
    )
}

/// Um pack Fabric 1.21.1 com os arquivos dados; o packwiz real grava o índice.
async fn fabric_pack(
    state: &AppState,
    dir: &Path,
    cli: &Packwiz,
    files: &[(&str, &[u8])],
) -> (PackId, PathBuf) {
    let root = dir.join("pack");
    fs::create_dir_all(&root).unwrap();
    let mut manifest = warden_packwiz::PackManifest::new("Vale D03", "1.21.1");
    manifest
        .versions
        .get_or_insert_with(BTreeMap::new)
        .insert("fabric".into(), "0.16.10".into());
    fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
    fs::write(
        root.join("index.toml"),
        warden_packwiz::PackIndex::default().to_toml_string(),
    )
    .unwrap();
    for (path, bytes) in files {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    PackTransaction::new(root.clone())
        .commit(cli, &warden_core::CancellationToken::new())
        .await
        .unwrap();
    let record = PackRecord {
        id: PackId::new(),
        name: "Vale D03".into(),
        path: root.clone(),
        last_test: None,
        extra: BTreeMap::new(),
    };
    let id = record.id;
    state.packs.insert(record).unwrap();
    (id, root)
}

/// Estado de teste com o packwiz real, ou `None` sem o sidecar.
fn setup() -> Option<(tempfile::TempDir, AppState, Packwiz)> {
    let binary = packwiz_binary()?;
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let cli = test_packwiz(&state, binary);
    Some((dir, state, cli))
}

/// Modrinth simulado com as respostas gravadas do Sodium.
async fn modrinth(state: &mut AppState) -> MockServer {
    let server = MockServer::start().await;
    let version = fixture("2026-10-04-version-SMxNOGZ6.json");
    let project = fixture("2026-10-04-project-sodium.json");
    Mock::given(method("GET"))
        .and(path("/versions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([version])))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/projects"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!([project.clone()])),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/project/sodium"))
        .respond_with(ResponseTemplate::new(200).set_body_json(project))
        .mount(&server)
        .await;
    let http = warden_http::HttpClient::new(warden_http::HttpConfig::for_version("0.0.0")).unwrap();
    state.modrinth = warden_modrinth::ModrinthClient::with_base_url(
        http,
        &format!("{}/", server.uri()),
        Some(warden_modrinth::MetadataCache::in_memory(None).unwrap()),
    )
    .unwrap();
    server
}

const MEZZ_SHA1: &str = "5555555555555555555555555555555555555555";

/// O metafile do Modrinth de um projeto e versão simulados.
fn modrinth_metafile(name: &str, project: &str, version: &str) -> String {
    format!(
        "name = \"{name}\"\nfilename = \"{project}.jar\"\nside = \"both\"\n\n\
         [download]\nurl = \"https://cdn.modrinth.com/data/{project}/versions/{version}/{project}.jar\"\n\
         hash-format = \"sha512\"\nhash = \"{}\"\n\n\
         [update]\n[update.modrinth]\nmod-id = \"{project}\"\nversion = \"{version}\"\n",
        "ab".repeat(64)
    )
}

/// O metafile da CurseForge de um projeto e arquivo simulados.
fn curseforge_metafile(name: &str, project: u64, file: u64, sha1: &str) -> String {
    format!(
        "name = \"{name}\"\nfilename = \"{project}.jar\"\nside = \"both\"\n\n\
         [download]\nhash-format = \"sha1\"\nhash = \"{sha1}\"\nmode = \"metadata:curseforge\"\n\n\
         [update]\n[update.curseforge]\nfile-id = {file}\nproject-id = {project}\n"
    )
}

/// O Modrinth simulado do caso do `MezzConfig`: o JEI pede o `mrMezz001`, achado pelo SHA-1.
async fn mezz_modrinth(state: &mut AppState) -> MockServer {
    let modrinth = MockServer::start().await;
    let file = |sha1: &str| {
        serde_json::json!([{
            "hashes": {"sha1": sha1, "sha512": "ab".repeat(64)},
            "url": "https://cdn.modrinth.com/x.jar", "filename": "x.jar",
            "primary": true, "size": 1
        }])
    };
    let version = |id: &str, project: &str, sha1: &str, deps: serde_json::Value| {
        serde_json::json!({
            "id": id, "project_id": project, "name": id, "version_number": "1.0.0",
            "game_versions": ["1.21.1"], "loaders": ["fabric"], "version_type": "release",
            "status": "listed", "featured": false, "downloads": 1,
            "date_published": "2026-09-01T00:00:00Z", "files": file(sha1), "dependencies": deps
        })
    };
    let jei = version(
        "vJei00001",
        "mrJei0001",
        "4444444444444444444444444444444444444444",
        serde_json::json!([{"project_id": "mrMezz001", "dependency_type": "required"}]),
    );
    let mezz = version("vMezz0001", "mrMezz001", MEZZ_SHA1, serde_json::json!([]));
    Mock::given(method("GET"))
        .and(path("/versions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([jei])))
        .mount(&modrinth)
        .await;
    Mock::given(method("GET"))
        .and(path("/projects"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([{
            "id": "mrJei0001", "slug": "jei", "project_type": "mod",
            "title": "Just Enough Items", "status": "approved",
            "client_side": "required", "server_side": "required"
        }])))
        .mount(&modrinth)
        .await;
    Mock::given(method("POST"))
        .and(path("/version_files"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({ MEZZ_SHA1: mezz })),
        )
        .mount(&modrinth)
        .await;
    let http = warden_http::HttpClient::new(warden_http::HttpConfig::for_version("0.0.0")).unwrap();
    state.modrinth = warden_modrinth::ModrinthClient::with_base_url(
        http,
        &format!("{}/", modrinth.uri()),
        Some(warden_modrinth::MetadataCache::in_memory(None).unwrap()),
    )
    .unwrap();
    modrinth
}

/// A CurseForge simulada (com a chave de teste) do caso do `MezzConfig`.
async fn mezz_curseforge(state: &mut AppState) -> MockServer {
    let curseforge = MockServer::start().await;
    let cf_file = |id: u64, mod_id: u64, sha1: &str| {
        serde_json::json!({
            "id": id, "gameId": 432, "modId": mod_id, "isAvailable": true,
            "displayName": "x", "fileName": "x.jar", "releaseType": 1,
            "hashes": [{"value": sha1, "algo": 1}],
            "downloadUrl": "https://edge.forgecdn.net/files/x.jar",
            "gameVersions": ["1.21.1", "Fabric"], "dependencies": []
        })
    };
    let cf_project = |id: u64, slug: &str, name: &str| {
        serde_json::json!({
            "id": id, "gameId": 432, "name": name, "slug": slug, "classId": 6,
            "links": {"websiteUrl": format!("https://www.curseforge.com/minecraft/mc-mods/{slug}")}
        })
    };
    Mock::given(method("POST"))
        .and(path("/v1/mods/files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": [
            cf_file(9_200_020, 920_002, MEZZ_SHA1),
            cf_file(9_200_010, 920_001, "3333333333333333333333333333333333333333"),
        ]})))
        .mount(&curseforge)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/mods"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": [
            cf_project(920_002, "mezzconfig", "MezzConfig"),
            cf_project(920_001, "jei", "Just Enough Items (JEI)"),
        ]})))
        .mount(&curseforge)
        .await;
    state.tests = std::sync::Arc::new(
        crate::test_session::TestSessions::new(&state.paths, &state.catalog)
            .with_curseforge_base(format!("{}/v1/", curseforge.uri())),
    );
    state
        .secrets
        .set(
            warden_secrets::SecretKind::Curseforge,
            &secrecy::SecretString::from("chave-de-teste".to_owned()),
        )
        .unwrap();
    curseforge
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verificacoes_reutilizam_os_dois_lotes_da_curseforge() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let _modrinth = mezz_modrinth(&mut state).await;
    let server = mezz_curseforge(&mut state).await;
    let mezz = curseforge_metafile("MezzConfig", 920_002, 9_200_020, MEZZ_SHA1);
    let (pack, _) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[("mods/mezzconfig.pw.toml", mezz.as_bytes())],
    )
    .await;
    for _ in 0..2 {
        check(&state, pack, CheckPass::Quick, None).await.unwrap();
    }
    let requests = server.received_requests().await.unwrap();
    for route in ["/v1/mods/files", "/v1/mods"] {
        let count = requests
            .iter()
            .filter(|request| request.method == "POST" && request.url.path() == route)
            .count();
        assert_eq!(count, 1, "{route}");
    }
}

/// P4 de ponta a ponta, na passagem rápida: o JEI do Modrinth pede o `mrMezz001`, que está no
/// pack pela CurseForge (o Modrinth acha o arquivo pelo SHA-1): nenhuma dependência faltando.
/// E o JEI que também veio pela CurseForge é acusado como duplicado pelo slug, que a CurseForge
/// agora informa.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dependencia_pela_outra_fonte_e_duplicata_pelo_slug_da_curseforge() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let _modrinth = mezz_modrinth(&mut state).await;
    let _curseforge = mezz_curseforge(&mut state).await;

    let jei = modrinth_metafile("Just Enough Items", "mrJei0001", "vJei00001");
    let mezz = curseforge_metafile("MezzConfig", 920_002, 9_200_020, MEZZ_SHA1);
    let jei_cf = curseforge_metafile(
        "Just Enough Items (JEI)",
        920_001,
        9_200_010,
        "3333333333333333333333333333333333333333",
    );
    let (pack, _root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[
            ("mods/jei.pw.toml", jei.as_bytes()),
            ("mods/mezzconfig.pw.toml", mezz.as_bytes()),
            ("mods/jei-cf.pw.toml", jei_cf.as_bytes()),
        ],
    )
    .await;
    let report = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    let found = rules(&report);
    assert!(!found.contains(&"E_MISSING_DEP"), "{report:#?}");
    assert!(found.contains(&"E_DUPLICATE_FILE"), "{report:#?}");
}

/// proj-add-4: um resource pack da CurseForge com o nome da biblioteca que falta não atende quem
/// a pede: a dependência continua faltando.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resource_pack_de_mesmo_nome_nao_atende_a_dependencia() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let modrinth = mezz_modrinth(&mut state).await;
    let _curseforge = mezz_curseforge(&mut state).await;
    let project = |id: &str, slug: &str, title: &str| {
        serde_json::json!({
            "id": id, "slug": slug, "project_type": "mod", "title": title, "status": "approved",
            "client_side": "required", "server_side": "required"
        })
    };
    Mock::given(method("GET"))
        .and(path("/projects"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            project("mrJei0001", "jei", "Just Enough Items"),
            project("mrMezz001", "mezzconfig", "MezzConfig"),
        ])))
        .with_priority(1)
        .mount(&modrinth)
        .await;

    let jei = modrinth_metafile("Just Enough Items", "mrJei0001", "vJei00001");
    let namesake = curseforge_metafile(
        "MezzConfig",
        920_002,
        9_200_020,
        "2222222222222222222222222222222222222222",
    );
    let (pack, _root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[
            ("mods/jei.pw.toml", jei.as_bytes()),
            ("resourcepacks/mezzconfig.pw.toml", namesake.as_bytes()),
        ],
    )
    .await;
    let report = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert!(rules(&report).contains(&"E_MISSING_DEP"), "{report:#?}");
}

fn rules(report: &DiagnosticsReport) -> Vec<&str> {
    report
        .findings
        .iter()
        .map(|entry| entry.finding.rule().as_str())
        .collect()
}

/// A passagem rápida não lê jars; a completa (Verificar agora e Verificação final) lê o jar
/// guardado no pack e acha a dependência que falta, com o item ligado ao pack, a correção
/// "Adicionar dependência" e a evidência do `fabric.mod.json`. O relatório fica gravado,
/// vale até o pack mudar, e "Ignorar neste pack" grava o achado em `.warden/project.toml`
/// sem bloquear mais o teste.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn completa_acha_dependencia_que_falta_e_ignorar_grava_no_pack() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let jar = meu_mod_jar();
    let (pack, root) = fabric_pack(&state, dir.path(), &cli, &[("mods/meu-mod.jar", &jar)]).await;

    let quick = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert!(quick.checked_mods);
    assert_eq!(quick.item_count, 1);
    assert!(!rules(&quick).contains(&"E_MISSING_DEP"), "{quick:#?}");

    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    let missing = report
        .findings
        .iter()
        .find(|entry| entry.finding.rule().as_str() == "E_MISSING_DEP")
        .unwrap_or_else(|| panic!("sem E_MISSING_DEP: {report:#?}"));
    assert_eq!(missing.finding.severity(), Severity::Error);
    assert_eq!(
        missing.items,
        vec![ReportItem {
            path: Some("mods/meu-mod.jar".into()),
            name: "meu-mod.jar".into(),
        }]
    );
    assert!(missing.finding.fixes().iter().any(|fix| matches!(
        fix,
        SuggestedFix::AddDependency { mod_id, .. } if mod_id == "sodium"
    )));
    assert!(matches!(
        missing.finding.primary_evidence(),
        Evidence::JarMetadata { file_in_jar, .. } if file_in_jar == "fabric.mod.json"
    ));
    assert_eq!(report.blocking_errors(), 1);

    // Gravado e ainda valendo.
    let stored = last_report(&state, pack).unwrap().unwrap();
    assert!(!stored.stale);
    assert_eq!(stored.findings.len(), report.findings.len());

    // Ignorar: grava no pack, não bloqueia mais.
    write_ignored(&root, &missing.id, true).unwrap();
    let project = fs::read_to_string(root.join(".warden/project.toml")).unwrap();
    assert!(project.contains("[diagnostics]"), "{project}");
    assert!(project.contains(&missing.id), "{project}");
    let ignored = last_report(&state, pack).unwrap().unwrap();
    assert_eq!(ignored.blocking_errors(), 0);
    assert!(
        ignored
            .findings
            .iter()
            .any(|entry| entry.id == missing.id && entry.ignored)
    );
    write_ignored(&root, &missing.id, false).unwrap();
    assert_eq!(
        last_report(&state, pack).unwrap().unwrap().blocking_errors(),
        1
    );

    // O pack mudou: o relatório ficou velho.
    fs::write(root.join("mods/outro.jar"), meu_mod_jar()).unwrap();
    PackTransaction::new(root.clone())
        .commit(&cli, &warden_core::CancellationToken::new())
        .await
        .unwrap();
    assert!(last_report(&state, pack).unwrap().unwrap().stale);
}

/// Mod do pack sem jar ainda (acabou de entrar pela correção "Adicionar dependência" e não foi
/// baixado): "Verificar agora" não o dá como ausente; vale a passagem rápida, e a completa
/// fica para a "Verificação final" do Testar.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sem_o_jar_de_um_mod_a_completa_vira_rapida() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let _server = modrinth(&mut state).await;
    let jar = meu_mod_jar();
    let meta = sodium_metafile("client");
    let (pack, _root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[
            ("mods/meu-mod.jar", &jar),
            ("mods/sodium.pw.toml", meta.as_bytes()),
        ],
    )
    .await;
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_eq!(report.pass, CheckPass::Quick);
    assert!(!rules(&report).contains(&"E_MISSING_DEP"), "{report:#?}");
}

/// Um `.pw.toml` por URL (sem fonte para consultar) com o lado e o fim do arquivo dados.
fn url_metafile(id: &str, side: &str, extra: &str) -> String {
    format!(
        "name = \"{id}\"\nfilename = \"{id}.jar\"\nside = \"{side}\"\n\n\
         [download]\nurl = \"https://example.com/{id}.jar\"\nhash-format = \"sha512\"\n\
         hash = \"{:0128x}\"\n{extra}",
        // Hash pelo tamanho do nome: num mesmo pack, nenhum item passa por cópia do outro.
        id.len()
    )
}

/// "Meu Mod" guardado no pack (exige o Sodium) mais um item por URL, sem jar na instância.
async fn pack_with_item(
    dir: &Path,
    state: &AppState,
    cli: &Packwiz,
    path: &str,
    metafile: &str,
) -> (PackId, PathBuf) {
    let jar = meu_mod_jar();
    let files: [(&str, &[u8]); 2] = [
        ("mods/meu-mod.jar", &jar),
        (path, metafile.as_bytes()),
    ];
    fabric_pack(state, dir, cli, &files).await
}

/// Confere que a passagem completa valeu e leu os jars (achou a dependência que falta).
fn assert_complete(report: &DiagnosticsReport) {
    assert_eq!(report.pass, CheckPass::Complete, "{report:#?}");
    assert!(rules(report).contains(&"E_MISSING_DEP"), "{report:#?}");
}

/// Um mod só de servidor nunca vai para a instância de teste: não ter o jar dele não impede a
/// verificação completa.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mod_so_de_servidor_nao_impede_a_completa() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let meta = url_metafile("so-servidor", "server", "");
    let path = "mods/so-servidor.pw.toml";
    let (pack, _root) = pack_with_item(dir.path(), &state, &cli, path, &meta).await;
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_complete(&report);
}

/// O Crash Assistant marcado em `[player-tools]` fica fora do teste normal (D16): não ter o jar
/// dele não impede a verificação completa.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn crash_assistant_marcado_nao_impede_a_completa() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let meta = url_metafile("crash-assistant", "client", "");
    let path = "mods/crash-assistant.pw.toml";
    let (pack, root) = pack_with_item(dir.path(), &state, &cli, path, &meta).await;

    // Sem a marcação, é um mod como outro qualquer, ainda sem jar.
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_eq!(report.pass, CheckPass::Quick);

    fs::create_dir_all(root.join(".warden")).unwrap();
    fs::write(
        root.join(".warden/project.toml"),
        format!("[player-tools]\ncrash-assistant = \"{path}\"\n"),
    )
    .unwrap();
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_complete(&report);
}

/// Um opcional desligado não vai para a instância de teste. Valem as mesmas escolhas do Testar:
/// o padrão do item, a gravada na instância e a do perfil ativo, nesta ordem crescente de força.
/// A cópia que sobrou de um opcional desligado também não conta como presente.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn opcional_desligado_nao_impede_a_completa_e_segue_as_escolhas_do_teste() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let path = "mods/sodium.pw.toml";
    let meta = url_metafile("sodium", "client", "\n[option]\noptional = true\n");
    let (pack, _root) = pack_with_item(dir.path(), &state, &cli, path, &meta).await;
    let dirs = InstanceDirs::for_pack(&state.paths, pack);

    // Desligado por padrão: não faz falta.
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_complete(&report);

    // Ligado na instância e ainda sem jar: volta a valer a rápida.
    let mut saved = warden_instance::OptionalChoices::default();
    saved.set(path, true);
    saved.save(&dirs.state_dir).unwrap();
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_eq!(report.pass, CheckPass::Quick);
    assert!(!rules(&report).contains(&"E_MISSING_DEP"), "{report:#?}");

    // Ligado e baixado: a completa vale e a dependência está lá.
    fs::create_dir_all(dirs.game_dir.join("mods")).unwrap();
    let sodium = fabric_jar(&serde_json::json!({
        "schemaVersion": 1, "id": "sodium", "version": "0.8.13", "environment": "client"
    }));
    fs::write(dirs.game_dir.join("mods/sodium.jar"), sodium).unwrap();
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_eq!(report.pass, CheckPass::Complete);
    assert!(!rules(&report).contains(&"E_MISSING_DEP"), "{report:#?}");

    // O perfil ativo o desliga: o próximo teste tira a cópia, e a dependência vai faltar.
    let mut fields = crate::test_profiles::resolve(&state, pack, None)
        .unwrap()
        .fields;
    fields.optionals = Some(BTreeMap::from([(path.to_owned(), false)]));
    let profile =
        crate::test_profiles::create_profile(&state, pack, "Sem Sodium", fields).unwrap();
    crate::test_profiles::select_profile(&state, pack, &profile.id).unwrap();
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_complete(&report);
}

/// Um Java instalado de mentira (só o que a escolha lê: o `warden-runtime.json` e o programa).
fn fake_java(state: &AppState, major: u32) -> warden_java::RuntimeId {
    let platform = warden_java::Platform::current().unwrap();
    let id = warden_java::RuntimeId::new(
        warden_java::RuntimeSource::Temurin,
        &warden_java::JavaVersion::new(major, 0, 1, 0, 1),
        "teste",
        platform,
    );
    let home = state.paths.runtimes_dir().join(id.as_str());
    let java = platform.java_in(&home);
    fs::create_dir_all(java.parent().unwrap()).unwrap();
    fs::write(&java, "").unwrap();
    fs::write(
        home.join(warden_java::METADATA_FILE),
        serde_json::json!({
            "schema": 1, "source": "temurin",
            "version": { "major": major, "minor": 0, "security": 1, "patch": 0, "build": 1 },
            "vendor": "Teste", "releaseName": "teste", "arch": "x64", "installedAtMs": 0
        })
        .to_string(),
    )
    .unwrap();
    id
}

/// O Java da verificação é o do perfil ativo, como no Testar, e não o do Padrão: com o mod
/// compilado para o Java 25, só o perfil com o Java 21 acusa `E_JAVA`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn java_da_verificacao_e_o_do_perfil_ativo() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut bytes);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("fabric.mod.json", options).unwrap();
    zip.write_all(br#"{"schemaVersion": 1, "id": "novo", "version": "1.0.0"}"#)
        .unwrap();
    zip.start_file("novo/Novo.class", options).unwrap();
    // Classe do Java 25 (versão 69).
    zip.write_all(&[0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 69])
        .unwrap();
    zip.finish().unwrap();
    let jar = bytes.into_inner();
    let (pack, _root) = fabric_pack(&state, dir.path(), &cli, &[("mods/novo.jar", &jar)]).await;
    let (java_21, java_25) = (fake_java(&state, 21), fake_java(&state, 25));

    for (default, active, accused) in [(&java_21, &java_25, false), (&java_25, &java_21, true)] {
        let mut settings = crate::commands::pack_meta::read_test_settings(&state, pack).unwrap();
        settings.java = Some(default.clone());
        crate::commands::pack_meta::write_test_settings(&state, pack, settings).unwrap();
        let mut fields = crate::test_profiles::resolve(&state, pack, Some("default"))
            .unwrap()
            .fields;
        fields.java = Some(active.clone());
        let name = format!("Com {active}");
        let profile = crate::test_profiles::create_profile(&state, pack, &name, fields).unwrap();
        crate::test_profiles::select_profile(&state, pack, &profile.id).unwrap();

        let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
        assert_eq!(report.pass, CheckPass::Complete);
        assert_eq!(
            rules(&report).contains(&"E_JAVA"),
            accused,
            "Padrão {default}, ativo {active}: {report:#?}"
        );
    }
}

/// Se o relatório gravado ficou velho.
fn is_stale(state: &AppState, pack: PackId) -> bool {
    last_report(state, pack).unwrap().unwrap().stale
}

/// Cria um perfil com os campos do Padrão mudados por `change` e o torna o ativo.
fn activate_profile(
    state: &AppState,
    pack: PackId,
    name: &str,
    change: impl FnOnce(&mut crate::test_profiles::ProfileFields),
) {
    let mut fields = crate::test_profiles::resolve(state, pack, Some("default"))
        .unwrap()
        .fields;
    change(&mut fields);
    let profile = crate::test_profiles::create_profile(state, pack, name, fields).unwrap();
    crate::test_profiles::select_profile(state, pack, &profile.id).unwrap();
}

/// O relatório depende dos opcionais ligados no teste, que ficam fora do pack: mudar a escolha
/// da instância, ou trocar para um perfil com outra, deixa o relatório velho. Desfazer a mudança
/// ou verificar de novo o deixa valendo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mudar_um_opcional_do_teste_deixa_o_relatorio_velho() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let path = "mods/sodium.pw.toml";
    let meta = url_metafile("sodium", "client", "\n[option]\noptional = true\n");
    let (pack, _root) = pack_with_item(dir.path(), &state, &cli, path, &meta).await;
    let dirs = InstanceDirs::for_pack(&state.paths, pack);
    check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert!(!is_stale(&state, pack));

    let mut choices = warden_instance::OptionalChoices::default();
    choices.set(path, true);
    choices.save(&dirs.state_dir).unwrap();
    assert!(is_stale(&state, pack), "opcional ligado na instância");
    check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert!(!is_stale(&state, pack));

    activate_profile(&state, pack, "Sem Sodium", |fields| {
        fields.optionals = Some(BTreeMap::from([(path.to_owned(), false)]));
    });
    assert!(is_stale(&state, pack), "opcional desligado no perfil ativo");
    crate::test_profiles::select_profile(&state, pack, "default").unwrap();
    assert!(!is_stale(&state, pack), "de volta ao perfil conferido");
}

/// O relatório também depende do Java do perfil ativo; o que não muda o resultado (a memória)
/// não o deixa velho.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mudar_o_java_do_teste_deixa_o_relatorio_velho() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let jar = meu_mod_jar();
    let (pack, _root) = fabric_pack(&state, dir.path(), &cli, &[("mods/meu-mod.jar", &jar)]).await;
    check(&state, pack, CheckPass::Complete, None).await.unwrap();

    activate_profile(&state, pack, "Mais memória", |fields| {
        fields.memory = crate::settings::TestMemory::Fixed { mb: 4096 };
    });
    assert!(!is_stale(&state, pack), "só a memória mudou");

    let java = fake_java(&state, 25);
    activate_profile(&state, pack, "Java 25", |fields| fields.java = Some(java));
    assert!(is_stale(&state, pack));
    check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert!(!is_stale(&state, pack));
}

/// Relatório de uma versão anterior, sem o registro dos ajustes do teste: não fica velho só por
/// isso (o pack continua o mesmo).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relatorio_antigo_sem_os_ajustes_do_teste_continua_valendo() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let jar = meu_mod_jar();
    let (pack, _root) = fabric_pack(&state, dir.path(), &cli, &[("mods/meu-mod.jar", &jar)]).await;
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();

    // O arquivo da versão anterior é o relatório como a interface o recebe.
    let file = super::report::reports_dir(state.paths.data_dir()).join(format!("{pack}.json"));
    fs::write(&file, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    let java = fake_java(&state, 25);
    activate_profile(&state, pack, "Java 25", |fields| fields.java = Some(java));
    assert_eq!(last_report(&state, pack).unwrap(), Some(report));
}

/// app-diag-3: o relatório completo de uma versão anterior não diz com qual Java foi feito. A
/// passagem rápida o troca, em vez de manter como atual o que valia para outro Java.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rapida_troca_o_relatorio_completo_sem_os_ajustes_do_teste() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let jar = meu_mod_jar();
    let (pack, _root) = fabric_pack(&state, dir.path(), &cli, &[("mods/meu-mod.jar", &jar)]).await;
    let report = check(&state, pack, CheckPass::Complete, None)
        .await
        .unwrap();
    let data_dir = state.paths.data_dir();
    super::report::store_report(data_dir, pack, &report, None);
    let java = fake_java(&state, 25);
    activate_profile(&state, pack, "Java 25", |fields| fields.java = Some(java));

    let quick = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert_eq!(last_report(&state, pack).unwrap(), Some(quick));
    let stored = super::report::load_stored(data_dir, pack).unwrap();
    assert!(stored.setup.is_some(), "os ajustes de agora são gravados");
}

/// Roda a "Verificação final" pelo gancho do Testar, com as pastas, o modo e o perfil do teste
/// (`None`: o ativo).
async fn final_check(
    state: &AppState,
    pack: PackId,
    root: &Path,
    dirs: &InstanceDirs,
    mode: crate::test_session::TestMode,
    profile: Option<&str>,
) -> Result<DiagnosticsReport, AppError> {
    let profile = crate::test_profiles::resolve(state, pack, profile)?;
    let hook = crate::test_hooks::registered()
        .into_iter()
        .find(|hook| hook.name() == "diagnostics")
        .unwrap();
    let operation = state
        .operations
        .start(OperationKind::new("test.start"), Some(pack), true);
    hook.before_launch(&crate::test_hooks::HookContext {
        state,
        paths: &state.paths,
        pack_id: pack,
        pack_root: root,
        dirs,
        mode,
        profile: &profile,
        operation: &operation,
        ignore_pack_errors: false,
        perf_profile: false,
    })
    .await?;
    Ok(last_report(state, pack)?.unwrap())
}

/// "Testar como o jogador recebe" instala todos os opcionais e o Crash Assistant numa instância
/// limpa: a verificação final confere essa pasta, e não a do teste normal com as escolhas do
/// perfil.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn como_o_jogador_confere_a_instancia_limpa_com_todos_os_opcionais() {
    use crate::test_session::TestMode;

    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let jar = meu_mod_jar();
    let sodium = url_metafile("sodium", "client", "\n[option]\noptional = true\n");
    let crash = url_metafile("crash-assistant", "client", "");
    let (pack, root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[
            ("mods/meu-mod.jar", &jar),
            ("mods/sodium.pw.toml", sodium.as_bytes()),
            ("mods/crash-assistant.pw.toml", crash.as_bytes()),
        ],
    )
    .await;
    fs::create_dir_all(root.join(".warden")).unwrap();
    fs::write(
        root.join(".warden/project.toml"),
        "[player-tools]\ncrash-assistant = \"mods/crash-assistant.pw.toml\"\n",
    )
    .unwrap();
    let clean = warden_instance::CleanInstance::create(&state.paths.tmp_dir(), "01").unwrap();
    let mods = clean.dirs().game_dir.join("mods");
    fs::create_dir_all(&mods).unwrap();
    let simple = |id: &str| {
        fabric_jar(&serde_json::json!({ "schemaVersion": 1, "id": id, "version": "1.0.0" }))
    };
    fs::write(mods.join("meu-mod.jar"), &jar).unwrap();
    fs::write(mods.join("sodium.jar"), simple("sodium")).unwrap();
    fs::write(mods.join("crash-assistant.jar"), simple("crash_assistant")).unwrap();

    let report = final_check(&state, pack, &root, clean.dirs(), TestMode::AsPlayer, None)
        .await
        .unwrap();
    assert_eq!(report.pass, CheckPass::Complete, "{report:#?}");
    assert!(!rules(&report).contains(&"E_MISSING_DEP"), "{report:#?}");

    // O relatório vale para o modo dele: as escolhas dos opcionais, que esse modo ignora, não o
    // deixam velho; o Java do perfil, sim.
    assert!(!report.stale);
    let dirs = InstanceDirs::for_pack(&state.paths, pack);
    let mut choices = warden_instance::OptionalChoices::default();
    choices.set("mods/sodium.pw.toml", true);
    choices.save(&dirs.state_dir).unwrap();
    assert!(!is_stale(&state, pack));
    warden_instance::OptionalChoices::default()
        .save(&dirs.state_dir)
        .unwrap();
    let java = fake_java(&state, 25);
    activate_profile(&state, pack, "Java 25", |fields| fields.java = Some(java));
    assert!(is_stale(&state, pack));
    crate::test_profiles::select_profile(&state, pack, "default").unwrap();

    // O teste normal não leva o opcional desligado: a dependência falta mesmo.
    let error = final_check(&state, pack, &root, &dirs, TestMode::Normal, None)
        .await
        .unwrap_err();
    assert_eq!(
        error.code,
        crate::error::ErrorCode::App(crate::error::AppErrorCode::TestPackHasErrors)
    );

    // O Crash Assistant vai ao jogador: sem o jar dele, falta um arquivo e vale a rápida.
    fs::remove_file(mods.join("crash-assistant.jar")).unwrap();
    let report = final_check(&state, pack, &root, clean.dirs(), TestMode::AsPlayer, None)
        .await
        .unwrap();
    assert_eq!(report.pass, CheckPass::Quick);
}

/// CA-T32-05: os itens repetidos são só um conselho. Sem conseguir guardar nada deles, a
/// "Verificação final" do Testar passa do mesmo jeito.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn falha_nos_itens_repetidos_nao_barra_o_teste() {
    use crate::commands::duplicates;
    use crate::test_session::TestMode;

    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let jar =
        fabric_jar(&serde_json::json!({ "schemaVersion": 1, "id": "solo", "version": "1.0.0" }));
    let (pack, root) = fabric_pack(&state, dir.path(), &cli, &[("mods/solo.jar", &jar)]).await;
    let dirs = InstanceDirs::for_pack(&state.paths, pack);
    fs::create_dir_all(dirs.game_dir.join("mods")).unwrap();
    fs::write(dirs.game_dir.join("mods/solo.jar"), &jar).unwrap();
    // Arquivos no lugar das duas pastas: nem o cache nem o registro da verificação se gravam.
    let cache = warden_jarmeta::index::JarIndexCache::in_cache_dir(&state.paths.cache_dir());
    let registry = super::report::reports_dir(state.paths.data_dir()).join("duplicates");
    for blocked in [cache.dir().join("materiais"), registry] {
        fs::create_dir_all(blocked.parent().unwrap()).unwrap();
        fs::write(blocked, "").unwrap();
    }

    let report = final_check(&state, pack, &root, &dirs, TestMode::Normal, None)
        .await
        .unwrap();
    assert_eq!(report.pass, CheckPass::Complete, "{report:#?}");
    assert_eq!(duplicates::get_impl(&state, pack).await.unwrap(), None);
}

/// O teste em andamento segue com o perfil com que começou, mesmo que outro seja o ativo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verificacao_final_usa_o_perfil_do_teste_em_andamento() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let path = "mods/sodium.pw.toml";
    let meta = url_metafile("sodium", "client", "\n[option]\noptional = true\n");
    let (pack, root) = pack_with_item(dir.path(), &state, &cli, path, &meta).await;
    let dirs = InstanceDirs::for_pack(&state.paths, pack);
    fs::create_dir_all(dirs.game_dir.join("mods")).unwrap();
    let sodium =
        fabric_jar(&serde_json::json!({ "schemaVersion": 1, "id": "sodium", "version": "1.0.0" }));
    fs::write(dirs.game_dir.join("mods/sodium.jar"), sodium).unwrap();
    let mut fields = crate::test_profiles::resolve(&state, pack, None)
        .unwrap()
        .fields;
    fields.optionals = Some(BTreeMap::from([(path.to_owned(), true)]));
    let profile =
        crate::test_profiles::create_profile(&state, pack, "Com Sodium", fields).unwrap();
    crate::test_profiles::select_profile(&state, pack, "default").unwrap();

    let mode = crate::test_session::TestMode::Normal;
    let report = final_check(&state, pack, &root, &dirs, mode, Some(&profile.id))
        .await
        .unwrap();
    assert_eq!(report.pass, CheckPass::Complete, "{report:#?}");
    assert!(
        final_check(&state, pack, &root, &dirs, mode, None)
            .await
            .is_err(),
        "no perfil ativo, o Sodium fica desligado"
    );
}

/// O link do pack publicado pode entregar um arquivo guardado no pack mais antigo que o da pasta:
/// no "como o jogador recebe", vale o jar que chegou à instância limpa.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn como_o_jogador_le_o_jar_recebido_e_nao_o_da_pasta_do_pack() {
    use crate::test_session::TestMode;

    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let simple =
        fabric_jar(&serde_json::json!({ "schemaVersion": 1, "id": "meumod", "version": "0.9.0" }));
    let (pack, root) =
        fabric_pack(&state, dir.path(), &cli, &[("mods/meu-mod.jar", &simple)]).await;
    let clean = warden_instance::CleanInstance::create(&state.paths.tmp_dir(), "02").unwrap();

    // O jogador não recebeu o arquivo: a passagem completa não tem o que ler.
    let report = final_check(&state, pack, &root, clean.dirs(), TestMode::AsPlayer, None)
        .await
        .unwrap();
    assert_eq!(report.pass, CheckPass::Quick);

    // Recebeu um que exige o Sodium, que não está no pack.
    let mods = clean.dirs().game_dir.join("mods");
    fs::create_dir_all(&mods).unwrap();
    fs::write(mods.join("meu-mod.jar"), meu_mod_jar()).unwrap();
    assert!(
        final_check(&state, pack, &root, clean.dirs(), TestMode::AsPlayer, None)
            .await
            .is_err()
    );
    assert_complete(&last_report(&state, pack).unwrap().unwrap());
}

/// Com o índice numa subpasta, as escolhas dos opcionais usam o caminho relativo ao índice (a
/// chave da materialização) e a marcação do Crash Assistant, o relativo ao pack.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn indice_em_subpasta_usa_as_chaves_da_copia_do_teste() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let root = dir.path().join("pack");
    let mods = root.join("meta/mods");
    fs::create_dir_all(&mods).unwrap();
    fs::create_dir_all(root.join(".warden")).unwrap();
    fs::write(
        root.join("pack.toml"),
        "name = \"Vale\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"meta/index.toml\"\n\
         hash-format = \"sha256\"\nhash = \"\"\n\n[versions]\nfabric = \"0.16.10\"\nminecraft = \"1.21.1\"\n",
    )
    .unwrap();
    fs::write(
        root.join("meta/index.toml"),
        "hash-format = \"sha256\"\n\n[[files]]\nfile = \"mods/meu-mod.jar\"\nhash = \"00\"\n\n\
         [[files]]\nfile = \"mods/opcional.pw.toml\"\nhash = \"00\"\nmetafile = true\n\n\
         [[files]]\nfile = \"mods/crash-assistant.pw.toml\"\nhash = \"00\"\nmetafile = true\n",
    )
    .unwrap();
    fs::write(
        root.join(".warden/project.toml"),
        "[player-tools]\ncrash-assistant = \"meta/mods/crash-assistant.pw.toml\"\n",
    )
    .unwrap();
    fs::write(mods.join("meu-mod.jar"), meu_mod_jar()).unwrap();
    fs::write(
        mods.join("crash-assistant.pw.toml"),
        url_metafile("crash-assistant", "client", ""),
    )
    .unwrap();
    let option = "\n[option]\noptional = true\ndefault = true\n";
    fs::write(
        mods.join("opcional.pw.toml"),
        url_metafile("opcional", "both", option),
    )
    .unwrap();
    let record = PackRecord {
        id: PackId::new(),
        name: "Vale".into(),
        path: root,
        last_test: None,
        extra: BTreeMap::new(),
    };
    let pack = record.id;
    state.packs.insert(record).unwrap();

    // Ligado por padrão e sem jar.
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_eq!(report.pass, CheckPass::Quick);

    let mut saved = warden_instance::OptionalChoices::default();
    saved.set("mods/opcional.pw.toml", false);
    saved
        .save(&InstanceDirs::for_pack(&state.paths, pack).state_dir)
        .unwrap();
    let report = check(&state, pack, CheckPass::Complete, None).await.unwrap();
    assert_complete(&report);
}

/// "Mudar lado" de ponta a ponta: o Modrinth diz que o Sodium só funciona no cliente e o pack o
/// manda para os dois lados (`W_SIDE` com a correção "Só cliente"); o "Alterar lado" da lista
/// de Mods grava `side = "client"` e a verificação seguinte não acha mais o problema.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mudar_lado_de_ponta_a_ponta() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let _server = modrinth(&mut state).await;
    let meta = sodium_metafile("both");
    let (pack, root) = fabric_pack(
        &state,
        dir.path(),
        &cli,
        &[("mods/sodium.pw.toml", meta.as_bytes())],
    )
    .await;

    let report = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    let side = report
        .findings
        .iter()
        .find(|entry| entry.finding.rule().as_str() == "W_SIDE")
        .unwrap_or_else(|| panic!("sem W_SIDE: {report:#?}"));
    assert_eq!(side.items[0].name, "Sodium");
    assert_eq!(side.items[0].path.as_deref(), Some("mods/sodium.pw.toml"));
    let fix = side
        .finding
        .fixes()
        .iter()
        .find_map(|fix| match fix {
            SuggestedFix::SetSide { side, .. } => Some(*side),
            _ => None,
        })
        .unwrap();
    assert_eq!(fix, warden_diagnostics::FindingSide::Client);
    assert!(matches!(
        side.finding.primary_evidence(),
        Evidence::Api { field, .. } if field == "server_side"
    ));

    // O mesmo comando do "Alterar lado" da lista de Mods.
    crate::commands::inventory::set_side_impl(
        &state,
        &cli,
        pack,
        &["mods/sodium.pw.toml".to_owned()],
        warden_project::side::SideChoice::Client,
    )
    .await
    .unwrap();
    assert!(
        fs::read_to_string(root.join("mods/sodium.pw.toml"))
            .unwrap()
            .contains("side = \"client\"")
    );
    let again = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert!(!rules(&again).contains(&"W_SIDE"), "{again:#?}");
}

/// "Adicionar dependência": o id do mod no jar (`sodium`) vira o projeto do Modrinth, que a
/// interface leva ao diálogo de dependências; um id que a fonte não conhece não vira nada.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adicionar_dependencia_acha_o_projeto_pelo_id_do_mod() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = test_state(dir.path());
    let _server = modrinth(&mut state).await;
    let found = find_dependency(&state, "sodium", None).await.unwrap();
    assert_eq!(
        found,
        DependencyCandidate {
            source: SourceId::Modrinth,
            project_id: "AANobbMI".into(),
            name: "Sodium".into(),
        }
    );
    // Os projetos da CurseForge são números: um id de mod num achado dela é procurado no Modrinth.
    assert_eq!(
        find_dependency(&state, "sodium", Some(SourceId::Curseforge)).await,
        Some(found)
    );
    assert!(find_dependency(&state, "nao_existe", None).await.is_none());
    assert!(find_dependency(&state, "  ", None).await.is_none());
}

/// Pack sem loader (vanilla): nada de mods para conferir, sem erro.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pack_vanilla_nao_tem_o_que_conferir() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let root = dir.path().join("pack");
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join("pack.toml"),
        warden_packwiz::PackManifest::new("Vanilla", "1.20.1").to_toml_string(),
    )
    .unwrap();
    fs::write(
        root.join("index.toml"),
        warden_packwiz::PackIndex::default().to_toml_string(),
    )
    .unwrap();
    PackTransaction::new(root.clone())
        .commit(&cli, &warden_core::CancellationToken::new())
        .await
        .unwrap();
    let record = PackRecord {
        id: PackId::new(),
        name: "Vanilla".into(),
        path: root,
        last_test: None,
        extra: BTreeMap::new(),
    };
    let id = record.id;
    state.packs.insert(record).unwrap();
    let report = check(&state, id, CheckPass::Complete, None).await.unwrap();
    assert!(!report.checked_mods);
    assert!(report.findings.is_empty());
}

#[test]
fn ignorar_preserva_o_resto_do_project_toml() {
    let before = "# Ferramentas do jogador\n[player-tools]\nspark = \"mods/spark.pw.toml\"\n";
    let after = with_ignored(before, "W_SIDE|mods/xaero.pw.toml", true).unwrap();
    assert!(after.starts_with(before), "{after}");
    assert_eq!(
        parse_ignored(&after).unwrap().into_iter().collect::<Vec<_>>(),
        ["W_SIDE|mods/xaero.pw.toml"]
    );
    // Repetir não duplica; desfazer tira só o achado.
    let twice = with_ignored(&after, "W_SIDE|mods/xaero.pw.toml", true).unwrap();
    assert_eq!(twice, after);
    let undone = with_ignored(&after, "W_SIDE|mods/xaero.pw.toml", false).unwrap();
    assert!(parse_ignored(&undone).unwrap().is_empty());
    assert!(undone.contains("spark = \"mods/spark.pw.toml\""));
    assert!(with_ignored("isto não é [toml", "x", true).is_err());
    assert!(parse_ignored("").unwrap().is_empty());
}

fn finding(rule: &str, items: &[ItemRef]) -> Finding {
    let mut finding = Finding::new(
        RuleCode::parse(rule).unwrap(),
        Severity::Warning,
        "diagnostics.pretest.x",
        Evidence::PackFile {
            path: "pack.toml".into(),
            excerpt: "x".into(),
        },
    );
    for item in items {
        finding = finding.with_item(item.clone());
    }
    finding
}

#[test]
fn id_do_achado_e_estavel_e_nao_depende_da_ordem() {
    let a = ItemRef::Metafile {
        path: "mods/a.pw.toml".into(),
    };
    let b = ItemRef::ModId { id: "balm".into() };
    let resolved = |path: Option<&str>, name: &str| ReportItem {
        path: path.map(ToOwned::to_owned),
        name: name.into(),
    };
    let one = finding_id(
        &finding("E_KNOWN_CONFLICT", &[a.clone(), b.clone()]),
        &[resolved(Some("mods/a.pw.toml"), "A"), resolved(None, "balm")],
    );
    let other = finding_id(
        &finding("E_KNOWN_CONFLICT", &[b, a]),
        &[resolved(None, "balm"), resolved(Some("mods/a.pw.toml"), "A")],
    );
    assert_eq!(one, "E_KNOWN_CONFLICT|mod:balm|mods/a.pw.toml");
    assert_eq!(one, other);
}

#[test]
fn itens_do_log_ligam_ao_pack_pelo_id_e_pelo_arquivo() {
    let items = vec![warden_project::inventory::InventoryItem {
        key: "modrinth:x".into(),
        path: "mods/waystones.pw.toml".into(),
        kind: warden_project::inventory::ItemKind::Mod,
        state: warden_project::inventory::ItemState::Ok,
        name: "Waystones".into(),
        file_name: Some("waystones-14.1.6.jar".into()),
        version: Some("14.1.6".into()),
        source: warden_project::inventory::ItemSource::Modrinth,
        side: warden_project::inventory::ItemSide::Both,
        side_editable: true,
        pinned: false,
        optional: false,
        project_id: None,
        source_version_id: None,
        summary: None,
        icon_url: None,
        error: None,
    }];
    let mod_paths = HashMap::from([("waystones".to_owned(), "mods/waystones.pw.toml".to_owned())]);
    let mod_names = HashMap::from([("balm".to_owned(), "Balm".to_owned())]);
    let names = ItemNames::new(&items, &mod_paths, &mod_names);
    let waystones = ReportItem {
        path: Some("mods/waystones.pw.toml".into()),
        name: "Waystones".into(),
    };
    assert_eq!(
        names.resolve(&ItemRef::ModId {
            id: "waystones".into()
        }),
        waystones
    );
    assert_eq!(
        names.resolve(&ItemRef::JarFile {
            name: "WAYSTONES-14.1.6.jar".into()
        }),
        waystones
    );
    assert_eq!(
        names.resolve(&ItemRef::ModId { id: "balm".into() }),
        ReportItem {
            path: None,
            name: "Balm".into()
        }
    );
    assert_eq!(
        names.resolve(&ItemRef::Metafile {
            path: "mods/sumiu.pw.toml".into()
        }),
        ReportItem {
            path: None,
            name: "sumiu".into()
        }
    );
}

/// O que vai para a tela (e para o "Copiar relatório") não tem o nome do usuário do computador,
/// o do jogador, IPs nem chaves (CA-T14-04 aplicado à tela).
#[test]
fn trechos_e_parametros_vao_redigidos_para_a_tela() {
    let profile = RedactionProfile::from_env_vars(|_| None).with_player("Kriticales");
    let redactor = Redactor::new(profile);
    let log = "[12:00:00] Kriticales entrou de 192.168.0.12 com C:\\Users\\Maria\\AppData\\Roaming e $2a$10$abcdefghijklmnopqrstuv";
    let original = Finding::new(
        RuleCode::parse("E_CRASH_REPORT").unwrap(),
        Severity::Error,
        "diagnostico.achados.crashReport",
        Evidence::log("logs/latest.log", 12, log),
    )
    .with_param("description", "C:\\Users\\Maria\\mundo")
    .with_fix(SuggestedFix::ChangeMemory);
    let redacted = redact_finding(&original, &redactor);
    let Evidence::Log { excerpt, line, .. } = redacted.primary_evidence() else {
        panic!("esperava log");
    };
    assert_eq!(*line, 12);
    for secret in ["Maria", "Kriticales", "192.168.0.12", "$2a$10$"] {
        assert!(!excerpt.contains(secret), "{secret} em {excerpt}");
        assert!(
            !redacted.param("description").unwrap().contains(secret),
            "{secret}"
        );
    }
    assert_eq!(redacted.fixes(), original.fixes());
    assert_eq!(redacted.rule(), original.rule());
}

/// diag-saude-console-redacao-2: a versão de quatro números do JEI virava `<ip>` na explicação do
/// travamento. Só os parâmetros de versão ficam de fora da regra de IPv4.
#[test]
fn versoes_de_quatro_numeros_ficam_nos_parametros_de_versao() {
    let redactor = Redactor::new(RedactionProfile::from_env_vars(|_| None));
    let mut original = Finding::new(
        RuleCode::parse("E_CRASH_REPORT").unwrap(),
        Severity::Error,
        "diagnostico.achados.crashReport",
        Evidence::log("logs/latest.log", 12, "x"),
    )
    .with_param("range", "[15.20.0.110,)")
    .with_param("description", "conectar 15.20.0.106");
    for name in ["actual", "needed", "found", "mod_version"] {
        original = original.with_param(name, "15.20.0.106");
    }
    let redacted = redact_finding(&original, &redactor);
    assert_eq!(redacted.param("range"), Some("[15.20.0.110,)"));
    for name in ["actual", "needed", "found", "mod_version"] {
        assert_eq!(redacted.param(name), Some("15.20.0.106"), "{name}");
    }
    assert_eq!(redacted.param("description"), Some("conectar <ip>"));
    // O resto da redação continua valendo nas chaves de versão, e um endereço com porta também.
    let odd = original.with_param("actual", "C:\\Users\\Maria\\x em /10.0.0.5:25565");
    assert_eq!(
        redact_finding(&odd, &redactor).param("actual"),
        Some("C:\\Users\\<usuário>\\x em /<ip>:25565")
    );
}

/// "Verificar agora" (e a verificação automática da seção Problemas) aparece nas Tarefas como
/// "Verificar o pack" (`diagnostics.check`), do pack, até terminar, mesmo quando falha.
#[tokio::test]
async fn verificar_agora_registra_a_tarefa() {
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let pack = PackId::new();
    run_check(&state, pack).await.unwrap_err();
    let operations = state.operations.list();
    assert_eq!(operations.len(), 1, "{operations:#?}");
    let operation = &operations[0];
    assert_eq!(operation.kind.as_str(), "diagnostics.check");
    assert_eq!(operation.pack_id, Some(pack));
    assert_eq!(
        operation.state,
        crate::operations::OperationState::Failed
    );
}

/// Os `E_MISSING_DEP` da passagem rápida (gravidade e frase) de um pack com os arquivos dados.
async fn missing_deps(
    state: &AppState,
    dir: &Path,
    cli: &Packwiz,
    files: &[(&str, &[u8])],
) -> Vec<(Severity, String)> {
    let (pack, _root) = fabric_pack(state, dir, cli, files).await;
    check(state, pack, CheckPass::Quick, None)
        .await
        .unwrap()
        .findings
        .iter()
        .filter(|entry| entry.finding.rule().as_str() == "E_MISSING_DEP")
        .map(|entry| {
            (
                entry.finding.severity(),
                entry.finding.title_key().to_owned(),
            )
        })
        .collect()
}

/// O Modrinth do caso do `MezzConfig`, que também informa o nome do projeto pedido e, com
/// `by_hash` falso, não conhece nenhum arquivo pelo SHA-1.
async fn mezz_modrinth_with_names(state: &mut AppState, by_hash: bool) -> MockServer {
    let modrinth = mezz_modrinth(state).await;
    let project = |id: &str, slug: &str, title: &str| {
        serde_json::json!({
            "id": id, "slug": slug, "project_type": "mod", "title": title, "status": "approved",
            "client_side": "required", "server_side": "required"
        })
    };
    Mock::given(method("GET"))
        .and(path("/projects"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            project("mrJei0001", "jei", "Just Enough Items"),
            project("mrMezz001", "mezzconfig", "MezzConfig"),
        ])))
        .with_priority(1)
        .mount(&modrinth)
        .await;
    if !by_hash {
        Mock::given(method("POST"))
            .and(path("/version_files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
            .with_priority(1)
            .mount(&modrinth)
            .await;
    }
    modrinth
}

/// app-diag-2: com a CurseForge fora do ar, a biblioteca que veio dela continua no pack: achada no
/// Modrinth pelo SHA-1 do `.pw.toml` ou, sem isso, pelo nome.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn curseforge_fora_do_ar_nao_faz_faltar_a_dependencia_dela() {
    for by_hash in [true, false] {
        let Some((dir, mut state, cli)) = setup() else {
            return;
        };
        let _modrinth = mezz_modrinth_with_names(&mut state, by_hash).await;
        let curseforge = mezz_curseforge(&mut state).await;
        Mock::given(wiremock::matchers::any())
            .respond_with(ResponseTemplate::new(503))
            .with_priority(1)
            .mount(&curseforge)
            .await;
        let jei = modrinth_metafile("Just Enough Items", "mrJei0001", "vJei00001");
        // O nome do arquivo não ajuda: no caso do SHA-1, só ele liga os dois.
        let name = if by_hash { "Biblioteca" } else { "MezzConfig" };
        let mezz = curseforge_metafile(name, 920_002, 9_200_020, MEZZ_SHA1);
        let files: [(&str, &[u8]); 2] = [
            ("mods/jei.pw.toml", jei.as_bytes()),
            ("mods/biblioteca.pw.toml", mezz.as_bytes()),
        ];
        let found = missing_deps(&state, dir.path(), &cli, &files).await;
        assert!(found.is_empty(), "pelo SHA-1: {by_hash}: {found:?}");
    }
}

/// A biblioteca do próprio Modrinth que ele não devolveu: o `.pw.toml` já diz qual projeto é.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn item_sem_resposta_da_loja_atende_pelo_projeto_gravado() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let _modrinth = mezz_modrinth(&mut state).await;
    let jei = modrinth_metafile("Just Enough Items", "mrJei0001", "vJei00001");
    let mezz = modrinth_metafile("MezzConfig", "mrMezz001", "vMezz0001");
    let files: [(&str, &[u8]); 2] = [
        ("mods/jei.pw.toml", jei.as_bytes()),
        ("mods/mezzconfig.pw.toml", mezz.as_bytes()),
    ];
    let found = missing_deps(&state, dir.path(), &cli, &files).await;
    assert!(found.is_empty(), "{found:?}");
}

/// diag-pretest-grafo-7: um jar do computador com o nome da biblioteca a atende; com outro nome,
/// pode ser ela, e a falta é um aviso, que não barra o teste. Sem nenhum item desses, é erro.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn jar_do_computador_pode_ser_a_dependencia() {
    let jar = meu_mod_jar();
    let warning = (
        Severity::Warning,
        "diagnostico.achados.dependenciaNaoConfirmada".to_owned(),
    );
    let error = (
        Severity::Error,
        "diagnostics.pretest.e_missing_dep".to_owned(),
    );
    for (local, expected) in [
        (Some("mods/MezzConfig.jar"), None),
        (Some("mods/mezzconfig-1.21.1-4.2.jar"), Some(warning)),
        (None, Some(error)),
    ] {
        let Some((dir, mut state, cli)) = setup() else {
            return;
        };
        let _modrinth = mezz_modrinth_with_names(&mut state, true).await;
        let jei = modrinth_metafile("Just Enough Items", "mrJei0001", "vJei00001");
        let mut files: Vec<(&str, &[u8])> = vec![("mods/jei.pw.toml", jei.as_bytes())];
        files.extend(local.map(|path| (path, jar.as_slice())));
        let found = missing_deps(&state, dir.path(), &cli, &files).await;
        assert_eq!(found, Vec::from_iter(expected), "{local:?}");
    }
}

/// O Modrinth simulado em que a versão gravada do Sodium só é marcada para a 1.21.
async fn sodium_only_for_1_21(state: &mut AppState) -> MockServer {
    let server = modrinth(state).await;
    let mut version = fixture("2026-10-04-version-SMxNOGZ6.json");
    version["game_versions"] = serde_json::json!(["1.21"]);
    Mock::given(method("GET"))
        .and(path("/versions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([version])))
        .with_priority(1)
        .mount(&server)
        .await;
    server
}

/// diag-pretest-grafo-12: o mod marcado só para uma versão do `acceptable-game-versions` do pack
/// é um aviso, que não barra o teste; sem a opção, é erro.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn versao_que_o_pack_tambem_aceita_nao_barra_o_teste() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let _server = sodium_only_for_1_21(&mut state).await;
    let meta = sodium_metafile("client");
    let files: [(&str, &[u8]); 1] = [("mods/sodium.pw.toml", meta.as_bytes())];
    let (pack, root) = fabric_pack(&state, dir.path(), &cli, &files).await;
    let severity = |report: &DiagnosticsReport| {
        let mut wrong = report
            .findings
            .iter()
            .filter(|entry| entry.finding.rule().as_str() == "E_MCVERSION")
            .map(|entry| entry.finding.severity());
        (wrong.next(), wrong.next())
    };
    let report = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert_eq!(severity(&report), (Some(Severity::Error), None));
    assert_eq!(report.blocking_errors(), 1);

    let mut manifest = fs::read_to_string(root.join("pack.toml")).unwrap();
    manifest.push_str("\n[options]\nacceptable-game-versions = [\"1.21\"]\n");
    fs::write(root.join("pack.toml"), manifest).unwrap();
    let report = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert_eq!(severity(&report), (Some(Severity::Warning), None));
    assert_eq!(report.blocking_errors(), 0);
}

/// Um achado do pré-teste sobre `mods/a.pw.toml`, como o relatório o guarda.
fn entry_of(finding: &Finding) -> super::report::ReportFinding {
    let (paths, mod_names) = (HashMap::new(), HashMap::new());
    let redactor = Redactor::new(RedactionProfile::from_env_vars(|_| None));
    report_finding(
        finding,
        None,
        &ItemNames::new(&[], &paths, &mod_names),
        &redactor,
    )
}

/// O mod A sem a dependência `mod_id`.
fn missing(mod_id: &str) -> Finding {
    let a = ItemRef::Metafile {
        path: "mods/a.pw.toml".into(),
    };
    let warning = finding("E_MISSING_DEP", &[]);
    Finding::new(
        warning.rule().clone(),
        Severity::Error,
        warning.title_key(),
        warning.primary_evidence().clone(),
    )
    .with_item(a)
    .with_fix(SuggestedFix::AddDependency {
        mod_id: mod_id.into(),
        version_range: None,
    })
}

/// diag-pretest-grafo-11: cada dependência que falta ao mesmo mod tem o seu identificador:
/// ignorar uma não esconde a outra, que continua barrando o teste.
#[test]
fn ignorar_uma_dependencia_que_falta_nao_esconde_a_outra() {
    let mut findings = vec![entry_of(&missing("b")), entry_of(&missing("c"))];
    assert_ne!(findings[0].id, findings[1].id);
    let first = findings[0].id.clone();
    apply_ignored(&mut findings, &[first].into());
    let ignored: Vec<bool> = findings.iter().map(|entry| entry.ignored).collect();
    assert_eq!(ignored, [true, false]);
}

/// diag-pretest-grafo-11: idem para dois mods recomendados que faltam. O identificador dos outros
/// achados com a correção "Adicionar" não muda.
#[test]
fn recomendados_que_faltam_tem_identificadores_diferentes() {
    let a = ItemRef::Metafile {
        path: "mods/a.pw.toml".into(),
    };
    let recommended = |id: &str| {
        entry_of(
            &finding("W_CONFLICTS", std::slice::from_ref(&a)).with_param("recommended_mod", id),
        )
        .id
    };
    assert_eq!(recommended("b"), "W_CONFLICTS|mod:b|mods/a.pw.toml");
    assert_ne!(recommended("b"), recommended("c"));

    let loader = finding("E_LOADER", &[a]).with_fix(SuggestedFix::AddDependency {
        mod_id: "forgified-fabric-api".into(),
        version_range: None,
    });
    assert_eq!(entry_of(&loader).id, "E_LOADER|mods/a.pw.toml");
}

/// O JEI do `MezzConfig` com o jar baixado, sem a biblioteca que a loja (`mrMezz001`) e o jar
/// (`mezzconfig`) exigem.
async fn jei_without_library(state: &AppState, dir: &Path, cli: &Packwiz) -> (PackId, PathBuf) {
    let jei = modrinth_metafile("Just Enough Items", "mrJei0001", "vJei00001");
    let files: [(&str, &[u8]); 1] = [("mods/jei.pw.toml", jei.as_bytes())];
    let (pack, root) = fabric_pack(state, dir, cli, &files).await;
    let mods = InstanceDirs::for_pack(&state.paths, pack)
        .game_dir
        .join("mods");
    fs::create_dir_all(&mods).unwrap();
    let jar = fabric_jar(&serde_json::json!({
        "schemaVersion": 1, "id": "jei", "version": "1.0.0", "depends": { "mezzconfig": "*" }
    }));
    fs::write(mods.join("mrJei0001.jar"), jar).unwrap();
    (pack, root)
}

/// diag-pretest-grafo-11: a passagem rápida só conhece a falta pela loja. Ignorados os cartões da
/// completa, ela também não barra o teste.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ignorados_na_completa_nao_barram_a_rapida() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let _modrinth = mezz_modrinth_with_names(&mut state, true).await;
    let (pack, root) = jei_without_library(&state, dir.path(), &cli).await;
    let complete = check(&state, pack, CheckPass::Complete, None)
        .await
        .unwrap();
    assert_complete(&complete);
    assert_eq!(complete.blocking_errors(), 2, "{complete:#?}");
    for entry in &complete.findings {
        write_ignored(&root, &entry.id, true).unwrap();
    }
    let quick = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert!(rules(&quick).contains(&"E_MISSING_DEP"), "{quick:#?}");
    assert_eq!(quick.blocking_errors(), 0, "{quick:#?}");
}

/// f-problemas-1: o pack corrigido enquanto a verificação trabalha (sem a trava) deixa velho o
/// relatório devolvido, e a seção Problemas confere de novo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pack_mudado_durante_a_verificacao_devolve_relatorio_velho() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let jar = meu_mod_jar();
    let (pack, root) = fabric_pack(&state, dir.path(), &cli, &[("mods/meu-mod.jar", &jar)]).await;
    let target = CheckTarget::next_test(&state, pack, TestMode::Normal).unwrap();
    let pass = CheckPass::Complete;
    let snapshot = read_snapshot(&state, pack, None).await.unwrap();
    let setup = target.setup().unwrap();
    let report = check_snapshot(&state, pack, &target, setup.clone(), &snapshot, pass)
        .await
        .unwrap()
        .report;
    assert!(!report.stale, "nada mudou");

    let mut transaction = PackTransaction::new(root.clone());
    transaction.delete("mods/meu-mod.jar").unwrap();
    transaction
        .commit(&cli, &warden_core::CancellationToken::new())
        .await
        .unwrap();
    let report = check_snapshot(&state, pack, &target, setup, &snapshot, pass)
        .await
        .unwrap()
        .report;
    assert!(report.stale, "{report:#?}");

    // Sem um dos resumos não há como saber: não é velho, ou a tela conferiria sem parar.
    assert!(changed_since(Some("a"), Some("b")));
    assert!(!changed_since(None, Some("b")) && !changed_since(Some("a"), None));
}

/// app-diag-3: a passagem rápida do Testar não apaga o que a completa achou no mesmo pack. O
/// gancho recebe só o que a rápida achou.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rapida_nao_apaga_o_relatorio_completo_do_mesmo_pack() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let jar = meu_mod_jar();
    let (pack, root) = fabric_pack(&state, dir.path(), &cli, &[("mods/meu-mod.jar", &jar)]).await;
    check(&state, pack, CheckPass::Complete, None)
        .await
        .unwrap();
    let quick = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert_eq!(quick.pass, CheckPass::Quick);
    assert_eq!(quick.blocking_errors(), 0, "{quick:#?}");
    let last = last_report(&state, pack).unwrap().unwrap();
    assert_complete(&last);
    assert!(!last.stale);

    // O pack mudou: o relatório completo não vale mais.
    fs::write(root.join("mods/outro.txt"), "x").unwrap();
    PackTransaction::new(root.clone())
        .commit(&cli, &warden_core::CancellationToken::new())
        .await
        .unwrap();
    check(&state, pack, CheckPass::Quick, None).await.unwrap();
    let last = last_report(&state, pack).unwrap().unwrap();
    assert_eq!(last.pass, CheckPass::Quick);
    assert!(!rules(&last).contains(&"E_MISSING_DEP"), "{last:#?}");
}

/// app-diag-3: "Verificar agora" sem os jars da instância (pasta limpa) também não faz sumir o que
/// a completa achou, nem na resposta. Outro Java no teste, sim: o que ela achou pode não valer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verificar_agora_sem_os_jars_mantem_o_que_a_completa_achou() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let _modrinth = mezz_modrinth_with_names(&mut state, true).await;
    let (pack, _root) = jei_without_library(&state, dir.path(), &cli).await;
    let complete = check(&state, pack, CheckPass::Complete, None)
        .await
        .unwrap();
    fs::remove_dir_all(InstanceDirs::for_pack(&state.paths, pack).game_dir).unwrap();

    let shown = run_check(&state, pack).await.unwrap();
    assert_eq!(shown.pass, CheckPass::Complete, "{shown:#?}");
    let ids = |report: &DiagnosticsReport| -> Vec<String> {
        report
            .findings
            .iter()
            .map(|entry| entry.id.clone())
            .collect()
    };
    assert_eq!(ids(&shown), ids(&complete));
    assert_eq!(last_report(&state, pack).unwrap(), Some(shown));

    let java = fake_java(&state, 25);
    activate_profile(&state, pack, "Java 25", |fields| fields.java = Some(java));
    let shown = run_check(&state, pack).await.unwrap();
    assert_eq!(shown.pass, CheckPass::Quick, "{shown:#?}");
    assert_eq!(last_report(&state, pack).unwrap(), Some(shown));
}

/// app-diag-3: as configs são conferidas nas duas passagens, e uma editada à mão não muda o resumo
/// do pack: valem os achados da última.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn config_corrigida_sai_do_relatorio_completo_na_rapida() {
    let Some((dir, state, cli)) = setup() else {
        return;
    };
    let jar = meu_mod_jar();
    let bad = b"#Range: 1 ~ 512\nmaxChunks = 900\n";
    let files: [(&str, &[u8]); 2] = [("mods/meu-mod.jar", &jar), ("config/a.toml", bad)];
    let (pack, root) = fabric_pack(&state, dir.path(), &cli, &files).await;
    check(&state, pack, CheckPass::Complete, None)
        .await
        .unwrap();
    let last = last_report(&state, pack).unwrap().unwrap();
    assert!(rules(&last).contains(&"W_CONFIG_RANGE"), "{last:#?}");

    fs::write(
        root.join("config/a.toml"),
        "#Range: 1 ~ 512\nmaxChunks = 64\n",
    )
    .unwrap();
    check(&state, pack, CheckPass::Quick, None).await.unwrap();
    let last = last_report(&state, pack).unwrap().unwrap();
    assert_complete(&last);
    assert!(!rules(&last).contains(&"W_CONFIG_RANGE"), "{last:#?}");
}

/// app-diag-3: a soma do relatório completo com a passagem rápida. O mais grave de cada achado
/// vale; o achado já conhecido não se repete, mesmo com o identificador da versão anterior; e a
/// falta sem confirmação, que os jars já esclareceram, não volta.
#[test]
fn soma_da_rapida_ao_relatorio_completo() {
    let item = |path: &str| ItemRef::Metafile { path: path.into() };
    let report = |pass, findings: Vec<super::report::ReportFinding>| DiagnosticsReport {
        pass,
        checked_at_ms: u64::from(pass == CheckPass::Quick),
        item_count: 1,
        checked_mods: true,
        findings,
        pack_hash: Some("sha256:x".into()),
        stale: false,
    };
    let mut old = entry_of(&missing("b"));
    old.id = "E_MISSING_DEP|mods/a.pw.toml".into();
    let version = finding("E_MCVERSION", &[item("mods/a.pw.toml")]);
    let severe = Finding::new(
        version.rule().clone(),
        Severity::Error,
        version.title_key(),
        version.primary_evidence().clone(),
    )
    .with_item(item("mods/a.pw.toml"));
    let unconfirmed = Finding::new(
        missing("d").rule().clone(),
        Severity::Warning,
        warden_diagnostics::pretest::UNCONFIRMED_DEP_TITLE,
        version.primary_evidence().clone(),
    )
    .with_item(item("mods/c.pw.toml"));
    let jar_only = finding("W_CONFLICTS", &[item("mods/a.pw.toml")]);
    let complete = report(
        CheckPass::Complete,
        vec![old, entry_of(&version), entry_of(&jar_only)],
    );
    let quick = report(
        CheckPass::Quick,
        [&missing("b"), &severe, &missing("c"), &unconfirmed]
            .map(entry_of)
            .into(),
    );
    let sum = with_quick(complete, &quick);
    assert_eq!((sum.pass, sum.checked_at_ms), (CheckPass::Complete, 1));
    let found: Vec<(&str, Severity)> = sum
        .findings
        .iter()
        .map(|entry| (entry.id.as_str(), entry.finding.severity()))
        .collect();
    assert_eq!(
        found,
        [
            ("E_MISSING_DEP|mod:b|mods/a.pw.toml", Severity::Error),
            ("E_MCVERSION|mods/a.pw.toml", Severity::Error),
            ("E_MISSING_DEP|mod:c|mods/a.pw.toml", Severity::Error),
            ("W_CONFLICTS|mods/a.pw.toml", Severity::Warning),
        ]
    );
}

/// O mesmo que `diagnostics_ignore` grava, sem a janela do app.
fn ignore(state: &AppState, pack: PackId, root: &Path, id: &str, ignored: bool) {
    let report = load_report(state.paths.data_dir(), pack);
    let entry = ignored_entry(report.as_ref(), id);
    assert!(write_ignored(root, &entry, ignored).unwrap());
}

/// pa-20: ignorar "pode estar faltando" (aviso) não esconde "está faltando" (erro): quando a falta
/// se confirma, o erro aparece, barra o teste e tira pontos, até a pessoa ignorar o próprio erro.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn aviso_ignorado_que_vira_erro_volta_a_aparecer_e_a_barrar_o_teste() {
    let Some((dir, mut state, cli)) = setup() else {
        return;
    };
    let _modrinth = mezz_modrinth_with_names(&mut state, true).await;
    let jei = modrinth_metafile("Just Enough Items", "mrJei0001", "vJei00001");
    let jar = meu_mod_jar();
    // Um jar do computador que pode ser a biblioteca: a falta não se confirma.
    let maybe = "mods/mezzconfig-1.21.1-4.2.jar";
    let files: [(&str, &[u8]); 2] = [("mods/jei.pw.toml", jei.as_bytes()), (maybe, &jar)];
    let (pack, root) = fabric_pack(&state, dir.path(), &cli, &files).await;
    let missing = |report: &DiagnosticsReport| {
        let mut found = report
            .findings
            .iter()
            .filter(|entry| entry.finding.rule().as_str() == "E_MISSING_DEP");
        let entry = found.next().expect("falta a biblioteca").clone();
        assert!(found.next().is_none(), "{report:#?}");
        (entry.id, entry.finding.severity(), entry.ignored)
    };
    let score = || {
        let health = crate::commands::health::refresh(&state, pack).unwrap();
        health.expect("há relatório").score
    };

    let report = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    let (id, severity, _) = missing(&report);
    assert_eq!(severity, Severity::Warning);
    let before = score();
    ignore(&state, pack, &root, &id, true);
    let shown = last_report(&state, pack).unwrap().unwrap();
    assert_eq!(missing(&shown), (id.clone(), Severity::Warning, true));
    let warning_ignored = score();
    assert!(warning_ignored > before);

    // Sem o jar, a loja confirma a falta: o mesmo achado, agora erro.
    fs::remove_file(root.join(maybe)).unwrap();
    PackTransaction::new(root.clone())
        .commit(&cli, &warden_core::CancellationToken::new())
        .await
        .unwrap();
    let report = check(&state, pack, CheckPass::Quick, None).await.unwrap();
    assert_eq!(missing(&report), (id.clone(), Severity::Error, false));
    assert_eq!(report.blocking_errors(), 1);
    let with_error = score();
    assert!(with_error < before, "{with_error} < {before}");

    // O erro continua podendo ser ignorado, e desfazer volta a contar tudo.
    ignore(&state, pack, &root, &id, true);
    let shown = last_report(&state, pack).unwrap().unwrap();
    assert_eq!(missing(&shown), (id.clone(), Severity::Error, true));
    assert_eq!(shown.blocking_errors(), 0);
    ignore(&state, pack, &root, &id, false);
    let shown = last_report(&state, pack).unwrap().unwrap();
    assert_eq!(missing(&shown), (id, Severity::Error, false));
    assert!(read_ignored(&root).is_empty());
}

/// pa-20: o que "Ignorar" grava. Só a regra que pode virar erro, e enquanto não é erro, leva a
/// marca "só aviso"; o id puro, de uma versão anterior, vale para tudo; desfazer tira as duas
/// formas.
#[test]
fn ignorar_grava_so_aviso_quando_o_achado_pode_virar_erro() {
    let item = ItemRef::Metafile {
        path: "mods/a.pw.toml".into(),
    };
    let warning = entry_of(&finding("E_MCVERSION", &[item]));
    let error = entry_of(&missing("b"));
    let side = entry_of(&finding("W_SIDE", &[]));
    let (id, marked) = (warning.id.as_str(), "E_MCVERSION|mods/a.pw.toml|~aviso");
    let report = DiagnosticsReport {
        pass: CheckPass::Quick,
        checked_at_ms: 0,
        item_count: 1,
        checked_mods: true,
        findings: vec![warning.clone(), error.clone(), side.clone()],
        pack_hash: None,
        stale: false,
    };
    assert_eq!(ignored_entry(Some(&report), id), marked);
    for id in [&error.id, &side.id, "H_NO_NEW_VERSION|mods/a.pw.toml"] {
        assert_eq!(ignored_entry(Some(&report), id), id);
    }
    assert_eq!(ignored_entry(None, id), id);

    let severe = with_severity(&warning, Severity::Error);
    let ignored = |list: &str| {
        let mut findings = [warning.clone(), severe.clone()];
        apply_ignored(&mut findings, &[list.to_owned()].into());
        findings.map(|entry| entry.ignored)
    };
    assert_eq!(ignored(marked), [true, false]);
    assert_eq!(ignored(id), [true, true]);

    let list = |text: &str| Vec::from_iter(parse_ignored(text).unwrap());
    let only_warning = with_ignored("", marked, true).unwrap();
    assert_eq!(list(&only_warning), [marked]);
    // Ignorado também o erro, o id puro basta; e o que já valia para tudo não encolhe.
    let everything = with_ignored(&only_warning, id, true).unwrap();
    assert_eq!(list(&everything), [id]);
    assert_eq!(with_ignored(&everything, marked, true).unwrap(), everything);
    for (text, entry) in [
        (&only_warning, id),
        (&only_warning, marked),
        (&everything, id),
        (&everything, marked),
    ] {
        assert!(list(&with_ignored(text, entry, false).unwrap()).is_empty());
    }
}

/// O mesmo achado com outra gravidade.
fn with_severity(
    entry: &super::report::ReportFinding,
    severity: Severity,
) -> super::report::ReportFinding {
    let finding = Finding::new(
        entry.finding.rule().clone(),
        severity,
        entry.finding.title_key(),
        entry.finding.primary_evidence().clone(),
    );
    super::report::ReportFinding {
        finding,
        ..entry.clone()
    }
}

/// Um jar do NeoForge cujo mod vem num jar embutido, como o do Sinytra Connector publicado.
fn neoforge_jar_with_nested_mod(mod_id: &str) -> Vec<u8> {
    let zip_of = |entries: &[(&str, &[u8])]| {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut bytes);
        for (name, content) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
        bytes.into_inner()
    };
    let toml = format!(
        "modLoader = \"javafml\"\nloaderVersion = \"[1,)\"\nlicense = \"MIT\"\n\n\
         [[mods]]\nmodId = \"{mod_id}\"\nversion = \"1.0.0\"\n"
    );
    let inner = zip_of(&[("META-INF/neoforge.mods.toml", toml.as_bytes())]);
    let list = serde_json::json!({"jars": [{
        "identifier": {"group": "exemplo", "artifact": mod_id},
        "version": {"range": "[1,)", "artifactVersion": "1.0.0"},
        "path": "META-INF/jarjar/mod.jar"
    }]})
    .to_string();
    zip_of(&[
        ("META-INF/jarjar/metadata.json", list.as_bytes()),
        ("META-INF/jarjar/mod.jar", &inner),
    ])
}

fn sha256(bytes: &[u8]) -> String {
    warden_packwiz::hash::hash_bytes(warden_packwiz::hash::HashFormat::Sha256, bytes)
}

/// Um pack NeoForge 1.21.1 com os arquivos dados, sem o packwiz.
fn neoforge_pack(state: &AppState, dir: &Path, files: &[(&str, &[u8])]) -> PackId {
    let root = dir.join("pack");
    fs::create_dir_all(&root).unwrap();
    let mut index = warden_packwiz::PackIndex::default();
    for (path, bytes) in files {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, bytes).unwrap();
        index.files.push(warden_packwiz::IndexEntry {
            file: (*path).to_owned(),
            hash: sha256(bytes),
            hash_format: String::new(),
            alias: String::new(),
            metafile: path.ends_with(".pw.toml"),
            preserve: false,
        });
    }
    let mut manifest = warden_packwiz::PackManifest::new("Vale D03", "1.21.1");
    manifest
        .versions
        .get_or_insert_with(BTreeMap::new)
        .insert("neoforge".into(), "21.1.200".into());
    let index_text = index.to_toml_string();
    manifest.index.hash = sha256(index_text.as_bytes());
    fs::write(root.join("index.toml"), index_text).unwrap();
    fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
    let record = PackRecord {
        id: PackId::new(),
        name: "Vale D03".into(),
        path: root,
        last_test: None,
        extra: BTreeMap::new(),
    };
    let id = record.id;
    state.packs.insert(record).unwrap();
    id
}

/// O `mod_id` de cada "Adicionar dependência" do "Por que travou" de uma sessão que terminou com
/// o log dado, com os jars dos mods também na instância do teste.
async fn added_after_crash(
    state: &AppState,
    pack: PackId,
    jars: &[(&str, &[u8])],
    output: &str,
) -> Vec<String> {
    let dirs = warden_instance::InstanceDirs::for_pack(&state.paths, pack);
    for (path, bytes) in jars {
        let file = dirs.game_dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    let started = std::time::SystemTime::now();
    let session = warden_launcher::session::SessionDir::create(
        &dirs.state_dir.join("sessions"),
        started,
    )
    .unwrap();
    fs::write(session.output_log(), output).unwrap();
    let exit = warden_launcher::process::GameExit {
        outcome: warden_launcher::outcome::Outcome::Crashed,
        exit_code: Some(1),
        stop_requested: false,
        duration_ms: 1_000,
        artifacts: warden_launcher::outcome::CrashArtifacts::default(),
    };
    let game = warden_launcher::GameSpec::new("1.21.1", warden_launcher::LoaderSpec::Vanilla)
        .unwrap();
    let record = warden_launcher::session::SessionRecord::from_exit(
        started,
        &exit,
        &game,
        21,
        None,
        &dirs.game_dir,
    );
    session.write_record(&record).unwrap();
    let id = session.path().file_name().unwrap().to_string_lossy().into_owned();
    let diagnosis = super::crash::crash_of_session(state, pack, &id)
        .await
        .unwrap();
    diagnosis
        .findings
        .iter()
        .flat_map(|entry| entry.finding.fixes())
        .filter_map(|fix| match fix {
            SuggestedFix::AddDependency { mod_id, .. } => Some(mod_id.clone()),
            _ => None,
        })
        .collect()
}

/// O log de um NeoForge 1.21.1 que parou porque um mod Fabric, pelo Connector, pede a
/// `fabric_api`.
fn missing_fabric_api_log() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../../crates/warden-diagnostics/tests/corpus/\
         spike-tentativa1-falhou-diferente-dependencia/output.log",
    );
    fs::read_to_string(path).unwrap()
}

/// pa-22: com o Sinytra Connector, a original da Fabric API não serve (o Connector a descarta);
/// depois do travamento, o botão leva à Forgified, como no pré-teste. Sem ele, nada muda.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn por_que_travou_com_o_connector_leva_a_forgified() {
    let connector = neoforge_jar_with_nested_mod("connector");
    let other = neoforge_jar_with_nested_mod("outromod");
    let log = missing_fabric_api_log();

    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let pack = neoforge_pack(&state, dir.path(), &[("mods/connector.jar", &connector)]);
    let jars: [(&str, &[u8]); 1] = [("mods/connector.jar", &connector)];
    let added = added_after_crash(&state, pack, &jars, &log).await;
    assert_eq!(added, ["forgified-fabric-api"], "pelo jar do Connector");

    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let pack = neoforge_pack(&state, dir.path(), &[("mods/outro.jar", &other)]);
    let jars: [(&str, &[u8]); 1] = [("mods/outro.jar", &other)];
    let added = added_after_crash(&state, pack, &jars, &log).await;
    assert_eq!(added, ["fabric_api"], "sem o Connector, a original");
}

/// Sem o jar do Connector na instância, o projeto dele na loja basta (como no pré-teste).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn por_que_travou_reconhece_o_connector_pela_loja() {
    let meta = "name = \"Connector\"\nfilename = \"connector.jar\"\nside = \"both\"\n\n\
                [download]\nurl = \"https://cdn.modrinth.com/data/u58R1TMW/versions/x/connector.jar\"\n\
                hash-format = \"sha512\"\nhash = \"00\"\n\n\
                [update]\n[update.modrinth]\nmod-id = \"u58R1TMW\"\nversion = \"x\"\n";
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let pack = neoforge_pack(
        &state,
        dir.path(),
        &[("mods/connector.pw.toml", meta.as_bytes())],
    );
    let added = added_after_crash(&state, pack, &[], &missing_fabric_api_log()).await;
    assert_eq!(added, ["forgified-fabric-api"]);
}

/// Uma sessão de NeoForge que travou com o log dado.
fn crashed_on_neoforge(
    state: &AppState,
    pack: PackId,
    output: &str,
) -> warden_launcher::session::SessionDir {
    let dirs = warden_instance::InstanceDirs::for_pack(&state.paths, pack);
    let started = std::time::SystemTime::now();
    let session = warden_launcher::session::SessionDir::create(
        &dirs.state_dir.join("sessions"),
        started,
    )
    .unwrap();
    fs::write(session.output_log(), output).unwrap();
    let exit = warden_launcher::process::GameExit {
        outcome: warden_launcher::outcome::Outcome::Crashed,
        exit_code: Some(1),
        stop_requested: false,
        duration_ms: 1_000,
        artifacts: warden_launcher::outcome::CrashArtifacts::default(),
    };
    let loader = warden_launcher::LoaderSpec::NeoForge {
        version: "21.1.93".into(),
    };
    let game = warden_launcher::GameSpec::new("1.21.1", loader).unwrap();
    let record = warden_launcher::session::SessionRecord::from_exit(
        started,
        &exit,
        &game,
        21,
        None,
        &dirs.game_dir,
    );
    session.write_record(&record).unwrap();
    session
}

/// Achado da revisão: o resultado que uma versão anterior gravou no `session.json` leva à Fabric
/// API original. Ao devolver, com o Connector no pack, leva à Forgified; o arquivo não muda.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resultado_gravado_antes_tambem_leva_a_forgified() {
    let meta = "name = \"Connector\"\nfilename = \"connector.jar\"\nside = \"both\"\n\n\
                [download]\nurl = \"https://cdn.modrinth.com/data/u58R1TMW/versions/x/connector.jar\"\n\
                hash-format = \"sha512\"\nhash = \"00\"\n\n\
                [update]\n[update.modrinth]\nmod-id = \"u58R1TMW\"\nversion = \"x\"\n";
    let dir = tempfile::tempdir().unwrap();
    let state = test_state(dir.path());
    let pack = neoforge_pack(
        &state,
        dir.path(),
        &[("mods/connector.pw.toml", meta.as_bytes())],
    );
    let session = crashed_on_neoforge(&state, pack, &missing_fabric_api_log());
    let id = session.path().file_name().unwrap().to_string_lossy().into_owned();
    let now = super::crash::crash_of_session(&state, pack, &id)
        .await
        .unwrap();

    // O que a versão anterior gravava: o mesmo resultado, com a original.
    let old = serde_json::to_string(&now)
        .unwrap()
        .replace("forgified-fabric-api", "fabric_api");
    assert!(old.contains("fabric_api"), "{old}");
    let mut record = session.read_record().unwrap();
    record.extra.insert(
        super::crash::SESSION_FIELD.to_owned(),
        serde_json::from_str(&old).unwrap(),
    );
    session.write_record(&record).unwrap();
    let stored = serde_json::to_string(&session.read_record().unwrap().extra).unwrap();

    let shown = super::crash::crash_of_session(&state, pack, &id)
        .await
        .unwrap();
    assert_eq!(shown, now);
    let after = serde_json::to_string(&session.read_record().unwrap().extra).unwrap();
    assert_eq!(after, stored, "o session.json não é regravado");

    // Sem o Connector no pack, o gravado vale como está.
    let other = tempfile::tempdir().unwrap();
    let state = test_state(other.path());
    let pack = neoforge_pack(&state, other.path(), &[]);
    let session = crashed_on_neoforge(&state, pack, &missing_fabric_api_log());
    let id = session.path().file_name().unwrap().to_string_lossy().into_owned();
    let mut record = session.read_record().unwrap();
    let stored: serde_json::Value = serde_json::from_str(&old).unwrap();
    record
        .extra
        .insert(super::crash::SESSION_FIELD.to_owned(), stored.clone());
    session.write_record(&record).unwrap();
    let shown = super::crash::crash_of_session(&state, pack, &id)
        .await
        .unwrap();
    assert_eq!(serde_json::to_value(&shown).unwrap(), stored);
}
