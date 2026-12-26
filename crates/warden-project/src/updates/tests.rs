//! O pack que muda enquanto as consultas correm (ADR-0078; revisão de 24/12/2026).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use warden_http::{HttpClient, HttpConfig};
use warden_packwiz::{IndexEntry, Loader, ModOption, PackIndex, PackManifest};
use warden_packwiz_cli::RunContext;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::create::{CreatePack, create};
use crate::registry::Registry;

const MOD: &str = "mods/alfa.pw.toml";
const OTHER: &str = "mods/beta.pw.toml";

/// O packwiz real. Sem ele o teste pula, a não ser onde ele é obrigatório (CI).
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
        return Some(path);
    }
    assert_ne!(
        std::env::var_os("WARDEN_REQUIRE_EXTERNALS").as_deref(),
        Some(std::ffi::OsStr::new("1")),
        "sidecar packwiz ausente"
    );
    None
}

fn metafile(name: &str, version: &str) -> Metafile {
    Metafile::modrinth(
        &ModrinthFile {
            title: name.to_owned(),
            project_id: name.to_uppercase(),
            version_id: version.to_owned(),
            filename: format!("{name}-{version}.jar"),
            url: format!("https://cdn.modrinth.com/data/{name}/{version}.jar"),
            hash_format: HashFormat::Sha512,
            hash: "ab".repeat(64),
        },
        Side::Both,
    )
}

fn version(name: &str) -> Value {
    json!({
        "id": format!("{name}-new"), "project_id": name.to_uppercase(), "name": "2.0",
        "version_number": "2.0", "version_type": "release", "game_versions": ["1.20.1"],
        "loaders": ["fabric"], "date_published": "2026-03-01T00:00:00Z", "changelog": "",
        "files": [{
            "hashes": { "sha1": "1".repeat(40), "sha512": "cd".repeat(64) },
            "url": format!("https://cdn.modrinth.com/data/{name}/{name}-2.0.jar"),
            "filename": format!("{name}-2.0.jar"), "primary": true, "size": 10
        }],
        "dependencies": []
    })
}

fn available(name: &str, path: &str) -> UpdateItem {
    UpdateItem {
        key: format!("modrinth:{}", name.to_uppercase()),
        path: path.to_owned(),
        name: name.to_owned(),
        source: ItemSource::Modrinth,
        status: UpdateStatus::Available,
        current_id: Some(format!("{name}-old")),
        current: Some("1.0".into()),
        current_published: None,
        new_version: Some(NewVersion {
            id: format!("{name}-new"),
            number: "2.0".into(),
            channel: UpdateChannel::Release,
            published: None,
        }),
        reason: None,
        detail: None,
    }
}

fn save(root: &Path, relative: &str, metafile: &Metafile) {
    let full = root.join(relative);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, metafile.to_toml_string()).unwrap();
}

