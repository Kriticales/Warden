//! CA-T19-01 a 03 com packwiz e packwiz-installer reais, quando presentes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(linker_messages)]

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use warden_core::CancellationToken;
use warden_export::{ExportAlert, ExportFormat, ExportSource, exclude_from_pack, export, preview};
use warden_packwiz::{PackManifest, Value, read_pack};
use warden_packwiz_cli::{Packwiz, RunContext, check_conformance};
use warden_project::hygiene;
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo};

fn sidecar() -> Option<PathBuf> {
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
            std::env::var("WARDEN_REQUIRE_EXTERNALS").ok().as_deref(),
            Some("1")
        );
        None
    }
}

fn externals() -> Option<(PathBuf, PathBuf, PathBuf)> {
    let dir = std::env::var_os("WARDEN_INSTALLER_CACHE")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|local| PathBuf::from(local).join("Warden-dev/cache/installer"))
        })?;
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("externals.json")).ok()?).ok()?;
    let get = |key: &str| value[key].as_str().map(PathBuf::from);
    let paths = (get("java")?, get("bootstrap")?, get("installer")?);
    (paths.0.is_file() && paths.1.is_file() && paths.2.is_file()).then_some(paths)
}

fn check_installer(temp: &Path, out: &Path) {
    if let Some((java, bootstrap, installer)) = externals() {
        let install = temp.join("instalado");
        let output = Command::new(java)
            .arg("-jar")
            .arg(bootstrap)
            .arg("--bootstrap-no-update")
            .arg("--bootstrap-main-jar")
            .arg(installer)
            .args(["-g", "-s", "client", "--pack-folder"])
            .arg(&install)
            .arg(out.join("pack.toml"))
            .current_dir(temp)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(fs::read(install.join("config/a.txt")).unwrap(), b"ajuste");
    } else {
        assert_ne!(
            std::env::var("WARDEN_REQUIRE_EXTERNALS").ok().as_deref(),
            Some("1"),
            "instalador real ausente; rode cargo xtask installer"
        );
    }
}

#[test]
fn previa_entrega_alertas_tipados_para_a_interface() {
    let temp = tempfile::tempdir().unwrap();
    let pack = temp.path();
    fs::write(
        pack.join("pack.toml"),
        PackManifest::new("Teste", "1.21.1").to_toml_string(),
    )
    .unwrap();
    fs::create_dir_all(pack.join("config")).unwrap();
    fs::create_dir_all(pack.join("crash-reports")).unwrap();
    fs::write(pack.join("options.txt"), b"lang:pt_br").unwrap();
    fs::write(pack.join("extra.txt"), b"extra").unwrap();
    fs::write(
        pack.join("config/grande.bin"),
        vec![0; 20 * 1024 * 1024 + 1],
    )
    .unwrap();
    fs::write(pack.join("crash-reports/log.txt"), b"log").unwrap();
    let mut index = "hash-format = \"sha256\"\n".to_owned();
    for path in [
        "options.txt",
        "extra.txt",
        "config/grande.bin",
        "crash-reports/log.txt",
    ] {
        write!(
            &mut index,
            "\n[[files]]\nfile = \"{path}\"\nhash = \"{}\"\n",
            "0".repeat(64)
        )
        .unwrap();
    }
    fs::write(pack.join("index.toml"), index).unwrap();

    let result = preview(pack, &ExportSource::Current).unwrap();
    let alerts = |path: &str| {
        &result
            .files
            .iter()
            .find(|file| file.path == path)
            .unwrap()
            .alerts
    };
    assert!(alerts("config/grande.bin").contains(&ExportAlert::LargeFile));
    assert!(alerts("options.txt").contains(&ExportAlert::OptionsOverridesPreferences));
    assert!(alerts("extra.txt").contains(&ExportAlert::LooseRootFile));
    let finding = result
        .preflight
        .hygiene
        .iter()
        .find(|item| item.path == "crash-reports")
        .unwrap();
    for cause in &finding.reasons {
        assert!(
            alerts("crash-reports/log.txt").contains(&ExportAlert::Hygiene {
                cause: cause.clone(),
            })
        );
    }
    let wire = serde_json::to_value(&result.files).unwrap();
    assert_eq!(wire[0]["alerts"][0]["kind"], "largeFile");
}

