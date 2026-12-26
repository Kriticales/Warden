//! Aceite do serviço de packs com o sidecar real, quando disponível.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use warden_catalog::Loader;
use warden_core::{CancellationToken, PackId, rename_with_retry};
use warden_packwiz_cli::{Packwiz, RunContext};
use warden_project::ProjectErrorCode as Code;
use warden_project::create::{CreatePack, create, project_toml, validate};
use warden_project::hygiene;
use warden_project::open::{import, preview, project_id, relocate};
use warden_project::registry::{PackRecord, PackStatus, Registry};
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo};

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

fn request(
    root: &Path,
    minecraft: &str,
    loader: Option<Loader>,
    version: Option<&str>,
) -> CreatePack {
    CreatePack {
        name: "Pack Teste".into(),
        author: "Autor".into(),
        description: "Descrição".into(),
        destination: Some(root.join("pack")),
        minecraft: minecraft.into(),
        loader,
        loader_version: version.map(str::to_owned),
    }
}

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

#[test]
fn destino_nao_vazio_e_recusado_antes_de_escrever() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("pack");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("original"), b"intacto").unwrap();
    let error = validate(&request(temp.path(), "1.20.1", None, None), temp.path()).unwrap_err();
    assert_eq!(error.code, Code::DestinationNotEmpty);
    assert_eq!(fs::read(path.join("original")).unwrap(), b"intacto");
    assert_eq!(fs::read_dir(&path).unwrap().count(), 1);
}

/// A pasta de um pack da lista foi apagada pelo Explorer: criar outro pack nela é recusado
/// antes de montar qualquer coisa, dizendo de que pack ela é.
#[tokio::test]
async fn caminho_de_um_pack_da_lista_e_recusado_antes_de_escrever() {
    let temp = tempfile::tempdir().unwrap();
    // O packwiz não chega a ser chamado.
    let (registry, cli) = services(temp.path(), PathBuf::from("nao-usado"));
    let mut wanted = request(temp.path(), "1.20.1", None, None);
    let path = temp.path().join("packs/vale");
    wanted.destination = Some(path.clone());
    registry
        .insert(PackRecord {
            id: PackId::new(),
            name: "Vale".into(),
            path: path.clone(),
            last_test: None,
            extra: BTreeMap::new(),
        })
        .unwrap();
    let error = create(
        &wanted,
        temp.path(),
        &registry,
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, Code::AlreadyRegistered, "{error}");
    assert_eq!(error.params["name"], "Vale");
    assert_eq!(error.params["path"], path.display().to_string());
    assert!(!temp.path().join("packs").exists());
    assert_eq!(registry.records().len(), 1);
}

#[tokio::test]
async fn cria_variantes_e_refresh_nao_muda_bytes() {
    let Some(binary) = binary() else { return };
    for (mc, loader, version) in [
        ("1.7.10", Some(Loader::Forge), Some("10.13.4.1614")),
        ("1.12.2", Some(Loader::Forge), Some("14.23.5.2860")),
        ("1.20.1", Some(Loader::Forge), Some("47.4.0")),
        ("1.20.1", Some(Loader::NeoForge), Some("47.1.106")),
        ("1.21.1", Some(Loader::NeoForge), Some("21.1.200")),
        ("1.20.1", Some(Loader::Fabric), Some("0.16.14")),
        ("1.21.11", Some(Loader::Fabric), Some("0.18.4")),
        ("1.20.1", None, None),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let (registry, cli) = services(temp.path(), binary.clone());
        let created = create(
            &request(temp.path(), mc, loader, version),
            temp.path(),
            &registry,
            &cli,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        let manifest = fs::read(created.path.join("pack.toml")).unwrap();
        let index = fs::read(created.path.join("index.toml")).unwrap();
        cli.refresh(
            &created.path,
            false,
            RunContext::new(&CancellationToken::new()),
        )
        .await
        .unwrap();
        assert_eq!(
            fs::read(created.path.join("pack.toml")).unwrap(),
            manifest,
            "{mc} {loader:?}"
        );
        assert_eq!(
            fs::read(created.path.join("index.toml")).unwrap(),
            index,
            "{mc} {loader:?}"
        );
        let mut names: Vec<_> = fs::read_dir(&created.path)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                ".git",
                ".gitattributes",
                ".gitignore",
                ".packwizignore",
                ".warden",
                "CHANGELOG.md",
                "index.toml",
                "pack.toml"
            ]
        );
        let pack = warden_packwiz::read_pack(&created.path).unwrap();
        assert_eq!(pack.pack.value.minecraft_version(), Some(mc));
        assert_eq!(pack.pack.value.loaders().first().map(|(_, v)| *v), version);
        assert_eq!(registry.list().len(), 1);
    }
}