/// Um pack real, com git, e dois mods na versão antiga.
async fn real_pack(dir: &Path, binary: PathBuf) -> (PathBuf, Packwiz) {
    let registry = Registry::open(dir.join("packs.json")).unwrap();
    let cli = Packwiz::new(binary, dir.join("cache"), dir.join("config.toml"));
    let root = create(
        &CreatePack {
            name: "Pack".into(),
            author: "Autor".into(),
            description: String::new(),
            destination: Some(dir.join("pack")),
            minecraft: "1.20.1".into(),
            loader: Some(warden_catalog::Loader::Fabric),
            loader_version: Some("0.16.14".into()),
        },
        dir,
        &registry,
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap()
    .path;
    save(&root, MOD, &metafile("alfa", "alfa-old"));
    save(&root, OTHER, &metafile("beta", "beta-old"));
    cli.refresh(&root, false, RunContext::new(&CancellationToken::new()))
        .await
        .unwrap();
    (root, cli)
}

/// Atualiza os dois mods; o Modrinth simulado roda `edit` no pack ao atender o pedido das versões.
async fn apply_while(
    root: &Path,
    cli: &Packwiz,
    edit: impl Fn(&Path) + Send + Sync + 'static,
) -> Result<AppliedUpdates> {
    let server = MockServer::start().await;
    let pack = root.to_path_buf();
    Mock::given(method("GET"))
        .and(path("/v2/versions"))
        .respond_with(move |_: &wiremock::Request| {
            edit(&pack);
            ResponseTemplate::new(200).set_body_json(json!([version("alfa"), version("beta")]))
        })
        .expect(1)
        .mount(&server)
        .await;
    let http = HttpClient::new(HttpConfig::for_version("1")).unwrap();
    let modrinth =
        ModrinthClient::with_base_url(http, &format!("{}/v2", server.uri()), None).unwrap();
    let report = ModUpdateReport::new(vec![available("alfa", MOD), available("beta", OTHER)]);
    let select = |name: &str, path: &str| UpdateSelection {
        path: path.to_owned(),
        to_version_id: format!("{name}-new"),
    };
    apply(
        root,
        &report,
        &[select("alfa", MOD), select("beta", OTHER)],
        &UpdateContext {
            modrinth: &modrinth,
            curseforge: None,
            prereleases: false,
        },
        Some("Autor"),
        cli,
        &CancellationToken::new(),
    )
    .await
}

fn change(root: &Path, relative: &str, edit: impl FnOnce(&mut Metafile)) {
    let text = fs::read_to_string(root.join(relative)).unwrap();
    let mut metafile = Metafile::parse(&text).unwrap().value;
    edit(&mut metafile);
    save(root, relative, &metafile);
}

/// proj-atualizar-12: a edição feita durante a consulta era sobrescrita pelo arquivo de antes.
#[tokio::test]
async fn edicao_durante_a_consulta_continua_no_arquivo_atualizado() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (root, cli) = real_pack(temp.path(), binary).await;
    let applied = apply_while(&root, &cli, |root| {
        change(root, MOD, |metafile| {
            metafile.name = "Alfa do dono".into();
            metafile.side = Side::Client;
            metafile.option = Some(ModOption {
                optional: true,
                description: "Extra".into(),
                default: true,
            });
        });
    })
    .await
    .unwrap();
    assert_eq!(applied.updated.len(), 2);
    assert_eq!(applied.updated[0].name, "Alfa do dono");
    assert!(applied.safety_point.is_some());
    let text = fs::read_to_string(root.join(MOD)).unwrap();
    let saved = Metafile::parse(&text).unwrap().value;
    assert_eq!(saved.modrinth_ids(), Some(("ALFA", "alfa-new")));
    assert_eq!(saved.name, "Alfa do dono");
    assert_eq!(saved.side, Side::Client);
    assert!(saved.option.is_some_and(|option| option.optional));
}

type Edit = fn(&Path);

/// O que a operação usou mudou durante a consulta: nada é gravado, nem o ponto de segurança.
#[tokio::test]
async fn mudanca_no_que_a_atualizacao_usou_recusa_sem_gravar() {
    let Some(binary) = binary() else { return };
    let edits: [(&str, Edit); 5] = [
        ("fixado", |root| {
            change(root, MOD, |metafile| metafile.pin = true);
        }),
        ("trocado de versão", |root| {
            save(root, MOD, &metafile("alfa", "alfa-outra"));
        }),
        ("trocado de projeto", |root| {
            save(root, MOD, &metafile("gama", "alfa-old"));
        }),
        ("removido", |root| {
            fs::remove_file(root.join(MOD)).unwrap();
        }),
        ("Minecraft novo", |root| {
            let mut manifest = PackManifest::new("Pack", "1.21.1");
            manifest.set_loader_version(Loader::Fabric, "0.16.14");
            fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
        }),
    ];
    for (what, edit) in edits {
        let temp = tempfile::tempdir().unwrap();
        let (root, cli) = real_pack(temp.path(), binary.clone()).await;
        let error = apply_while(&root, &cli, edit).await.unwrap_err();
        assert_eq!(error.code, Code::PackChangedMeanwhile, "{what}: {error}");
        let other = fs::read_to_string(root.join(OTHER)).unwrap();
        assert_eq!(other, metafile("beta", "beta-old").to_toml_string());
        let points = PackRepo::open(&root).unwrap().safety_points().unwrap();
        assert!(points.is_empty(), "{what}: {points:?}");
    }
}