/// O link é recusado pelo nome dele, seja qual for o destino: dentro do pack, fora ou quebrado.
#[cfg(unix)]
#[test]
fn link_simbolico_no_indice_diz_qual_e_o_atalho() {
    use std::os::unix::fs::symlink;
    use warden_core::DomainError as _;
    use warden_export::ExportErrorCode;

    let temp = tempfile::tempdir().unwrap();
    let pack = temp.path().join("pack");
    let outside = temp.path().join("fora");
    fs::create_dir_all(pack.join("config")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(pack.join("config/real.txt"), b"dentro").unwrap();
    fs::write(outside.join("a.txt"), b"fora do pack").unwrap();
    fs::write(
        pack.join("pack.toml"),
        PackManifest::new("Teste", "1.21.1").to_toml_string(),
    )
    .unwrap();
    symlink(pack.join("config/real.txt"), pack.join("config/dentro.txt")).unwrap();
    symlink(outside.join("a.txt"), pack.join("config/fora.txt")).unwrap();
    symlink(outside.join("nada.txt"), pack.join("config/quebrado.txt")).unwrap();
    symlink(&outside, pack.join("scripts")).unwrap();

    for (file, link) in [
        ("config/dentro.txt", "config/dentro.txt"),
        ("config/fora.txt", "config/fora.txt"),
        ("config/quebrado.txt", "config/quebrado.txt"),
        // O atalho é a pasta, não o arquivo dentro dela.
        ("scripts/a.txt", "scripts"),
    ] {
        fs::write(
            pack.join("index.toml"),
            format!(
                "hash-format = \"sha256\"\n\n[[files]]\nfile = \"{file}\"\nhash = \"{}\"\n",
                "0".repeat(64)
            ),
        )
        .unwrap();
        let error = preview(&pack, &ExportSource::Current).unwrap_err();
        assert!(
            error.is_code(ExportErrorCode::LinkInPack),
            "{file}: {error:?}"
        );
        assert_eq!(error.params()["path"], link);
    }
}

async fn check_zip(pack: &Path, temp: &Path, cli: &Packwiz, cancel: &CancellationToken) {
    let zip_a = temp.join("a.zip");
    let zip_b = temp.join("b.zip");
    for target in [&zip_a, &zip_b] {
        export(
            pack,
            &ExportSource::Current,
            ExportFormat::Zip,
            target,
            &temp.join("staging"),
            cli,
            cancel,
        )
        .await
        .unwrap();
    }
    assert_eq!(fs::read(zip_a).unwrap(), fs::read(zip_b).unwrap());
}

#[tokio::test]
async fn pasta_exportada_e_instalada_sem_lixo() {
    let Some(binary) = sidecar() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let pack = temp.path().join("pack");
    fs::create_dir_all(pack.join("config")).unwrap();
    fs::write(
        pack.join("pack.toml"),
        PackManifest::new("Teste", "1.21.1").to_toml_string(),
    )
    .unwrap();
    fs::write(
        pack.join("index.toml"),
        "hash-format = \"sha256\"\nfiles = []\n",
    )
    .unwrap();
    fs::write(pack.join("config/a.txt"), b"ajuste").unwrap();
    let cli = Packwiz::new(
        binary,
        temp.path().join("cache"),
        temp.path().join("config.toml"),
    );
    let cancel = CancellationToken::new();
    cli.refresh(&pack, false, RunContext::new(&cancel))
        .await
        .unwrap();
    PackRepo::init(
        &pack,
        InitialPoint::Created,
        &Identity::for_pack("Autor", None),
        Moment::now_utc(),
    )
    .unwrap();
    fs::create_dir(pack.join("crash-reports")).unwrap();
    fs::write(pack.join("crash-reports/x.txt"), b"lixo").unwrap();
    let before = preview(&pack, &ExportSource::Current).unwrap();
    assert!(
        before
            .preflight
            .hygiene
            .iter()
            .any(|item| item.path.starts_with("crash-reports"))
    );
    let chosen = before
        .preflight
        .hygiene
        .iter()
        .find(|item| item.path == "crash-reports")
        .or_else(|| {
            before
                .preflight
                .hygiene
                .iter()
                .find(|item| item.path == "crash-reports/x.txt")
        })
        .unwrap()
        .path
        .clone();
    // Lixeira simulada: o teste não toca na do sistema.
    let trash = temp.path().join("lixeira");
    hygiene::fix_with(&pack, &[chosen], "Autor", &cli, &cancel, move |path| {
        warden_core::rename_with_retry(path, &trash).map_err(|e| e.to_string())
    })
    .await
    .unwrap();
    assert!(!pack.join("crash-reports/x.txt").exists());
    let out = temp.path().join("saida");
    let result = export(
        &pack,
        &ExportSource::Current,
        ExportFormat::Folder,
        &out,
        &temp.path().join("staging"),
        &cli,
        &cancel,
    )
    .await
    .unwrap();
    let index = read_pack(&out).unwrap().index.unwrap().value;
    let mut expected = vec!["pack.toml".to_owned(), "index.toml".to_owned()];
    expected.extend(
        index
            .normalized_entries()
            .into_iter()
            .map(|entry| entry.file),
    );
    expected.sort();
    expected.dedup();
    assert_eq!(result.files, expected);
    assert!(!out.join("crash-reports/x.txt").exists());
    let report = check_conformance(
        &cli,
        &out,
        &temp.path().join("check"),
        RunContext::new(&cancel),
    )
    .await
    .unwrap();
    assert!(report.is_conforming(), "{:?}", report.differences);
    check_zip(&pack, temp.path(), &cli, &cancel).await;
    check_installer(temp.path(), &out);
}

#[tokio::test]
async fn excluir_do_pack_so_acrescenta_a_regra_ao_packwizignore_fora_de_utf8() {
    let Some(binary) = sidecar() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("pack");
    fs::create_dir_all(root.join("config")).unwrap();
    fs::write(root.join("config/a.txt"), b"a").unwrap();
    fs::write(root.join("config/b.txt"), b"b").unwrap();
    fs::write(
        root.join("pack.toml"),
        PackManifest::new("Externo", "1.20.1").to_toml_string(),
    )
    .unwrap();
    fs::write(root.join("index.toml"), "hash-format = \"sha256\"\n").unwrap();
    // Windows-1252, sem fim de linha no fim.
    let original = b"# configura\xe7\xf5es\r\n/notas/";
    fs::write(root.join(".packwizignore"), original).unwrap();
    let cli = Packwiz::new(
        binary,
        temp.path().join("cache"),
        temp.path().join("packwiz.toml"),
    );
    let cancel = CancellationToken::new();
    cli.refresh(&root, false, RunContext::new(&cancel))
        .await
        .unwrap();
    exclude_from_pack(&root, "config/a.txt", &cli, &cancel)
        .await
        .unwrap();
    let ignore = fs::read(root.join(".packwizignore")).unwrap();
    let added = ignore.strip_prefix(&original[..]).unwrap();
    assert!(added.starts_with(b"\r\n/config/a.txt\r\n"), "{added:?}");
    let index = read_pack(&root).unwrap().index.unwrap().value;
    let files: Vec<String> = index
        .normalized_entries()
        .into_iter()
        .map(|entry| entry.file)
        .collect();
    assert_eq!(files, ["config/b.txt"]);
}

/// O `--build` preenche os hashes que o `no-internal-hashes` deixa vazios no pack, e a
/// conferência de estabilidade não pode apagá-los de novo.
#[tokio::test]
async fn exporta_pack_com_no_internal_hashes() {
    let Some(binary) = sidecar() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let pack = temp.path().join("pack");
    fs::create_dir_all(pack.join("config")).unwrap();
    fs::write(pack.join("config/a.txt"), b"ajuste").unwrap();
    let mut manifest = PackManifest::new("Externo", "1.20.1");
    manifest.set_option("no-internal-hashes", Value::Boolean(true));
    fs::write(pack.join("pack.toml"), manifest.to_toml_string()).unwrap();
    fs::write(pack.join("index.toml"), "hash-format = \"sha256\"\n").unwrap();
    let cli = Packwiz::new(
        binary,
        temp.path().join("cache"),
        temp.path().join("packwiz.toml"),
    );
    let cancel = CancellationToken::new();
    cli.refresh(&pack, false, RunContext::new(&cancel))
        .await
        .unwrap();
    let original = read_pack(&pack).unwrap();
    assert_eq!(original.pack.value.index.hash, "");
    let out = temp.path().join("saida");
    export(
        &pack,
        &ExportSource::Current,
        ExportFormat::Folder,
        &out,
        &temp.path().join("staging"),
        &cli,
        &cancel,
    )
    .await
    .unwrap();
    let exported = read_pack(&out).unwrap();
    assert_ne!(exported.pack.value.index.hash, "");
    let entries = exported.index.unwrap().value.normalized_entries();
    assert_eq!(entries.len(), 1);
    assert!(entries.iter().all(|entry| !entry.hash.is_empty()));
}

/// Quantos arquivos a cópia de staging já tem em `config/` (0 sem cópia).
fn staged_configs(staging: &Path) -> usize {
    let Ok(stages) = fs::read_dir(staging) else {
        return 0;
    };
    stages
        .flatten()
        .filter_map(|stage| fs::read_dir(stage.path().join("config")).ok())
        .map(std::iter::Iterator::count)
        .sum()
}

/// pb-76: as etapas de disco não ocupam as threads do Tokio. Com uma thread só, outra tarefa
/// continua andando enquanto a cópia é montada, e o cancelamento dela chega no meio. Nada é
/// escrito depois que a exportação volta.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn exportar_nao_prende_as_threads_do_tokio() {
    const FILES: usize = 3000;
    let Some(binary) = sidecar() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let pack = temp.path().join("pack");
    fs::create_dir_all(pack.join("config")).unwrap();
    for i in 0..FILES {
        fs::write(pack.join(format!("config/{i}.txt")), format!("ajuste {i}")).unwrap();
    }
    fs::write(
        pack.join("pack.toml"),
        PackManifest::new("Teste", "1.21.1").to_toml_string(),
    )
    .unwrap();
    fs::write(pack.join("index.toml"), "hash-format = \"sha256\"\n").unwrap();
    let cli = Packwiz::new(
        binary,
        temp.path().join("cache"),
        temp.path().join("packwiz.toml"),
    );
    let cancel = CancellationToken::new();
    cli.refresh(&pack, false, RunContext::new(&cancel))
        .await
        .unwrap();

    let staging = temp.path().join("staging");
    let out = temp.path().join("saida");
    // Cancela assim que vir a cópia pela metade: só dá se rodar ao lado da exportação.
    let watcher = tokio::spawn({
        let (cancel, staging) = (cancel.clone(), staging.clone());
        async move {
            loop {
                let copied = staged_configs(&staging);
                if copied > 0 && copied < FILES {
                    cancel.cancel();
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
        }
    });
    let exporting = tokio::spawn({
        let (pack, staging, out, cancel) =
            (pack.clone(), staging.clone(), out.clone(), cancel.clone());
        async move {
            export(
                &pack,
                &ExportSource::Current,
                ExportFormat::Folder,
                &out,
                &staging,
                &cli,
                &cancel,
            )
            .await
        }
    });
    let result = exporting.await.unwrap();

    assert!(
        watcher.is_finished(),
        "nada andou enquanto a cópia era montada"
    );
    assert!(result.is_err(), "o cancelamento não chegou a tempo");
    assert!(!out.exists());
    assert_eq!(fs::read_dir(&staging).unwrap().count(), 0);
}