#[tokio::test]
async fn importa_copia_com_outro_id_e_preserva_tabela_futura() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (registry, cli) = services(temp.path(), binary);
    let made = create(
        &request(temp.path(), "1.20.1", None, None),
        temp.path(),
        &registry,
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let copy = temp.path().join("copy");
    copy_dir(&made.path, &copy);
    let original = fs::read_to_string(copy.join(".warden/project.toml")).unwrap();
    fs::write(
        copy.join(".warden/project.toml"),
        format!("{original}\n[future]\nflag = true\n"),
    )
    .unwrap();
    let result = import(&copy, false, &registry).await.unwrap();
    assert!(result.copied_id_replaced);
    assert_ne!(result.id, made.id);
    assert!(
        fs::read_to_string(copy.join(".warden/project.toml"))
            .unwrap()
            .contains("[future]\nflag = true")
    );
    assert_eq!(registry.list().len(), 2);
    assert!(preview(&copy).unwrap().read_only_reason.is_none());
}

#[tokio::test]
async fn head_destacado_abre_para_leitura_sem_alterar_arquivos() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (registry, cli) = services(temp.path(), binary);
    let made = create(
        &request(temp.path(), "1.20.1", None, None),
        temp.path(),
        &registry,
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let copy = temp.path().join("detached");
    copy_dir(&made.path, &copy);
    let repo = git2::Repository::open(&copy).unwrap();
    let commit = repo.head().unwrap().target().unwrap();
    repo.set_head_detached(commit).unwrap();
    let before = fs::read(copy.join(".warden/project.toml")).unwrap();
    let result = import(&copy, true, &registry).await.unwrap();
    assert!(result.read_only_reason.is_some());
    assert!(result.copied_id_replaced);
    assert_eq!(fs::read(copy.join(".warden/project.toml")).unwrap(), before);
    assert_eq!(registry.list().len(), 2);
    assert!(
        registry
            .list()
            .iter()
            .any(|row| row.id == result.id && row.read_only_reason.is_some())
    );
}

/// Pasta de pack mínima, registrada com último teste e uma preferência local. Não usa o packwiz.
fn registered_pack(root: &Path) -> (Registry, PackId, PathBuf) {
    let path = root.join("x");
    fs::create_dir_all(path.join(".warden")).unwrap();
    fs::write(
        path.join("pack.toml"),
        warden_packwiz::PackManifest::new("Vale", "1.20.1").to_toml_string(),
    )
    .unwrap();
    fs::write(
        path.join("index.toml"),
        warden_packwiz::PackIndex::default().to_toml_string(),
    )
    .unwrap();
    let id = PackId::new();
    fs::write(path.join(".warden/project.toml"), project_toml(id)).unwrap();
    let registry = Registry::open(root.join("packs.json")).unwrap();
    registry
        .insert(PackRecord {
            id,
            name: "Vale".into(),
            path: path.clone(),
            last_test: Some("ok".into()),
            extra: BTreeMap::from([("testSettings".to_owned(), serde_json::json!({"mb": 4096}))]),
        })
        .unwrap();
    (registry, id, path)
}

/// O registro em disco tem só o pack `id`, na pasta `path`, com os dados locais de antes.
fn assert_only_record(root: &Path, id: PackId, path: &Path) {
    let records = Registry::open(root.join("packs.json")).unwrap().records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].id, id);
    assert_eq!(records[0].path, path);
    assert_eq!(records[0].last_test.as_deref(), Some("ok"));
    assert_eq!(records[0].extra["testSettings"]["mb"], 4096);
}

// CA-T04-06.
#[tokio::test]
async fn abrir_a_pasta_renomeada_de_um_pack_mantem_o_mesmo_pack() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, old) = registered_pack(temp.path());
    let new = temp.path().join("x2");
    rename_with_retry(&old, &new).unwrap();
    let project = fs::read(new.join(".warden/project.toml")).unwrap();

    let result = import(&new, false, &registry).await.unwrap();

    assert_eq!(result.id, id);
    assert!(!result.copied_id_replaced);
    assert!(result.relocated);
    assert_eq!(fs::read(new.join(".warden/project.toml")).unwrap(), project);
    assert_only_record(temp.path(), id, &new);
}