/// Um pack escrito à mão (sem packwiz nem git): nome, versão instalada e se está fixado.
fn manual_pack(root: &Path, mods: &[(&str, &str, bool)]) {
    let mut manifest = PackManifest::new("Pack", "1.20.1");
    manifest.set_loader_version(Loader::Fabric, "0.16.14");
    fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
    let mut index = PackIndex::default();
    for (name, version, pinned) in mods {
        let path = format!("mods/{name}.pw.toml");
        let mut metafile = metafile(name, version);
        metafile.pin = *pinned;
        save(root, &path, &metafile);
        index.files.push(IndexEntry::new(&path, "00"));
    }
    fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
}

/// O pack mudou durante a verificação: cada item fica com o que vale para ele agora.
#[test]
fn relatorio_e_acertado_com_o_pack_de_agora() {
    let found = |name: &str| available(name, &format!("mods/{name}.pw.toml"));
    let mut pinned_before = found("solto");
    set_status(&mut pinned_before, UpdateStatus::Pinned);
    let report = ModUpdateReport::new(vec![
        found("igual"),
        found("atualizado"),
        found("trocado"),
        found("fixado"),
        pinned_before,
        found("removido"),
    ]);
    let mut updated = found("atualizado");
    set_status(&mut updated, UpdateStatus::UpToDate);
    updated.current_id = Some("atualizado-new".into());
    let previous = ModUpdateReport::new(vec![updated, found("trocado")]);

    let temp = tempfile::tempdir().unwrap();
    manual_pack(
        temp.path(),
        &[
            ("igual", "igual-old", false),
            ("atualizado", "atualizado-new", false),
            ("trocado", "trocado-outra", false),
            ("fixado", "fixado-old", true),
            ("solto", "solto-old", false),
            ("novo", "novo-old", false),
        ],
    );
    let now = read_check(temp.path()).unwrap();
    let checked_at = report.checked_at.clone();
    let result = reconcile(report, &now, Some(&previous));
    let status = |name: &str| {
        let item = result.item(&format!("mods/{name}.pw.toml"));
        item.map(|item| (item.status, item.current_id.clone().unwrap()))
    };
    let is = |status: UpdateStatus, id: &str| Some((status, id.to_owned()));
    assert_eq!(status("igual"), is(UpdateStatus::Available, "igual-old"));
    assert_eq!(
        status("atualizado"),
        is(UpdateStatus::UpToDate, "atualizado-new")
    );
    assert_eq!(
        status("trocado"),
        is(UpdateStatus::NotChecked, "trocado-outra")
    );
    assert_eq!(status("fixado"), is(UpdateStatus::Pinned, "fixado-old"));
    assert_eq!(status("solto"), is(UpdateStatus::NotChecked, "solto-old"));
    assert_eq!(status("novo"), is(UpdateStatus::NotChecked, "novo-old"));
    assert_eq!(status("removido"), None);
    assert_eq!(result.available, 1);
    assert_eq!(result.checked_at, checked_at);
}

/// Uma verificação que terminou durante o Atualizar pode ter achado uma versão mais nova que a
/// gravada: o item não vira "Em dia".
#[test]
fn versao_mais_nova_que_a_gravada_continua_disponivel() {
    let mut newer = available("beta", OTHER);
    newer.new_version.as_mut().unwrap().id = "beta-newest".into();
    let mut report = ModUpdateReport::new(vec![available("alfa", MOD), newer]);
    let done = |name: &str, path: &str| AppliedUpdate {
        path: path.to_owned(),
        name: name.to_owned(),
        from: Some("1.0".into()),
        to: "2.0".into(),
        to_id: format!("{name}-new"),
    };
    report.mark_applied(&[done("alfa", MOD), done("beta", OTHER)]);
    assert_eq!(report.items[0].status, UpdateStatus::UpToDate);
    assert_eq!(report.items[1].status, UpdateStatus::Available);
    assert_eq!(report.items[1].current_id.as_deref(), Some("beta-new"));
    assert_eq!(report.available, 1);
}