// CA-T04-06.
#[tokio::test]
async fn abrir_so_para_leitura_a_pasta_movida_mantem_o_mesmo_pack() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, old) = registered_pack(temp.path());
    let repo = PackRepo::init(
        &old,
        InitialPoint::Imported,
        &Identity::for_pack("Vale", None),
        Moment::now_utc(),
    )
    .unwrap();
    drop(repo);
    let repo = git2::Repository::open(&old).unwrap();
    let commit = repo.head().unwrap().target().unwrap();
    repo.set_head_detached(commit).unwrap();
    drop(repo);
    let new = temp.path().join("x2");
    rename_with_retry(&old, &new).unwrap();

    let result = import(&new, false, &registry).await.unwrap();

    assert!(result.read_only_reason.is_some());
    assert_eq!(result.id, id);
    assert!(!result.copied_id_replaced);
    assert!(result.relocated);
    assert_only_record(temp.path(), id, &new);
}

// CA-T04-03.
#[tokio::test]
async fn copia_com_o_original_presente_ganha_outro_id_e_nao_mexe_no_registro_dele() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, original) = registered_pack(temp.path());
    let copy = temp.path().join("copia");
    copy_dir(&original, &copy);

    assert_copy(&registry, id, &original, &copy).await;
}

// CA-T04-06: mover a pasta às vezes deixa a antiga para trás, vazia.
#[tokio::test]
async fn pasta_antiga_vazia_nao_faz_o_pack_movido_virar_copia() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, old) = registered_pack(temp.path());
    let new = temp.path().join("x2");
    fs::rename(&old, &new).unwrap();
    fs::create_dir(&old).unwrap();

    let result = import(&new, false, &registry).await.unwrap();

    assert_eq!(result.id, id);
    assert!(!result.copied_id_replaced);
    assert!(result.relocated);
    assert_only_record(temp.path(), id, &new);
    assert!(old.is_dir(), "a pasta antiga não é apagada");
}

// CA-T04-06: sem `pack.toml` nem identificador, o que sobrou na pasta antiga não é um pack.
#[tokio::test]
async fn pasta_antiga_so_com_project_toml_sem_id_nao_faz_o_pack_movido_virar_copia() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, old) = registered_pack(temp.path());
    let new = temp.path().join("x2");
    rename_with_retry(&old, &new).unwrap();
    let left_behind = "[preserve]\nfiles = []\n";
    fs::create_dir_all(old.join(".warden")).unwrap();
    fs::write(old.join(".warden/project.toml"), left_behind).unwrap();

    let result = import(&new, false, &registry).await.unwrap();

    assert_eq!(result.id, id);
    assert!(!result.copied_id_replaced);
    assert!(result.relocated);
    assert_only_record(temp.path(), id, &new);
    assert_eq!(
        fs::read_to_string(old.join(".warden/project.toml")).unwrap(),
        left_behind
    );
}

// CA-T04-06: a pasta antiga passou a ser de outro pack.
#[tokio::test]
async fn pasta_antiga_com_outro_pack_nao_faz_o_pack_movido_virar_copia() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, old) = registered_pack(temp.path());
    let new = temp.path().join("x2");
    fs::rename(&old, &new).unwrap();
    copy_dir(&new, &old);
    let other = project_toml(PackId::new());
    fs::write(old.join(".warden/project.toml"), &other).unwrap();

    let result = import(&new, false, &registry).await.unwrap();

    assert_eq!(result.id, id);
    assert!(!result.copied_id_replaced);
    assert!(result.relocated);
    assert_only_record(temp.path(), id, &new);
    assert_eq!(
        fs::read_to_string(old.join(".warden/project.toml")).unwrap(),
        other
    );
}

// CA-T04-03: um pack aberto só para leitura entra na lista sem ganhar `project.toml`.
#[tokio::test]
async fn copia_de_original_sem_project_toml_continua_copia() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, original) = registered_pack(temp.path());
    let copy = temp.path().join("copia");
    copy_dir(&original, &copy);
    fs::remove_dir_all(original.join(".warden")).unwrap();

    assert_copy(&registry, id, &original, &copy).await;
}

// CA-T04-03: na dúvida sobre a pasta registrada, a aberta é a cópia.
#[tokio::test]
async fn copia_de_original_com_project_toml_ilegivel_continua_copia() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, original) = registered_pack(temp.path());
    let copy = temp.path().join("copia");
    copy_dir(&original, &copy);
    fs::write(original.join(".warden/project.toml"), "id = ").unwrap();

    assert_copy(&registry, id, &original, &copy).await;
}

/// Abrir `copy` dá um identificador novo e deixa o registro do original como estava.
async fn assert_copy(registry: &Registry, id: PackId, original: &Path, copy: &Path) {
    let result = import(copy, false, registry).await.unwrap();
    assert!(result.copied_id_replaced);
    assert!(!result.relocated);
    assert_ne!(result.id, id);
    assert_eq!(registry.records().len(), 2);
    assert_eq!(registry.get(id).unwrap().path, original);
    assert_eq!(registry.get(result.id).unwrap().last_test, None);
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for item in fs::read_dir(from).unwrap() {
        let item = item.unwrap();
        let target = to.join(item.file_name());
        if item.file_type().unwrap().is_dir() {
            copy_dir(&item.path(), &target);
        } else {
            fs::copy(item.path(), target).unwrap();
        }
    }
}

#[tokio::test]
async fn agora_nao_preserva_manifesto_e_indice_e_cria_historico() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (registry, cli) = services(temp.path(), binary);
    let external = temp.path().join("external");
    fs::create_dir(&external).unwrap();
    let mut manifest = warden_packwiz::PackManifest::new("Externo", "1.20.1");
    manifest.version = "2.0.0".into();
    fs::write(external.join("pack.toml"), manifest.to_toml_string()).unwrap();
    fs::write(
        external.join("index.toml"),
        warden_packwiz::PackIndex::default().to_toml_string(),
    )
    .unwrap();
    cli.refresh(&external, false, RunContext::new(&CancellationToken::new()))
        .await
        .unwrap();
    let before_pack = fs::read(external.join("pack.toml")).unwrap();
    let before_index = fs::read(external.join("index.toml")).unwrap();
    let imported = import(&external, false, &registry).await.unwrap();
    assert_eq!(fs::read(external.join("pack.toml")).unwrap(), before_pack);
    assert_eq!(fs::read(external.join("index.toml")).unwrap(), before_index);
    assert!(external.join(".git").is_dir());
    assert!(external.join(".warden/project.toml").is_file());
    assert!(
        warden_versioning::PackRepo::open(&external)
            .unwrap()
            .head_id()
            .unwrap()
            .is_some()
    );
    assert_eq!(imported.required_ignore_added.len(), 4);
    assert_eq!(
        fs::read_dir(&external)
            .unwrap()
            .filter_map(Result::ok)
            .count(),
        5
    );
}

#[test]
fn quilt_e_recusado_sem_tocar_na_pasta() {
    let temp = tempfile::tempdir().unwrap();
    let mut pack = warden_packwiz::PackManifest::new("Quilt", "1.20.1");
    pack.versions
        .as_mut()
        .unwrap()
        .insert("quilt".into(), "1.0.0".into());
    fs::write(temp.path().join("pack.toml"), pack.to_toml_string()).unwrap();
    fs::write(
        temp.path().join("index.toml"),
        warden_packwiz::PackIndex::default().to_toml_string(),
    )
    .unwrap();
    let before = fs::read_dir(temp.path()).unwrap().count();
    assert_eq!(
        preview(temp.path()).unwrap_err().code,
        Code::UnsupportedLoader
    );
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), before);
    assert!(!temp.path().join(".warden").exists());
}

#[tokio::test]
async fn higiene_apaga_itens_indexados_e_refresh_nao_os_reintroduz() {
    let Some(binary) = binary() else { return };
    let temp = tempfile::tempdir().unwrap();
    let (registry, cli) = services(temp.path(), binary);
    let made = create(
        &request(temp.path(), "1.20.1", None, None),
        temp.path(),
        &registry,
        &cli,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    fs::write(
        made.path.join(".packwizignore"),
        "/.warden/\n/CHANGELOG.md\n/README.md\n*.warden-tmp\n",
    )
    .unwrap();
    fs::create_dir(made.path.join("config")).unwrap();
    for path in [
        "config/x.toml.bak",
        "packwiz-installer-bootstrap.jar",
        ".packwiz.toml",
    ] {
        fs::write(made.path.join(path), b"lixo").unwrap();
    }
    cli.refresh(
        &made.path,
        false,
        RunContext::new(&CancellationToken::new()),
    )
    .await
    .unwrap();
    let found = hygiene::scan(&made.path).unwrap();
    for path in [
        "config/x.toml.bak",
        "packwiz-installer-bootstrap.jar",
        ".packwiz.toml",
    ] {
        assert!(
            found.iter().any(|item| item.path == path && item.in_index),
            "{path}"
        );
    }
    let selected = [
        "config/x.toml.bak",
        "packwiz-installer-bootstrap.jar",
        ".packwiz.toml",
    ]
    .map(str::to_owned);
    // Lixeira simulada: o teste não toca na do sistema.
    let trash = temp.path().join("lixeira");
    fs::create_dir(&trash).unwrap();
    let deleted = hygiene::fix_with(
        &made.path,
        &selected,
        "Autor",
        &cli,
        &CancellationToken::new(),
        move |path| {
            rename_with_retry(path, &trash.join(path.file_name().unwrap()))
                .map_err(|e| e.to_string())
        },
    )
    .await
    .unwrap();
    assert_eq!(deleted.len(), 3);
    cli.refresh(
        &made.path,
        false,
        RunContext::new(&CancellationToken::new()),
    )
    .await
    .unwrap();
    let index = warden_packwiz::read_pack(&made.path)
        .unwrap()
        .index
        .unwrap()
        .value;
    for path in selected {
        assert!(!made.path.join(&path).exists());
        assert!(!index.files.iter().any(|item| item.file == path));
    }
    assert!(
        !warden_versioning::PackRepo::open(&made.path)
            .unwrap()
            .safety_points()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn cinquenta_packs_listam_rapido_e_relocate_preserva_registro() {
    let temp = tempfile::tempdir().unwrap();
    let registry = Registry::open(temp.path().join("packs.json")).unwrap();
    let mut first = None;
    for n in 0..50 {
        let path = temp.path().join(format!("pack{n}"));
        fs::create_dir(&path).unwrap();
        fs::write(
            path.join("pack.toml"),
            warden_packwiz::PackManifest::new(&format!("Pack {n}"), "1.20.1").to_toml_string(),
        )
        .unwrap();
        fs::write(
            path.join("index.toml"),
            warden_packwiz::PackIndex::default().to_toml_string(),
        )
        .unwrap();
        let id = warden_core::PackId::new();
        if first.is_none() {
            first = Some((id, path.clone()));
        }
        registry
            .insert(PackRecord {
                id,
                name: format!("Pack {n}"),
                path,
                last_test: None,
                extra: std::collections::BTreeMap::default(),
            })
            .unwrap();
    }
    let start = std::time::Instant::now();
    let list = registry.list();
    assert_eq!(list.len(), 50);
    assert!(list.iter().all(|row| row.modified_at_ms.is_some()));
    assert!(
        start.elapsed() < std::time::Duration::from_secs(1),
        "50 packs em {:?}",
        start.elapsed()
    );
    let (id, old) = first.unwrap();
    let new = temp.path().join("movido");
    fs::rename(&old, &new).unwrap();
    assert!(matches!(
        registry
            .list()
            .into_iter()
            .find(|row| row.id == id)
            .unwrap()
            .status,
        PackStatus::FolderMissing
    ));
    registry.relocate(id, new.clone()).unwrap();
    assert!(matches!(
        registry
            .list()
            .into_iter()
            .find(|row| row.id == id)
            .unwrap()
            .status,
        PackStatus::Ready
    ));
    let before = fs::read(new.join("pack.toml")).unwrap();
    registry.forget(id).unwrap();
    assert_eq!(fs::read(new.join("pack.toml")).unwrap(), before);
}

/// Um pack de fora, ainda sem `.warden/`, com estes arquivos de ignorar.
fn external_pack(root: &Path, packwizignore: &[u8], gitignore: &[u8]) -> (Registry, PathBuf) {
    let path = root.join("externo");
    fs::create_dir_all(&path).unwrap();
    fs::write(
        path.join("pack.toml"),
        warden_packwiz::PackManifest::new("Externo", "1.20.1").to_toml_string(),
    )
    .unwrap();
    fs::write(
        path.join("index.toml"),
        warden_packwiz::PackIndex::default().to_toml_string(),
    )
    .unwrap();
    fs::write(path.join(".packwizignore"), packwizignore).unwrap();
    fs::write(path.join(".gitignore"), gitignore).unwrap();
    (Registry::open(root.join("packs.json")).unwrap(), path)
}

#[tokio::test]
async fn importar_com_arquivos_de_ignorar_fora_de_utf8_mantem_os_bytes_deles() {
    const PACKWIZIGNORE: &[u8] = b"# configura\xe7\xf5es\r\n/.warden/\r\n/notas/";
    const GITIGNORE: &[u8] = b"# c\xf3pias\n/copias/\n";
    for add_controls in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let (registry, path) = external_pack(temp.path(), PACKWIZIGNORE, GITIGNORE);
        let imported = import(&path, add_controls, &registry).await.unwrap();
        assert_eq!(
            imported.required_ignore_added,
            ["/CHANGELOG.md", "/README.md", "*.warden-tmp"]
        );
        let ignore = fs::read(path.join(".packwizignore")).unwrap();
        let added = ignore.strip_prefix(PACKWIZIGNORE).unwrap();
        let added = std::str::from_utf8(added).unwrap();
        assert!(added.starts_with("\r\n"), "{added:?}");
        assert!(added.contains("\r\n/README.md\r\n"), "{added:?}");
        assert_eq!(added.contains("\r\n/saves/\r\n"), add_controls);
        assert!(!added.contains("/.warden/"), "{added:?}");
        let git = fs::read(path.join(".gitignore")).unwrap();
        let added = git.strip_prefix(GITIGNORE).unwrap();
        let added = std::str::from_utf8(added).unwrap();
        assert_eq!(added.contains("/saves/\n"), add_controls, "{added:?}");
        assert_eq!(added.is_empty(), !add_controls);
    }
}

#[tokio::test]
async fn gitignore_em_utf16_nao_impede_importar_e_fica_como_esta() {
    const GITIGNORE: &[u8] = b"\xff\xfe/\0a\0";
    let temp = tempfile::tempdir().unwrap();
    let (registry, path) = external_pack(temp.path(), b"/notas/\n", GITIGNORE);
    let inspection = preview(&path).unwrap();
    let proposed: Vec<&str> = inspection
        .control_diffs
        .iter()
        .map(|diff| diff.path.as_str())
        .collect();
    assert_eq!(proposed, [".gitattributes", ".packwizignore"]);
    import(&path, true, &registry).await.unwrap();
    assert_eq!(fs::read(path.join(".gitignore")).unwrap(), GITIGNORE);
}

#[test]
fn packwizignore_em_utf16_diz_o_arquivo_e_a_codificacao() {
    let temp = tempfile::tempdir().unwrap();
    let (_registry, path) = external_pack(temp.path(), b"\xff\xfe/\0a\0", b"");
    let error = preview(&path).unwrap_err();
    assert_eq!(error.code, Code::InvalidPack);
    assert!(error.detail.contains(".packwizignore"), "{}", error.detail);
    assert!(error.detail.contains("UTF-16"), "{}", error.detail);
}

// SPEC T04, passo 4: o `project.toml` que existe sem um identificador válido é completado.
#[tokio::test]
async fn importar_completa_o_project_toml_sem_identificador() {
    for original in [
        "# meu\nschemaVersion = 1\n\n[diagnostics]\nignored = [\"H1\"]\n",
        "# meu\nschemaVersion = 1\nid = \"lixo\"\n\n[diagnostics]\nignored = [\"H1\"]\n",
        "[diagnostics]\nignored = [\"H1\"]\n",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let (registry, path) = external_pack(temp.path(), b"", b"");
        fs::create_dir(path.join(".warden")).unwrap();
        let project = path.join(".warden/project.toml");
        fs::write(&project, original).unwrap();

        let result = import(&path, false, &registry).await.unwrap();

        let text = fs::read_to_string(&project).unwrap();
        assert_eq!(project_id(&path).unwrap(), Some(result.id), "{text}");
        assert!(
            text.ends_with("[diagnostics]\nignored = [\"H1\"]\n"),
            "{text}"
        );
        assert_eq!(text.contains("# meu\n"), original.contains("# meu\n"));
    }
}

#[tokio::test]
async fn importar_nao_sobrescreve_project_toml_ilegivel() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, path) = external_pack(temp.path(), b"", b"");
    fs::create_dir(path.join(".warden")).unwrap();
    fs::write(path.join(".warden/project.toml"), "id = ").unwrap();
    import(&path, false, &registry).await.unwrap();
    assert_eq!(
        fs::read_to_string(path.join(".warden/project.toml")).unwrap(),
        "id = "
    );
}

/// Cria o git da pasta e o deixa fora de uma branch: o Warden só abre para leitura.
fn detach(path: &Path) {
    PackRepo::init(
        path,
        InitialPoint::Imported,
        &Identity::for_pack("Vale", None),
        Moment::now_utc(),
    )
    .unwrap();
    let repo = git2::Repository::open(path).unwrap();
    let commit = repo.head().unwrap().target().unwrap();
    repo.set_head_detached(commit).unwrap();
}

/// Volta para a branch: o git deixa escrever de novo.
fn reattach(path: &Path) {
    let repo = git2::Repository::open(path).unwrap();
    let branch = repo.branches(Some(git2::BranchType::Local)).unwrap();
    let (branch, _) = branch.into_iter().next().unwrap().unwrap();
    repo.set_head(branch.get().name().unwrap()).unwrap();
}

/// Um pack de fora aberto só para leitura, já testado, com a pasta movida para `movido`.
async fn moved_read_only_pack(root: &Path) -> (Registry, PackId, PathBuf) {
    let (registry, path) = external_pack(root, b"", b"");
    detach(&path);
    let result = import(&path, false, &registry).await.unwrap();
    assert!(result.read_only_reason.is_some());
    assert!(!path.join(".warden").exists());
    registry.set_last_test(result.id, Some("ok")).unwrap();
    let moved = root.join("movido");
    rename_with_retry(&path, &moved).unwrap();
    (registry, result.id, moved)
}

fn assert_other_pack(error: &warden_project::Error) {
    assert_eq!(error.code, Code::InvalidPack);
    assert_eq!(error.params["reason"], "otherPack");
}

// CA-T02-02.
#[tokio::test]
async fn localizar_aceita_o_pack_aberto_so_para_leitura_e_grava_o_identificador() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, moved) = moved_read_only_pack(temp.path()).await;

    // Ainda só para leitura: localiza, sem escrever na pasta.
    relocate(&registry, id, &moved).await.unwrap();
    let record = registry.get(id).unwrap();
    assert_eq!(record.path, moved);
    assert_eq!(record.last_test.as_deref(), Some("ok"));
    assert!(!moved.join(".warden").exists());

    // Com o git de volta ao normal, a próxima vez deixa o identificador na pasta.
    reattach(&moved);
    let again = temp.path().join("de-novo");
    rename_with_retry(&moved, &again).unwrap();
    relocate(&registry, id, &again).await.unwrap();
    assert_eq!(registry.get(id).unwrap().path, again);
    assert_eq!(project_id(&again).unwrap(), Some(id));
}

#[tokio::test]
async fn localizar_completa_o_project_toml_que_so_tem_outras_tabelas() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, moved) = moved_read_only_pack(temp.path()).await;
    reattach(&moved);
    fs::create_dir(moved.join(".warden")).unwrap();
    let project = moved.join(".warden/project.toml");
    fs::write(&project, "[diagnostics]\nignored = [\"H1\"]\n").unwrap();

    relocate(&registry, id, &moved).await.unwrap();

    assert_eq!(project_id(&moved).unwrap(), Some(id));
    let text = fs::read_to_string(&project).unwrap();
    assert!(
        text.ends_with("[diagnostics]\nignored = [\"H1\"]\n"),
        "{text}"
    );
}

#[tokio::test]
async fn localizar_sem_identificador_recusa_outro_nome_e_a_pasta_de_outro_pack_da_lista() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, moved) = moved_read_only_pack(temp.path()).await;
    reattach(&moved);
    let old = registry.get(id).unwrap().path;

    // A pasta certa, mas de um pack da lista com o mesmo nome.
    let homonym = PackId::new();
    registry
        .insert(PackRecord {
            id: homonym,
            name: "Externo".into(),
            path: moved.clone(),
            last_test: None,
            extra: BTreeMap::new(),
        })
        .unwrap();
    let error = relocate(&registry, id, &moved).await.unwrap_err();
    assert_eq!(error.code, Code::AlreadyRegistered);
    assert!(!moved.join(".warden").exists());
    registry.forget(homonym).unwrap();

    registry.rename(id, "Outro nome").unwrap();
    assert_other_pack(&relocate(&registry, id, &moved).await.unwrap_err());
    assert!(!moved.join(".warden").exists());
    assert_eq!(registry.get(id).unwrap().path, old);
}

/// Uma cópia de `original` aberta só para leitura: o registro ganha outro identificador e a
/// pasta fica com o do original.
async fn read_only_copy(registry: &Registry, original: &Path, copy: &Path) -> PackId {
    copy_dir(original, copy);
    detach(copy);
    let result = import(copy, false, registry).await.unwrap();
    assert!(result.read_only_reason.is_some() && result.copied_id_replaced);
    result.id
}

#[tokio::test]
async fn localizar_aceita_a_copia_aberta_so_para_leitura() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, original_id, original) = registered_pack(temp.path());
    let copy = temp.path().join("copia");
    let id = read_only_copy(&registry, &original, &copy).await;
    let moved = temp.path().join("copia-movida");
    rename_with_retry(&copy, &moved).unwrap();

    relocate(&registry, id, &moved).await.unwrap();
    assert_eq!(registry.get(id).unwrap().path, moved);
    assert_eq!(project_id(&moved).unwrap(), Some(original_id));

    reattach(&moved);
    let again = temp.path().join("copia-de-novo");
    rename_with_retry(&moved, &again).unwrap();
    relocate(&registry, id, &again).await.unwrap();
    assert_eq!(project_id(&again).unwrap(), Some(id));
    // O identificador antigo não serve mais para este pack.
    let record = registry.get(id).unwrap();
    assert!(record.extra.is_empty(), "{:?}", record.extra);
    assert_eq!(project_id(&original).unwrap(), Some(original_id));
}

#[tokio::test]
async fn localizar_a_copia_nao_aceita_a_pasta_do_original() {
    let temp = tempfile::tempdir().unwrap();
    let (registry, original_id, original) = registered_pack(temp.path());
    let copy = temp.path().join("copia");
    let id = read_only_copy(&registry, &original, &copy).await;
    fs::remove_dir_all(&copy).unwrap();

    let error = relocate(&registry, id, &original).await.unwrap_err();
    assert_eq!(error.code, Code::AlreadyRegistered);

    // Com o original também perdido, a pasta pode ser a dele.
    let moved = temp.path().join("original-movido");
    rename_with_retry(&original, &moved).unwrap();
    assert_other_pack(&relocate(&registry, id, &moved).await.unwrap_err());
    assert_eq!(project_id(&moved).unwrap(), Some(original_id));
    assert_eq!(registry.get(id).unwrap().path, copy);
}

// Gravar o identificador é um complemento: sem conseguir, o pack é localizado do mesmo jeito.
#[cfg(unix)]
#[tokio::test]
async fn localizar_vale_mesmo_sem_conseguir_gravar_o_identificador() {
    use std::os::unix::fs::PermissionsExt as _;
    let temp = tempfile::tempdir().unwrap();
    let (registry, id, moved) = moved_read_only_pack(temp.path()).await;
    reattach(&moved);
    let warden = moved.join(".warden");
    fs::create_dir(&warden).unwrap();
    fs::set_permissions(&warden, fs::Permissions::from_mode(0o555)).unwrap();

    let result = relocate(&registry, id, &moved).await;

    fs::set_permissions(&warden, fs::Permissions::from_mode(0o755)).unwrap();
    result.unwrap();
    assert_eq!(registry.get(id).unwrap().path, moved);
}

/// Um temporário que não dá para apagar (preso por outro programa, sem permissão) não impede de
/// abrir a pasta: ele é só uma sobra.
#[cfg(unix)]
#[tokio::test]
async fn temporario_preso_nao_impede_de_abrir_a_pasta() {
    use std::os::unix::fs::PermissionsExt as _;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("pack");
    let config = path.join("config");
    fs::create_dir_all(&config).unwrap();
    let manifest = warden_packwiz::PackManifest::new("Vale", "1.20.1");
    fs::write(path.join("pack.toml"), manifest.to_toml_string()).unwrap();
    fs::write(path.join("index.toml"), "hash-format = \"sha256\"\n").unwrap();
    fs::write(config.join("a.toml.1-0.warden-tmp"), "x").unwrap();
    let registry = Registry::open(temp.path().join("packs.json")).unwrap();

    fs::set_permissions(&config, fs::Permissions::from_mode(0o555)).unwrap();
    let imported = import(&path, true, &registry).await;
    fs::set_permissions(&config, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(registry.get(imported.unwrap().id).unwrap().name, "Vale");
}
