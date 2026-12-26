//! Semântica da materialização além do que o packwiz-installer cobre (ROADMAP L-03; SPEC T13,
//! T15, T20 e T22): contagem de operações, cache por hash, CurseForge na hora com a chave
//! também na CDN, mods bloqueados, pausa antes de sobrescrever arquivo alterado, opcionais com
//! o padrão do item, falhas parciais e cancelamento. No fim, a materialização em duas partes
//! (ADR-0078): a cópia só do cache e a busca do que falta.

// Nos auxiliares dos testes, `unwrap`, `expect` e `panic!` são a forma idiomática de falhar
// (o `clippy.toml` só os libera dentro das funções `#[test]`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::case_sensitive_file_extension_comparisons
)]

mod conformance_support;

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use conformance_support::{
    KEY, TestMod, TestPack, TestSide, cf_data, cf_file, cf_project, copy_cached, curseforge, dirs,
    fetch, materialize_ok, sources, temp_dir, tree, write,
};
use serde_json::json;
use tokio::sync::Notify;
use warden_core::{CancellationToken, DomainError as _, NoProgress, Progress, ProgressSink};
use warden_http::{DownloadRequest, ExpectedHash, Url};
use warden_instance::{
    CopyOutcome, EntryOrigin, Error, FailureReason, FetchedFiles, FileOrigin, InstanceDirs,
    MANIFEST_FILE, Manifest, MaterializeOptions, MissingFiles, ModifiedAction, OnModified,
    OptionalChoices, OriginSource, Outcome, PersonalConfigs, Report, Sources, accept_manual_file,
    fetch_missing, materialize, materialize_cached,
};
use warden_packwiz::HashFormat;
use warden_packwiz::hash::hash_bytes;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn sample_pack() -> TestPack {
    TestPack::default()
        .with_mod(
            TestMod::new("sodium")
                .modrinth("AANobbMI", "v1")
                .hash(HashFormat::Sha512),
        )
        .with_mod(TestMod::new("lithium"))
        .with_mod(TestMod::new("servidor").side(TestSide::Server))
        .with_file("config/sodium-options.json", "{\"quality\": 1}\n")
        .with_file("options.txt", "renderDistance:8\n")
}

/// Materializa esperando itens que falharam: o resto é feito e o relatório lista as falhas.
async fn incomplete(
    sources: &warden_instance::Sources,
    pack_dir: &Path,
    instance: &warden_instance::InstanceDirs,
) -> Error {
    let report = materialize_ok(sources, pack_dir, instance, &MaterializeOptions::default()).await;
    assert!(!report.is_complete(), "{report:?}");
    report.incomplete_error().expect("deveria haver falhas")
}

async fn requests(server: &MockServer) -> usize {
    server.received_requests().await.unwrap_or_default().len()
}

/// Datas de modificação de todos os arquivos da pasta.
fn mtimes(root: &Path) -> Vec<(String, std::time::SystemTime)> {
    tree(root)
        .keys()
        .filter(|path| !path.ends_with('/'))
        .map(|path| {
            (
                path.clone(),
                fs::metadata(root.join(path)).unwrap().modified().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn criterio_3_segunda_vez_nao_baixa_nem_escreve() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = sample_pack();
    pack.serve(&server).await;
    pack.write_to(&dir.path().join("pack"), &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();

    let first = materialize_ok(&sources, &dir.path().join("pack"), &instance, &options).await;
    assert_eq!(first.written, 4, "{first:?}");
    assert_eq!(first.downloaded, 2);
    assert_eq!(first.skipped_side, 1);
    assert!(first.manifest_written);
    assert_eq!(requests(&server).await, 2);
    let manifest_before = fs::read(instance.state_dir.join(MANIFEST_FILE)).unwrap();
    let files_before = mtimes(&instance.game_dir);

    let second = materialize_ok(&sources, &dir.path().join("pack"), &instance, &options).await;
    assert_eq!(second.written, 0, "{second:?}");
    assert_eq!(second.downloaded, 0);
    assert_eq!(second.removed, 0);
    assert_eq!(second.unchanged, 4);
    assert!(!second.manifest_written);
    assert_eq!(
        requests(&server).await,
        2,
        "a segunda vez pediu algo à rede"
    );
    assert_eq!(
        fs::read(instance.state_dir.join(MANIFEST_FILE)).unwrap(),
        manifest_before
    );
    assert_eq!(mtimes(&instance.game_dir), files_before);
    assert!(!instance.game_dir.join("mods/servidor-1.0.jar").exists());

    // Outra instância com o mesmo cache: nada vem da rede.
    let other = dirs(&dir.path().join("outra"));
    let third = materialize_ok(&sources, &dir.path().join("pack"), &other, &options).await;
    assert_eq!((third.written, third.downloaded), (4, 0));
    assert_eq!(requests(&server).await, 2);
    assert_eq!(tree(&other.game_dir), tree(&instance.game_dir));
}

#[tokio::test]
async fn cache_guarda_os_quatro_hashes_e_a_origem() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = sample_pack();
    pack.serve(&server).await;
    pack.write_to(&dir.path().join("pack"), &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    materialize_ok(
        &sources,
        &dir.path().join("pack"),
        &instance,
        &MaterializeOptions::default(),
    )
    .await;
    let sodium = &pack.mods[0];
    let expected = warden_http::ExpectedHash::new(
        HashFormat::Sha1,
        hash_bytes(HashFormat::Sha1, &sodium.data),
    );
    let cached = sources.cache.find(&expected).unwrap().unwrap();
    assert_eq!(
        cached.hashes.sha512,
        hash_bytes(HashFormat::Sha512, &sodium.data)
    );
    assert_eq!(
        cached.hashes.sha256,
        hash_bytes(HashFormat::Sha256, &sodium.data)
    );
    assert_eq!(
        cached.hashes.murmur2.to_string(),
        hash_bytes(HashFormat::Murmur2, &sodium.data)
    );
    let origins = sources.cache.origins(&cached.hashes.sha256).unwrap();
    assert_eq!(origins.len(), 1);
    assert_eq!(origins[0].source, OriginSource::Modrinth);
    assert_eq!(origins[0].project.as_deref(), Some("AANobbMI"));
    assert_eq!(origins[0].version.as_deref(), Some("v1"));
    assert!(
        origins[0]
            .url
            .as_deref()
            .unwrap()
            .ends_with("/files/sodium-1.0.jar")
    );
    // O manifesto registra a origem.
    let manifest = Manifest::load(&instance.state_dir).unwrap();
    assert!(matches!(
        &manifest.files["mods/sodium-1.0.jar"].origin,
        EntryOrigin::Url { modrinth: Some(ids), .. } if ids.project == "AANobbMI"
    ));
    assert_eq!(
        manifest.files["config/sodium-options.json"].origin,
        EntryOrigin::Pack
    );
}

#[tokio::test]
async fn ca_t13_04_remover_mod_tira_o_jar_e_mantem_o_mundo() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = sample_pack();
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    materialize_ok(&sources, &pack_dir, &instance, &options).await;
    // O teste criou um mundo, um log e uma captura de tela.
    write(&instance.game_dir, "saves/Mundo/level.dat", b"mundo");
    write(&instance.game_dir, "logs/latest.log", b"log");
    write(&instance.game_dir, "screenshots/a.png", b"png");

    pack.clone()
        .without_mod("mods/lithium.pw.toml")
        .write_to(&pack_dir, &server.uri());
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!(report.removed, 1, "{report:?}");
    assert!(!instance.game_dir.join("mods/lithium-1.0.jar").exists());
    assert!(instance.game_dir.join("mods/sodium-1.0.jar").exists());
    assert_eq!(
        fs::read(instance.game_dir.join("saves/Mundo/level.dat")).unwrap(),
        b"mundo"
    );
    assert!(instance.game_dir.join("logs/latest.log").exists());
    assert!(instance.game_dir.join("screenshots/a.png").exists());
    let manifest = Manifest::load(&instance.state_dir).unwrap();
    assert!(!manifest.files.contains_key("mods/lithium-1.0.jar"));
}

#[tokio::test]
async fn atualizacao_troca_o_arquivo_e_apaga_o_antigo() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = sample_pack();
    let updated = pack
        .clone()
        .replace_mod(TestMod::new("lithium").version("2.0"));
    pack.serve(&server).await;
    updated.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    materialize_ok(&sources, &pack_dir, &instance, &options).await;
    updated.write_to(&pack_dir, &server.uri());
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!(
        (report.written, report.removed, report.downloaded),
        (1, 1, 1)
    );
    assert!(!instance.game_dir.join("mods/lithium-1.0.jar").exists());
    assert!(instance.game_dir.join("mods/lithium-2.0.jar").exists());
}

/// Impede que um arquivo seja apagado, como um programa que o mantém aberto (no Linux, a
/// pasta sem escrita dá o mesmo efeito). Vale até ser descartado.
struct InUse {
    #[cfg(windows)]
    _open: fs::File,
    #[cfg(unix)]
    folder: std::path::PathBuf,
}

impl InUse {
    /// `None`: este usuário (root) apaga mesmo sem permissão.
    #[cfg_attr(windows, allow(clippy::unnecessary_wraps))] // no Linux, pode ser `None`
    fn hold(file: &Path) -> Option<Self> {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            // FILE_SHARE_READ, sem FILE_SHARE_DELETE.
            let open = fs::OpenOptions::new().read(true).share_mode(1).open(file);
            Some(Self {
                _open: open.unwrap(),
            })
        }
        #[cfg(unix)]
        {
            let folder = file.parent().unwrap().to_path_buf();
            let held = Self { folder };
            held.set_mode(0o555);
            let probe = held.folder.join("sonda");
            if fs::write(&probe, b"").is_ok() {
                fs::remove_file(probe).unwrap();
                return None;
            }
            Some(held)
        }
    }

    #[cfg(unix)]
    fn set_mode(&self, mode: u32) {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&self.folder, fs::Permissions::from_mode(mode)).unwrap();
    }
}

#[cfg(unix)]
impl Drop for InUse {
    fn drop(&mut self) {
        self.set_mode(0o755);
    }
}

/// instance-6: o jar de um mod que saiu do pack está em uso. A cópia não sai como completa (o
/// jogo abriria com ele), o erro diz qual arquivo é, e a próxima cópia o apaga.
#[tokio::test]
#[allow(clippy::print_stderr)] // diz por que foi pulado
async fn mod_removido_do_pack_que_esta_em_uso_impede_o_teste() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = sample_pack();
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    materialize_ok(&sources, &pack_dir, &instance, &options).await;
    pack.without_mod("mods/lithium.pw.toml")
        .write_to(&pack_dir, &server.uri());

    let jar = instance.game_dir.join("mods/lithium-1.0.jar");
    let Some(in_use) = InUse::hold(&jar) else {
        eprintln!("pulado: este usuário (root) apaga o arquivo mesmo sem permissão");
        return;
    };
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    drop(in_use);
    assert!(jar.exists());
    assert_eq!(report.removed, 0, "{report:?}");
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].path, "mods/lithium-1.0.jar");
    assert_eq!(report.failed[0].name, "lithium-1.0.jar");
    assert!(
        matches!(report.failed[0].reason, FailureReason::NotRemoved { .. }),
        "{report:?}"
    );
    assert!(!report.is_complete() && report.incomplete_error().is_some());

    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!((report.removed, report.failed.len()), (1, 0), "{report:?}");
    assert!(!jar.exists());
}

/// O jogo pôs uma pasta no lugar de um arquivo que saiu do pack: ela não é do Warden, fica
/// onde está e não impede os testes seguintes.
#[tokio::test]
async fn pasta_no_lugar_do_que_saiu_do_pack_fica_e_e_esquecida() {
    let local = LocalPack::copied().await;
    TestPack::default()
        .with_file("options.txt", "renderDistance:8\n")
        .with_preserved("config/jogador.toml", "volume = 1\n")
        .write_to(&local.dir.path().join("pack"), "http://sem-rede.invalid");
    let place = local.instance.game_dir.join(SCRIPT);
    fs::remove_file(&place).unwrap();
    write(&place, "novo.js", b"// do jogo\n");
    let options = MaterializeOptions {
        on_modified: OnModified::Overwrite,
        ..MaterializeOptions::default()
    };
    let pack = local.dir.path().join("pack");
    let report = materialize_ok(&local.sources, &pack, &local.instance, &options).await;
    assert_eq!((report.removed, report.failed.len()), (0, 0), "{report:?}");
    assert!(place.join("novo.js").is_file());
    let manifest = Manifest::load(&local.instance.state_dir).unwrap();
    assert!(!manifest.files.contains_key(SCRIPT));
}

/// instance-5: no Windows, `Foo.jar` e `foo.jar` são o mesmo arquivo. Um item que só mudou de
/// maiúsculas no nome continua na instância, com a grafia nova, sem revisão.
#[cfg(windows)]
#[tokio::test]
async fn item_que_so_muda_de_maiusculas_continua_na_instancia() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack_with = |jar: &str, config: &str, contents: &str| {
        TestPack::default()
            .with_mod(TestMod::new("jei").at("mods/jei.pw.toml", jar))
            .with_file(config, contents)
    };
    let before = pack_with("JEI-1.0.jar", "config/JEI.toml", "a = 1\n");
    let after = pack_with("jei-1.0.jar", "config/jei.toml", "a = 1\n");
    let edited = pack_with("jei-1.0.jar", "config/Jei.toml", "a = 2\n");
    before.serve(&server).await;
    after.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    before.write_to(&pack_dir, &server.uri());
    materialize_ok(&sources, &pack_dir, &instance, &options).await;

    let files = || -> Vec<String> {
        let paths = tree(&instance.game_dir).into_keys();
        paths.filter(|path| !path.ends_with('/')).collect()
    };
    let recorded = || -> Vec<String> {
        let manifest = Manifest::load(&instance.state_dir).unwrap();
        manifest.files.into_keys().collect()
    };
    after.write_to(&pack_dir, &server.uri());
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!(
        (report.unchanged, report.written, report.removed),
        (2, 0, 0),
        "{report:?}"
    );
    assert_eq!(files(), ["config/jei.toml", "mods/jei-1.0.jar"]);
    assert_eq!(recorded(), files());

    // Com outro conteúdo, a versão nova entra sem pedir revisão.
    edited.write_to(&pack_dir, &server.uri());
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!((report.written, report.removed), (1, 0), "{report:?}");
    assert_eq!(files(), ["config/Jei.toml", "mods/jei-1.0.jar"]);
    assert_eq!(recorded(), files());
    assert_eq!(
        fs::read(instance.game_dir.join("config/Jei.toml")).unwrap(),
        b"a = 2\n"
    );
}

#[tokio::test]
async fn arquivo_alterado_pausa_para_revisao_sem_mexer_em_nada() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = sample_pack();
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    materialize_ok(
        &sources,
        &pack_dir,
        &instance,
        &MaterializeOptions::default(),
    )
    .await;

    // O jogo mudou a config e o options.txt; o pack mudou a config e tirou o options.txt.
    write(
        &instance.game_dir,
        "config/sodium-options.json",
        b"{\"quality\": 3}\n",
    );
    write(&instance.game_dir, "options.txt", b"renderDistance:16\n");
    // Arquivo desconhecido no lugar de um item novo do pack.
    write(
        &instance.game_dir,
        "config/novo.toml",
        b"gerado pelo jogo\n",
    );
    let mut changed = pack
        .clone()
        .with_file("config/sodium-options.json", "{\"quality\": 2}\n");
    changed.files.remove("options.txt");
    let changed = changed.with_file("config/novo.toml", "do pack\n");
    changed.write_to(&pack_dir, &server.uri());
    let before = tree(&instance.game_dir);
    let manifest_before = fs::read(instance.state_dir.join(MANIFEST_FILE)).unwrap();

    let outcome = materialize(
        &sources,
        &pack_dir,
        &instance,
        &MaterializeOptions::default(),
        &NoProgress,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let Outcome::NeedsReview(mut modified) = outcome else {
        panic!("deveria pausar: {outcome:?}");
    };
    modified.sort_by(|a, b| a.path.cmp(&b.path));
    let summary: Vec<(&str, ModifiedAction, bool)> = modified
        .iter()
        .map(|file| (file.path.as_str(), file.action, file.managed))
        .collect();
    assert_eq!(
        summary,
        [
            ("config/novo.toml", ModifiedAction::Overwrite, false),
            (
                "config/sodium-options.json",
                ModifiedAction::Overwrite,
                true
            ),
            ("options.txt", ModifiedAction::Remove, true),
        ]
    );
    assert_eq!(
        tree(&instance.game_dir),
        before,
        "a pausa mexeu na instância"
    );
    assert_eq!(
        fs::read(instance.state_dir.join(MANIFEST_FILE)).unwrap(),
        manifest_before
    );

    // Depois da revisão: sobrescreve.
    let options = MaterializeOptions {
        on_modified: OnModified::Overwrite,
        ..MaterializeOptions::default()
    };
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!((report.written, report.removed), (2, 1), "{report:?}");
    assert_eq!(
        fs::read(instance.game_dir.join("config/sodium-options.json")).unwrap(),
        b"{\"quality\": 2}\n"
    );
    assert!(!instance.game_dir.join("options.txt").exists());
}

#[tokio::test]
async fn alteracao_sem_mudanca_no_pack_tambem_pede_revisao() {
    // O packwiz-installer mantém o arquivo que o jogo mudou enquanto o item não muda no pack;
    // o Warden devolve a instância ao estado do pack, depois da revisão (T15, "Descartar").
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = sample_pack();
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    materialize_ok(
        &sources,
        &pack_dir,
        &instance,
        &MaterializeOptions::default(),
    )
    .await;
    write(&instance.game_dir, "options.txt", b"renderDistance:12\n");
    let outcome = materialize(
        &sources,
        &pack_dir,
        &instance,
        &MaterializeOptions::default(),
        &NoProgress,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(matches!(&outcome, Outcome::NeedsReview(files) if files.len() == 1));
    let options = MaterializeOptions {
        on_modified: OnModified::Overwrite,
        ..MaterializeOptions::default()
    };
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!(report.written, 1);
    assert_eq!(
        fs::read(instance.game_dir.join("options.txt")).unwrap(),
        b"renderDistance:8\n"
    );
}

#[tokio::test]
async fn opcionais_seguem_o_padrao_e_a_escolha_gravada() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = TestPack::default()
        .with_mod(TestMod::new("desligado").optional(false))
        .with_mod(TestMod::new("ligado").optional(true));
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!((report.written, report.skipped_disabled), (1, 1));
    assert!(instance.game_dir.join("mods/ligado-1.0.jar").exists());
    assert!(!instance.game_dir.join("mods/desligado-1.0.jar").exists());

    let mut choices = OptionalChoices::default();
    choices.set("mods/desligado.pw.toml", true);
    choices.set("mods/ligado.pw.toml", false);
    choices.save(&instance.state_dir).unwrap();
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!((report.written, report.removed), (1, 1));
    assert!(!instance.game_dir.join("mods/ligado-1.0.jar").exists());
    assert!(instance.game_dir.join("mods/desligado-1.0.jar").exists());
}

#[tokio::test]
async fn indice_desatualizado_copia_o_arquivo_do_pack_e_avisa() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = sample_pack();
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    // Editado sem `packwiz refresh`.
    fs::write(pack_dir.join("options.txt"), b"renderDistance:20\n").unwrap();
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!(report.stale_index, ["options.txt"]);
    assert_eq!(
        fs::read(instance.game_dir.join("options.txt")).unwrap(),
        b"renderDistance:20\n"
    );
    // Sem mudanças: nada de novo.
    let again = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!(
        (again.written, again.manifest_written),
        (0, false),
        "{again:?}"
    );
}

/// Pack só com arquivos próprios (nada vem da rede), já copiado para a instância.
struct LocalPack {
    dir: tempfile::TempDir,
    sources: warden_instance::Sources,
    instance: warden_instance::InstanceDirs,
}

const SCRIPT: &str = "kubejs/server_scripts/receitas.js";

impl LocalPack {
    async fn copied() -> Self {
        let dir = temp_dir();
        TestPack::default()
            .with_file(SCRIPT, "// antiga\n")
            .with_file("options.txt", "renderDistance:8\n")
            .with_preserved("config/jogador.toml", "volume = 1\n")
            .write_to(&dir.path().join("pack"), "http://sem-rede.invalid");
        let local = Self {
            sources: sources(&dir.path().join("cache"), None),
            instance: dirs(&dir.path().join("instancia")),
            dir,
        };
        let first = local.copy().await;
        assert_eq!((first.written, first.stale_index.len()), (3, 0));
        local
    }

    /// Edita um arquivo do pack num editor externo: o índice não muda.
    fn edit(&self, relative: &str, contents: &str) {
        write(&self.dir.path().join("pack"), relative, contents.as_bytes());
    }

    /// Grava um arquivo do pack pelo Warden: o índice acompanha.
    fn save(&self, relative: &str, contents: &str) {
        let pack = self.dir.path().join("pack");
        let old = hash_bytes(HashFormat::Sha256, &fs::read(pack.join(relative)).unwrap());
        let new = hash_bytes(HashFormat::Sha256, contents.as_bytes());
        let index = fs::read_to_string(pack.join("index.toml")).unwrap();
        assert!(index.contains(&old), "{index}");
        write(&pack, "index.toml", index.replace(&old, &new).as_bytes());
        self.edit(relative, contents);
    }

    async fn outcome(&self) -> Outcome {
        materialize(
            &self.sources,
            &self.dir.path().join("pack"),
            &self.instance,
            &MaterializeOptions::default(),
            &NoProgress,
            &CancellationToken::new(),
        )
        .await
        .unwrap()
    }

    async fn copy(&self) -> warden_instance::Report {
        match self.outcome().await {
            Outcome::Done(report) if report.is_complete() => report,
            other => panic!("a cópia deveria terminar: {other:?}"),
        }
    }

    fn installed(&self, relative: &str) -> String {
        fs::read_to_string(self.instance.game_dir.join(relative)).unwrap()
    }

    /// Deixa o manifesto como o das versões que não registravam o arquivo de origem.
    fn forget_pack_sources(&self) {
        let path = self.instance.state_dir.join(MANIFEST_FILE);
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        for entry in manifest["files"].as_object_mut().unwrap().values_mut() {
            entry.as_object_mut().unwrap().remove("packSource");
        }
        fs::write(&path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
    }
}

#[tokio::test]
async fn arquivo_do_pack_editado_por_fora_chega_na_copia_seguinte() {
    let local = LocalPack::copied().await;
    local.edit(SCRIPT, "// corrigida no editor\n");

    let second = local.copy().await;
    assert_eq!(local.installed(SCRIPT), "// corrigida no editor\n");
    assert_eq!((second.written, second.unchanged), (1, 2), "{second:?}");
    assert_eq!(second.stale_index, [SCRIPT]);

    // Sem outra edição: nada é gravado, e o índice continua desatualizado.
    let third = local.copy().await;
    assert_eq!(
        (third.written, third.unchanged, third.manifest_written),
        (0, 3, false),
        "{third:?}"
    );
    assert_eq!(third.stale_index, [SCRIPT]);

    // Desfazer a edição também chega, e o índice volta a conferir.
    local.edit(SCRIPT, "// antiga\n");
    let fourth = local.copy().await;
    assert_eq!(local.installed(SCRIPT), "// antiga\n");
    assert_eq!((fourth.written, fourth.stale_index.len()), (1, 0));
}

#[tokio::test]
async fn manifesto_antigo_sem_a_origem_tambem_recebe_a_edicao_externa() {
    let local = LocalPack::copied().await;
    local.forget_pack_sources();
    local.edit(SCRIPT, "// corrigida no editor\n");

    let report = local.copy().await;
    assert_eq!(local.installed(SCRIPT), "// corrigida no editor\n");
    // O que não foi editado não é regravado.
    assert_eq!((report.written, report.unchanged), (1, 2), "{report:?}");
    assert!(!local.copy().await.manifest_written);
}

#[tokio::test]
async fn edicao_externa_e_mudanca_do_jogo_no_mesmo_arquivo_pedem_revisao() {
    let local = LocalPack::copied().await;
    local.edit("options.txt", "renderDistance:20\n");
    write(
        &local.instance.game_dir,
        "options.txt",
        b"renderDistance:12\n",
    );
    let outcome = local.outcome().await;
    assert!(
        matches!(&outcome, Outcome::NeedsReview(files)
            if files.len() == 1 && files[0].path == "options.txt" && files[0].managed),
        "{outcome:?}"
    );
    assert_eq!(local.installed("options.txt"), "renderDistance:12\n");
}

/// O jogo mudou o arquivo e a mudança foi trazida para o pack: a instância é igual à versão do
/// índice, e uma edição externa depois disso não tem nada do jogo para revisar.
#[tokio::test]
async fn edicao_externa_depois_de_trazer_a_mudanca_do_jogo_nao_pede_revisao() {
    let local = LocalPack::copied().await;
    write(
        &local.instance.game_dir,
        "options.txt",
        b"renderDistance:12\n",
    );
    local.save("options.txt", "renderDistance:12\n");
    local.edit("options.txt", "renderDistance:20\n");

    let report = local.copy().await;
    assert_eq!(local.installed("options.txt"), "renderDistance:20\n");
    assert_eq!((report.written, report.unchanged), (1, 2), "{report:?}");
    assert_eq!(report.stale_index, ["options.txt"]);
}

/// A última cópia veio de uma edição externa e o jogo voltou o valor para o do índice: é uma
/// mudança do jogo, mesmo com a instância igual à versão do índice.
#[tokio::test]
async fn jogo_que_volta_ao_valor_do_indice_desatualizado_pede_revisao() {
    let local = LocalPack::copied().await;
    local.edit("options.txt", "renderDistance:20\n");
    local.copy().await;
    write(
        &local.instance.game_dir,
        "options.txt",
        b"renderDistance:8\n",
    );
    local.edit("options.txt", "renderDistance:32\n");

    let outcome = local.outcome().await;
    assert!(
        matches!(&outcome, Outcome::NeedsReview(files)
            if files.len() == 1 && files[0].path == "options.txt" && files[0].managed),
        "{outcome:?}"
    );
    assert_eq!(local.installed("options.txt"), "renderDistance:8\n");
}

/// Impede a leitura de um arquivo, como um programa que o abre em modo exclusivo. Vale
/// enquanto o arquivo devolvido estiver aberto.
fn block_reading(path: &Path) -> fs::File {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.share_mode(0);
    }
    let file = options.open(path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    }
    file
}

/// Um arquivo do pack que não pode ser lido vira falha do item: a cópia não segue com a versão
/// velha como se estivesse certa.
#[tokio::test]
#[allow(clippy::print_stderr)] // diz por que foi pulado
async fn arquivo_do_pack_que_nao_pode_ser_lido_vira_falha_do_item() {
    let local = LocalPack::copied().await;
    local.edit(SCRIPT, "// corrigida no editor\n");
    local.edit("options.txt", "renderDistance:20\n");
    let blocked = local.dir.path().join("pack").join(SCRIPT);
    let _open = block_reading(&blocked);
    if fs::read(&blocked).is_ok() {
        eprintln!("pulado: este usuário (root) lê o arquivo mesmo sem permissão");
        return;
    }

    let Outcome::Done(report) = local.outcome().await else {
        panic!("a cópia deveria terminar com a falha do item");
    };
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].path, SCRIPT);
    assert!(
        matches!(report.failed[0].reason, FailureReason::Io { .. }),
        "{report:?}"
    );
    assert_eq!(local.installed(SCRIPT), "// antiga\n");
    // O resto do pack chega.
    assert_eq!(local.installed("options.txt"), "renderDistance:20\n");
}

#[tokio::test]
async fn edicao_externa_igual_a_da_instancia_so_atualiza_o_manifesto() {
    let local = LocalPack::copied().await;
    local.edit("options.txt", "renderDistance:20\n");
    write(
        &local.instance.game_dir,
        "options.txt",
        b"renderDistance:20\n",
    );
    let report = local.copy().await;
    assert_eq!((report.written, report.unchanged), (0, 3), "{report:?}");
    assert_eq!(report.stale_index, ["options.txt"]);
    assert!(report.manifest_written);
    assert!(!local.copy().await.manifest_written);
}

#[tokio::test]
async fn preserve_e_origem_ausente_deixam_a_instancia_como_esta() {
    let local = LocalPack::copied().await;
    local.edit("config/jogador.toml", "volume = 10\n");
    fs::remove_file(local.dir.path().join("pack").join(SCRIPT)).unwrap();
    let report = local.copy().await;
    assert_eq!((report.written, report.removed), (0, 0), "{report:?}");
    assert_eq!(local.installed("config/jogador.toml"), "volume = 1\n");
    assert_eq!(local.installed(SCRIPT), "// antiga\n");
}

#[tokio::test]
async fn falha_parcial_instala_o_resto_e_lista_o_que_falta() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = sample_pack();
    // Só o sodium é servido; o lithium dá 404.
    Mock::given(method("GET"))
        .and(path(pack.mods[0].served_path()))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(pack.mods[0].data.clone()))
        .mount(&server)
        .await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let error = incomplete(&sources, &pack_dir, &instance).await;
    let Error::Incomplete { items } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].path, "mods/lithium.pw.toml");
    assert_eq!(items[0].name, "LITHIUM");
    assert!(matches!(
        items[0].reason,
        FailureReason::DownloadFailed {
            retryable: false,
            ..
        }
    ));
    assert_eq!(error.params()["names"], "LITHIUM");
    assert!(instance.game_dir.join("mods/sodium-1.0.jar").exists());
    assert!(!instance.game_dir.join("mods/lithium-1.0.jar").exists());
    // O manifesto registra o que foi instalado.
    let manifest = Manifest::load(&instance.state_dir).unwrap();
    assert!(manifest.files.contains_key("mods/sodium-1.0.jar"));
    assert!(!manifest.files.contains_key("mods/lithium-1.0.jar"));
}

#[tokio::test]
async fn hash_errado_do_servidor_nao_chega_a_instancia() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = TestPack::default().with_mod(TestMod::new("lithium"));
    Mock::given(method("GET"))
        .and(path(pack.mods[0].served_path()))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"outro conteudo".to_vec()))
        .mount(&server)
        .await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let error = incomplete(&sources, &pack_dir, &instance).await;
    assert!(
        matches!(&error, Error::Incomplete { items } if items.len() == 1),
        "{error:?}"
    );
    assert!(!instance.game_dir.join("mods/lithium-1.0.jar").exists());
    let leftovers: Vec<String> = tree(&dir.path().join("cache"))
        .into_keys()
        .filter(|path| !path.ends_with('/') && !path.starts_with("index.sqlite"))
        .collect();
    assert!(leftovers.is_empty(), "sobrou no cache: {leftovers:?}");
}

#[tokio::test]
async fn ca_t22_01_cancelar_para_em_ate_2_s_sem_arquivo_incompleto() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = TestPack::default()
        .with_mod(TestMod::new("rapido"))
        .with_mod(TestMod::new("lento"));
    Mock::given(method("GET"))
        .and(path(pack.mods[0].served_path()))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(pack.mods[0].data.clone()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(pack.mods[1].served_path()))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(pack.mods[1].data.clone())
                .set_delay(Duration::from_secs(60)),
        )
        .mount(&server)
        .await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let error = materialize(
        &sources,
        &pack_dir,
        &instance,
        &MaterializeOptions::default(),
        &NoProgress,
        &cancel,
    )
    .await
    .unwrap_err();
    let elapsed = started.elapsed();
    assert!(matches!(error, Error::Cancelled), "{error:?}");
    assert!(
        elapsed < Duration::from_millis(2500),
        "cancelar levou {elapsed:?}"
    );
    assert!(elapsed.saturating_sub(Duration::from_millis(500)) < Duration::from_secs(2));
    // Nenhum arquivo incompleto com nome final, nem temporário, na instância.
    let files: Vec<String> = tree(&instance.game_dir)
        .into_keys()
        .filter(|path| !path.ends_with('/'))
        .collect();
    assert!(
        files
            .iter()
            .all(|path| !path.contains("lento") && !path.ends_with(".warden-tmp")),
        "{files:?}"
    );
    // No cache, só `.part` (ou nada) do download interrompido.
    for path in tree(&dir.path().join("cache")).into_keys() {
        if path.contains("incoming/") && !path.ends_with('/') {
            assert!(path.ends_with(".part"), "{path}");
        }
    }
    // Retomar depois funciona.
    server.reset().await;
    pack.serve(&server).await;
    let report = materialize_ok(
        &sources,
        &pack_dir,
        &instance,
        &MaterializeOptions::default(),
    )
    .await;
    assert!(
        instance.game_dir.join("mods/lento-1.0.jar").exists(),
        "{report:?}"
    );
}

/// Pack com um mod da CurseForge (JEI, permitido) e um bloqueado (Entity Culling).
fn curseforge_pack() -> TestPack {
    TestPack::default()
        .with_mod(TestMod::new("jei").curseforge(238_222, 5_101_366))
        .with_mod(TestMod::new("entityculling").curseforge(448_233, 6_000_001))
        .with_mod(TestMod::new("sodium"))
}

async fn mount_curseforge(server: &MockServer, pack: &TestPack) {
    let jei = &pack.mods[0];
    let culling = &pack.mods[1];
    let cdn = format!("{}/cdn/files/5101/366/{}", server.uri(), jei.filename);
    Mock::given(method("POST"))
        .and(path("/v1/mods/files"))
        .and(header("x-api-key", KEY))
        .respond_with(cf_data(json!([
            cf_file(238_222, 5_101_366, &jei.filename, &jei.data, Some(&cdn)),
            cf_file(448_233, 6_000_001, &culling.filename, &culling.data, None),
        ])))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/mods"))
        .respond_with(cf_data(json!([cf_project(
            448_233,
            "entityculling",
            false
        )])))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/cdn/files/5101/366/{}", jei.filename)))
        .and(header("x-api-key", KEY))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jei.data.clone()))
        .mount(server)
        .await;
}

#[tokio::test]
async fn curseforge_na_hora_com_chave_na_cdn_e_bloqueado_para_a_t20() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = curseforge_pack();
    mount_curseforge(&server, &pack).await;
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(
        &dir.path().join("cache"),
        Some(curseforge(&server, Some(KEY))),
    );
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!(report.written, 2, "{report:?}");
    assert!(instance.game_dir.join("mods/jei-1.0.jar").exists());
    assert!(
        !instance
            .game_dir
            .join("mods/entityculling-1.0.jar")
            .exists()
    );
    // O download da CDN levou a chave (o mock só responde com ela).
    let cdn_requests: Vec<_> = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|request| request.url.path().starts_with("/cdn/"))
        .collect();
    assert_eq!(cdn_requests.len(), 1);
    assert!(cdn_requests[0].headers.get("x-api-key").is_some());
    // A chave não foi para o servidor dos mods por link? (mesmo servidor de teste aqui: o
    // `warden-curseforge` só manda para a CurseForge; ver os testes dela.)

    // T20: a lista do bloqueado, com a página do download manual.
    assert_eq!(report.blocked.len(), 1);
    let blocked = &report.blocked[0];
    assert_eq!(blocked.metafile, "mods/entityculling.pw.toml");
    assert_eq!(blocked.file_name, "entityculling-1.0.jar");
    assert_eq!(
        blocked.page_url.as_deref(),
        Some("https://www.curseforge.com/minecraft/mc-mods/entityculling/files/6000001")
    );

    // O manifesto e o índice do cache nunca guardam o endereço da CurseForge.
    let manifest_text = fs::read_to_string(instance.state_dir.join(MANIFEST_FILE)).unwrap();
    assert!(!manifest_text.contains("/cdn/"), "{manifest_text}");
    let jei = &pack.mods[0];
    let cached = sources
        .cache
        .find(&warden_http::ExpectedHash::new(
            HashFormat::Sha1,
            hash_bytes(HashFormat::Sha1, &jei.data),
        ))
        .unwrap()
        .unwrap();
    let origins = sources.cache.origins(&cached.hashes.sha256).unwrap();
    assert_eq!(origins[0].source, OriginSource::Curseforge);
    assert_eq!(origins[0].url, None);
    assert_eq!(origins[0].project.as_deref(), Some("238222"));

    // CA-T20-01/02: o arquivo certo escolhido à mão entra pelo cache, nunca pelo pack.
    let downloaded = dir.path().join("Downloads").join("entityculling-1.0.jar");
    write(
        &dir.path().join("Downloads"),
        "entityculling-1.0.jar",
        &pack.mods[1].data,
    );
    accept_manual_file(&sources.cache, blocked, &downloaded).unwrap();
    let before = server.received_requests().await.unwrap().len();
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!((report.written, report.downloaded), (1, 0), "{report:?}");
    assert!(report.blocked.is_empty());
    assert!(
        instance
            .game_dir
            .join("mods/entityculling-1.0.jar")
            .exists()
    );
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        before,
        "tudo veio do cache"
    );
    let in_pack: Vec<String> = tree(&pack_dir)
        .into_keys()
        .filter(|path| path.ends_with(".jar"))
        .collect();
    assert!(in_pack.is_empty(), "{in_pack:?}");
}

#[tokio::test]
async fn curseforge_sem_chave_instala_o_resto_e_avisa() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = curseforge_pack();
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), Some(curseforge(&server, None)));
    let instance = dirs(&dir.path().join("instancia"));
    let error = incomplete(&sources, &pack_dir, &instance).await;
    let Error::Incomplete { items } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(items.len(), 2);
    assert!(
        items
            .iter()
            .all(|item| item.reason == FailureReason::CurseforgeKeyMissing)
    );
    assert!(!error.retryable());
    assert!(instance.game_dir.join("mods/sodium-1.0.jar").exists());
    // Nenhuma requisição à API sem chave.
    assert!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|request| !request.url.path().starts_with("/v1/"))
    );
}

#[tokio::test]
async fn curseforge_no_cache_nao_consulta_a_api() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = TestPack::default().with_mod(TestMod::new("jei").curseforge(238_222, 5_101_366));
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    // O jar já está no cache (de outro pack, por exemplo).
    let source = dir.path().join("jei.jar");
    fs::write(&source, &pack.mods[0].data).unwrap();
    sources
        .cache
        .import_file(
            &source,
            &warden_http::ExpectedHash::new(
                HashFormat::Sha1,
                hash_bytes(HashFormat::Sha1, &pack.mods[0].data),
            ),
            &warden_instance::FileOrigin::curseforge(238_222, 5_101_366),
        )
        .unwrap()
        .unwrap();
    let instance = dirs(&dir.path().join("instancia"));
    // Sem cliente da CurseForge e sem rede: funciona (SPEC T13, sem internet).
    let report = materialize_ok(
        &sources,
        &pack_dir,
        &instance,
        &MaterializeOptions::default(),
    )
    .await;
    assert_eq!((report.written, report.downloaded), (1, 0));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn lado_desconhecido_e_metafile_quebrado_viram_falha_do_item() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = TestPack::default().with_mod(TestMod::new("ok"));
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    // Metafile com lado desconhecido e outro quebrado, entrando no índice.
    write(
        &pack_dir,
        "mods/estranho.pw.toml",
        b"name = \"Estranho\"\nfilename = \"e.jar\"\nside = \"ambos\"\n\n[download]\nurl = \"https://x/e.jar\"\nhash-format = \"sha1\"\nhash = \"00\"\n",
    );
    write(&pack_dir, "mods/quebrado.pw.toml", b"name = ");
    let mut index = fs::read_to_string(pack_dir.join("index.toml")).unwrap();
    index.push_str("\n[[files]]\nfile = \"mods/estranho.pw.toml\"\nhash = \"\"\nmetafile = true\n");
    index.push_str("\n[[files]]\nfile = \"mods/quebrado.pw.toml\"\nhash = \"\"\nmetafile = true\n");
    fs::write(pack_dir.join("index.toml"), index).unwrap();
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let error = incomplete(&sources, &pack_dir, &instance).await;
    let Error::Incomplete { items } = &error else {
        panic!("{error:?}");
    };
    let mut reasons: Vec<(&str, bool)> = items
        .iter()
        .map(|item| {
            (
                item.path.as_str(),
                matches!(item.reason, FailureReason::UnknownSide { .. }),
            )
        })
        .collect();
    reasons.sort_unstable();
    assert_eq!(
        reasons,
        [
            ("mods/estranho.pw.toml", true),
            ("mods/quebrado.pw.toml", false)
        ]
    );
    assert!(instance.game_dir.join("mods/ok-1.0.jar").exists());
}

#[tokio::test]
async fn pack_sem_pack_toml_e_erro_de_leitura() {
    let dir = temp_dir();
    let sources = sources(&dir.path().join("cache"), None);
    let error = materialize(
        &sources,
        &dir.path().join("nao-existe"),
        &dirs(&dir.path().join("instancia")),
        &MaterializeOptions::default(),
        &NoProgress,
        &CancellationToken::new(),
    )
    .await
    .unwrap_err();
    assert!(matches!(error, Error::Pack(_)), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn duas_instancias_ao_mesmo_tempo_baixam_cada_arquivo_uma_vez() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = TestPack::default()
        .with_mod(TestMod::new("a"))
        .with_mod(TestMod::new("b"));
    for test_mod in &pack.mods {
        Mock::given(method("GET"))
            .and(path(test_mod.served_path()))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(test_mod.data.clone())
                    .set_delay(Duration::from_millis(300)),
            )
            .mount(&server)
            .await;
    }
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let one = dirs(&dir.path().join("um"));
    let two = dirs(&dir.path().join("dois"));
    let options = MaterializeOptions::default();
    let (first, second) = tokio::join!(
        materialize_ok(&sources, &pack_dir, &one, &options),
        materialize_ok(&sources, &pack_dir, &two, &options),
    );
    assert_eq!(
        first.downloaded + second.downloaded,
        2,
        "{first:?} {second:?}"
    );
    assert_eq!(requests(&server).await, 2);
    assert_eq!(tree(&one.game_dir), tree(&two.game_dir));
    assert_eq!(tree(&one.game_dir).len(), 3);
}

/// Um pack servido pelo servidor simulado e uma instância, para a materialização em duas
/// partes. As passadas usam as opções padrão ([`OnModified::Pause`]).
struct InParts {
    dir: tempfile::TempDir,
    server: MockServer,
    sources: Sources,
    instance: InstanceDirs,
    fetched: FetchedFiles,
}

impl InParts {
    async fn new(pack: &TestPack) -> Self {
        let dir = temp_dir();
        let server = MockServer::start().await;
        let parts = Self {
            sources: sources(&dir.path().join("cache"), None),
            instance: dirs(&dir.path().join("instancia")),
            fetched: FetchedFiles::default(),
            dir,
            server,
        };
        parts.set_pack(pack);
        parts
    }

    fn pack_dir(&self) -> std::path::PathBuf {
        self.dir.path().join("pack")
    }

    fn set_pack(&self, pack: &TestPack) {
        pack.write_to(&self.pack_dir(), &self.server.uri());
    }

    async fn pass(&self) -> CopyOutcome {
        copy_cached(
            &self.sources,
            &self.pack_dir(),
            &self.instance,
            &MaterializeOptions::default(),
            &self.fetched,
        )
        .await
    }

    async fn missing(&self) -> MissingFiles {
        match self.pass().await {
            CopyOutcome::Missing(missing) => missing,
            other => panic!("deveria faltar arquivo: {other:?}"),
        }
    }

    async fn done(&self) -> Report {
        match self.pass().await {
            CopyOutcome::Done(report) => report,
            other => panic!("a passada deveria copiar: {other:?}"),
        }
    }

    async fn fetch(&mut self, missing: &MissingFiles) {
        fetch(&self.sources, missing, &mut self.fetched).await;
    }

    /// Tudo o que a materialização pode mexer: arquivos com as datas, e o manifesto.
    fn snapshot(&self) -> (Vec<(String, std::time::SystemTime)>, Option<String>) {
        (
            mtimes(&self.instance.game_dir),
            fs::read_to_string(self.instance.state_dir.join(MANIFEST_FILE)).ok(),
        )
    }

    fn installed(&self, relative: &str) -> bool {
        self.instance.game_dir.join(relative).exists()
    }
}

fn paths(missing: &MissingFiles) -> Vec<&str> {
    missing.index_paths().collect()
}

#[tokio::test]
async fn em_partes_a_passada_que_acha_falta_nao_mexe_na_instancia() {
    let pack = sample_pack();
    let mut parts = InParts::new(&pack).await;
    pack.serve(&parts.server).await;
    let missing = parts.missing().await;
    assert_eq!(
        paths(&missing),
        ["mods/lithium.pw.toml", "mods/sodium.pw.toml"]
    );
    assert_eq!(parts.snapshot(), (Vec::new(), None));
    assert_eq!(requests(&parts.server).await, 0, "a cópia usou a rede");

    parts.fetch(&missing).await;
    let report = parts.done().await;
    assert!(report.is_complete(), "{report:?}");
    assert_eq!((report.written, report.downloaded), (4, 2), "{report:?}");

    // Numa instância já copiada: um mod sai, um muda e uma config muda. Enquanto o mod novo não
    // está no cache, nem o que saiu é apagado nem a config é copiada.
    let updated = pack
        .without_mod("mods/sodium.pw.toml")
        .replace_mod(TestMod::new("lithium").version("2.0"))
        .with_file("options.txt", "renderDistance:20\n");
    updated.serve(&parts.server).await;
    parts.set_pack(&updated);
    // Resto de uma cópia interrompida: também só sai quando nada mais falta.
    write(&parts.instance.game_dir, "options.txt.warden-tmp", b"rest");
    let before = parts.snapshot();
    let requests_before = requests(&parts.server).await;
    let missing = parts.missing().await;
    assert_eq!(paths(&missing), ["mods/lithium.pw.toml"]);
    assert_eq!(parts.snapshot(), before, "a instância mudou");
    assert_eq!(requests(&parts.server).await, requests_before);

    parts.fetch(&missing).await;
    let report = parts.done().await;
    assert_eq!(
        (report.written, report.removed, report.downloaded),
        (2, 2, 1),
        "{report:?}"
    );
    assert!(parts.installed("mods/lithium-2.0.jar"));
    assert!(!parts.installed("options.txt.warden-tmp"));
}

#[tokio::test]
async fn em_partes_com_tudo_no_cache_termina_numa_passada() {
    let pack = sample_pack();
    let parts = InParts::new(&pack).await;
    pack.serve(&parts.server).await;
    let other = dirs(&parts.dir.path().join("outra"));
    let options = MaterializeOptions::default();
    materialize_ok(&parts.sources, &parts.pack_dir(), &other, &options).await;
    let before = requests(&parts.server).await;

    let report = parts.done().await;
    assert!(report.is_complete(), "{report:?}");
    assert_eq!((report.written, report.downloaded), (4, 0), "{report:?}");
    assert_eq!(requests(&parts.server).await, before);
    assert_eq!(tree(&parts.instance.game_dir), tree(&other.game_dir));
}

#[tokio::test]
async fn em_partes_falha_parcial_copia_o_resto_e_grava_o_manifesto() {
    // Só o sodium é servido; o lithium dá 404.
    let pack = sample_pack();
    let mut parts = InParts::new(&pack).await;
    pack.clone()
        .without_mod("mods/lithium.pw.toml")
        .serve(&parts.server)
        .await;
    let missing = parts.missing().await;
    parts.fetch(&missing).await;
    let report = parts.done().await;
    assert_eq!((report.written, report.downloaded), (3, 1), "{report:?}");
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].path, "mods/lithium.pw.toml");
    assert!(matches!(
        report.failed[0].reason,
        FailureReason::DownloadFailed {
            retryable: false,
            ..
        }
    ));
    assert!(report.manifest_written);
    let manifest = Manifest::load(&parts.instance.state_dir).unwrap();
    assert!(manifest.files.contains_key("mods/sodium-1.0.jar"));
    assert!(!manifest.files.contains_key("mods/lithium-1.0.jar"));

    // O que já foi respondido, com sucesso ou não, não é pedido de novo.
    let before = requests(&parts.server).await;
    parts.fetch(&missing).await;
    assert_eq!(requests(&parts.server).await, before);
}

#[tokio::test]
async fn em_partes_arquivo_obtido_que_sumiu_do_cache_vira_falha() {
    let pack = TestPack::default().with_mod(TestMod::new("lithium"));
    let mut parts = InParts::new(&pack).await;
    pack.serve(&parts.server).await;
    let missing = parts.missing().await;
    parts.fetch(&missing).await;
    let sha256 = hash_bytes(HashFormat::Sha256, &pack.mods[0].data);
    fs::remove_file(parts.sources.cache.file_path(&sha256)).unwrap();

    let report = parts.done().await;
    assert_eq!((report.written, report.downloaded), (0, 0), "{report:?}");
    assert!(
        matches!(&report.failed[..], [item]
            if matches!(item.reason, FailureReason::DownloadFailed { retryable: true, .. })),
        "{report:?}"
    );
}

#[tokio::test]
async fn em_partes_a_revisao_vem_antes_de_qualquer_download() {
    let pack = sample_pack();
    let mut parts = InParts::new(&pack).await;
    pack.serve(&parts.server).await;
    let missing = parts.missing().await;
    parts.fetch(&missing).await;
    parts.done().await;

    // O jogo mudou um arquivo e o pack ganhou um mod que não está no cache.
    write(
        &parts.instance.game_dir,
        "options.txt",
        b"renderDistance:12\n",
    );
    parts.set_pack(&pack.with_mod(TestMod::new("novo")));
    let before = requests(&parts.server).await;
    let outcome = parts.pass().await;
    assert!(
        matches!(&outcome, CopyOutcome::NeedsReview(files)
            if files.len() == 1 && files[0].path == "options.txt"),
        "{outcome:?}"
    );
    assert_eq!(requests(&parts.server).await, before);
}

#[tokio::test]
async fn em_partes_arquivo_editado_durante_a_busca_e_percebido_na_volta() {
    let pack = sample_pack();
    let mut parts = InParts::new(&pack).await;
    pack.serve(&parts.server).await;
    let missing = parts.missing().await;
    parts.fetch(&missing).await;
    parts.done().await;

    let updated = pack.with_mod(TestMod::new("novo"));
    updated.serve(&parts.server).await;
    parts.set_pack(&updated);
    let missing = parts.missing().await;
    parts.fetch(&missing).await;
    // Entre as passadas, o jogo mudou uma config da instância e a pessoa editou outra no pack.
    write(
        &parts.instance.game_dir,
        "options.txt",
        b"renderDistance:12\n",
    );
    let config = "config/sodium-options.json";
    write(&parts.pack_dir(), config, b"{\"quality\": 5}\n");
    let outcome = parts.pass().await;
    assert!(
        matches!(&outcome, CopyOutcome::NeedsReview(files)
            if files.len() == 1 && files[0].path == "options.txt"),
        "{outcome:?}"
    );

    // Com a mudança do jogo desfeita, a edição do pack chega à instância.
    write(
        &parts.instance.game_dir,
        "options.txt",
        b"renderDistance:8\n",
    );
    let report = parts.done().await;
    assert_eq!((report.written, report.downloaded), (2, 1), "{report:?}");
    assert_eq!(report.stale_index, [config]);
    assert_eq!(
        fs::read(parts.instance.game_dir.join(config)).unwrap(),
        b"{\"quality\": 5}\n"
    );
}

#[tokio::test]
async fn em_partes_hash_que_mudou_ignora_o_que_foi_buscado_antes() {
    // A primeira versão dá 404: a resposta guardada é uma falha.
    let old = TestMod::new("lithium");
    let pack = TestPack::default().with_mod(old.clone());
    let mut parts = InParts::new(&pack).await;
    let missing = parts.missing().await;
    parts.fetch(&missing).await;

    // O pack passou a pedir outro conteúdo no mesmo item e no mesmo endereço.
    let mut fixed = old;
    fixed.data = b"conteudo corrigido".to_vec();
    let pack = TestPack::default().with_mod(fixed);
    parts.set_pack(&pack);
    parts.server.reset().await;
    pack.serve(&parts.server).await;
    let missing = parts.missing().await;
    assert_eq!(paths(&missing), ["mods/lithium.pw.toml"]);
    parts.fetch(&missing).await;
    let report = parts.done().await;
    assert!(report.is_complete(), "{report:?}");
    assert_eq!((report.written, report.downloaded), (1, 1), "{report:?}");
}

#[tokio::test]
async fn em_partes_bloqueado_da_curseforge_chega_ao_relatorio() {
    let pack = curseforge_pack();
    let mut parts = InParts::new(&pack).await;
    mount_curseforge(&parts.server, &pack).await;
    pack.serve(&parts.server).await;
    parts.sources.curseforge = Some(curseforge(&parts.server, Some(KEY)));
    let missing = parts.missing().await;
    assert_eq!(paths(&missing).len(), 3);
    assert_eq!(requests(&parts.server).await, 0);
    parts.fetch(&missing).await;
    let report = parts.done().await;
    assert_eq!((report.written, report.downloaded), (2, 2), "{report:?}");
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(report.blocked.len(), 1, "{report:?}");
    let blocked = &report.blocked[0];
    assert_eq!(blocked.metafile, "mods/entityculling.pw.toml");
    assert_eq!(blocked.file_name, "entityculling-1.0.jar");
    assert_eq!((blocked.project_id, blocked.file_id), (448_233, 6_000_001));
    assert_eq!(
        blocked.page_url.as_deref(),
        Some("https://www.curseforge.com/minecraft/mc-mods/entityculling/files/6000001")
    );

    // Escolhido à mão (T20), entra pelo cache, mesmo com a resposta antiga ainda guardada.
    let chosen = parts.dir.path().join("baixado.jar");
    fs::write(&chosen, &pack.mods[1].data).unwrap();
    accept_manual_file(&parts.sources.cache, blocked, &chosen).unwrap();
    let report = parts.done().await;
    assert!(report.is_complete(), "{report:?}");
    assert_eq!((report.written, report.downloaded), (1, 0), "{report:?}");
}

#[tokio::test]
async fn em_partes_endereco_invalido_e_falha_do_item_sem_busca() {
    let mut broken = TestMod::new("quebrado");
    broken.url = Some("isto nao e um endereco".to_owned());
    let pack = TestPack::default()
        .with_mod(broken)
        .with_file("options.txt", "renderDistance:8\n");
    let parts = InParts::new(&pack).await;
    let report = parts.done().await;
    assert_eq!(report.written, 1, "{report:?}");
    assert!(
        matches!(&report.failed[..], [item]
            if matches!(item.reason, FailureReason::InvalidMetafile { .. })),
        "{report:?}"
    );
}

#[tokio::test]
async fn em_partes_busca_cancelada_devolve_cancelado() {
    let pack = sample_pack();
    let parts = InParts::new(&pack).await;
    pack.serve(&parts.server).await;
    let missing = parts.missing().await;
    let cancel = CancellationToken::new();
    cancel.cancel();
    let error = fetch_missing(
        &parts.sources,
        &missing,
        &mut FetchedFiles::default(),
        &cancel,
    )
    .await
    .unwrap_err();
    assert!(matches!(error, Error::Cancelled), "{error:?}");
    assert_eq!(requests(&parts.server).await, 0);
}

/// instance-7: um arquivo do cache que estragou sem mudar de tamanho nunca chega à instância,
/// sai do cache e volta da internet na tentativa seguinte. Dois itens com o mesmo arquivo do
/// cache falham os dois, e os dois se recuperam.
#[tokio::test]
async fn arquivo_estragado_no_cache_e_baixado_de_novo_na_tentativa_seguinte() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let original = TestMod::new("a");
    let mut twin = TestMod::new("b").hash(HashFormat::Sha512);
    twin.data.clone_from(&original.data);
    let pack = TestPack::default()
        .with_mod(original)
        .with_mod(twin)
        .with_file("options.txt", "renderDistance:8\n");
    pack.serve(&server).await;
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let sources = sources(&dir.path().join("cache"), None);
    let options = MaterializeOptions::default();
    let good = dirs(&dir.path().join("antes"));
    materialize_ok(&sources, &pack_dir, &good, &options).await;
    let before = requests(&server).await;

    let data = &pack.mods[0].data;
    let cached = sources
        .cache
        .file_path(&hash_bytes(HashFormat::Sha256, data));
    fs::write(&cached, vec![0_u8; data.len()]).unwrap();

    let instance = dirs(&dir.path().join("depois"));
    let error = incomplete(&sources, &pack_dir, &instance).await;
    let Error::Incomplete { items } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(items.len(), 2, "{error:?}");
    assert!(error.retryable(), "{error:?}");
    let files: Vec<String> = tree(&instance.game_dir)
        .into_keys()
        .filter(|path| !path.ends_with('/'))
        .collect();
    assert_eq!(files, ["options.txt"]);
    assert!(!cached.exists(), "o arquivo estragado ficou no cache");

    let again = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert!(again.is_complete(), "{again:?}");
    assert!(requests(&server).await > before, "{again:?}");
    assert_eq!(tree(&instance.game_dir), tree(&good.game_dir));
}

/// Um arquivo do próprio pack com o índice desatualizado nunca é apagado do pack.
#[tokio::test]
async fn arquivo_do_pack_que_nao_confere_com_o_indice_continua_no_pack() {
    let local = LocalPack::copied().await;
    local.edit("options.txt", "renderDistance:9\n");
    let report = local.copy().await;
    assert_eq!(report.stale_index, ["options.txt"]);
    assert_eq!(
        fs::read_to_string(local.dir.path().join("pack/options.txt")).unwrap(),
        "renderDistance:9\n"
    );
}

/// instance-8 e t-rede-6: cada operação do app abre o seu cache na mesma pasta; mesmo assim,
/// cada arquivo é baixado uma vez só.
#[tokio::test(flavor = "multi_thread")]
async fn dois_caches_na_mesma_pasta_baixam_cada_arquivo_uma_vez() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let pack = TestPack::default()
        .with_mod(TestMod::new("a"))
        .with_mod(TestMod::new("b"));
    for test_mod in &pack.mods {
        Mock::given(method("GET"))
            .and(path(test_mod.served_path()))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(test_mod.data.clone())
                    .set_delay(Duration::from_millis(300)),
            )
            .mount(&server)
            .await;
    }
    let pack_dir = dir.path().join("pack");
    pack.write_to(&pack_dir, &server.uri());
    let cache_dir = dir.path().join("cache");
    let (test, export) = (sources(&cache_dir, None), sources(&cache_dir, None));
    let one = dirs(&dir.path().join("um"));
    let two = dirs(&dir.path().join("dois"));
    let options = MaterializeOptions::default();
    let (first, second) = tokio::join!(
        materialize_ok(&test, &pack_dir, &one, &options),
        materialize_ok(&export, &pack_dir, &two, &options),
    );
    assert!(
        first.is_complete() && second.is_complete(),
        "{first:?} {second:?}"
    );
    assert_eq!(requests(&server).await, 2);
    assert_eq!(first.downloaded + second.downloaded, 2);
    assert_eq!(tree(&one.game_dir), tree(&two.game_dir));
    assert_eq!(tree(&one.game_dir).len(), 3);
}

/// Quem espera o download de outra operação também pode ser cancelado (CA-T22-01).
#[tokio::test]
async fn cancelar_vale_enquanto_espera_o_download_de_outra_operacao() {
    let dir = temp_dir();
    let server = MockServer::start().await;
    let test_mod = TestMod::new("lento");
    let asked = Arc::new(Notify::new());
    let seen = Arc::clone(&asked);
    Mock::given(method("GET"))
        .respond_with(move |_: &wiremock::Request| {
            seen.notify_one();
            ResponseTemplate::new(200).set_delay(Duration::from_secs(60))
        })
        .mount(&server)
        .await;
    let sources = sources(&dir.path().join("cache"), None);
    let url = format!("{}{}", server.uri(), test_mod.served_path());
    let sha1 = hash_bytes(HashFormat::Sha1, &test_mod.data);
    let request = || {
        let mut request =
            DownloadRequest::new(Url::parse(&url).unwrap(), std::path::PathBuf::new());
        request
            .expected_hashes
            .push(ExpectedHash::new(HashFormat::Sha1, &sha1));
        request
    };
    let origin = FileOrigin::url(&url);
    let cancel = CancellationToken::new();
    let first = sources
        .cache
        .download(&sources.http, request(), &origin, &NoProgress, None);
    let waiting = async {
        asked.notified().await;
        let second = sources.cache.download(
            &sources.http,
            request(),
            &origin,
            &NoProgress,
            Some(&cancel),
        );
        // O `join` consulta o segundo download (que passa a esperar o primeiro) e só então
        // cancela.
        let (result, ()) = tokio::join!(biased; second, async { cancel.cancel() });
        result
    };
    let result = tokio::select! {
        result = tokio::time::timeout(Duration::from_secs(10), waiting) => result,
        first = first => panic!("o primeiro download não deveria terminar: {first:?}"),
    };
    assert!(
        matches!(
            result,
            Ok(Err(
                Error::Cancelled | Error::Http(warden_http::Error::Cancelled)
            ))
        ),
        "{result:?}"
    );
}

/// Pack só com `count` arquivos próprios, com o tamanho dado.
fn files_pack(count: usize, size: usize) -> TestPack {
    (0..count).fold(TestPack::default(), |pack, n| {
        let contents = format!("{n:04}").repeat(size / 4);
        pack.with_file(&format!("config/{n:03}.txt"), &contents)
    })
}

/// instance-9: as cópias andam ao mesmo tempo. O primeiro arquivo do pack só termina de ser lido
/// depois que o segundo foi copiado (os dois são canais nomeados, que esperam quem escreve).
#[cfg(unix)]
#[tokio::test]
async fn arquivos_do_pack_sao_copiados_ao_mesmo_tempo() {
    let dir = temp_dir();
    let pack_dir = dir.path().join("pack");
    files_pack(2, 8).write_to(&pack_dir, "http://sem-rede.invalid");
    let pipes = ["000", "001"].map(|name| pack_dir.join(format!("config/{name}.txt")));
    for pipe in &pipes {
        fs::remove_file(pipe).unwrap();
        let made = std::process::Command::new("mkfifo").arg(pipe).status();
        assert!(made.unwrap().success());
    }
    let [first, second] = pipes;
    let (sender, receiver) = std::sync::mpsc::channel();
    let feed_second = std::thread::spawn(move || {
        fs::write(second, "00010001").unwrap();
        // Sem ninguém esperando, o prazo já passou, e o teste falha pela outra ponta.
        let _ = sender.send(());
    });
    let feed_first = std::thread::spawn(move || {
        // Uma cópia por vez nunca chega ao segundo: o limite só evita o teste preso.
        let together = receiver.recv_timeout(Duration::from_secs(10)).is_ok();
        fs::write(first, "00000000").unwrap();
        together
    });
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert!(report.is_complete() && report.written == 2, "{report:?}");
    feed_second.join().unwrap();
    assert!(feed_first.join().unwrap(), "uma cópia esperou a outra");
}

/// Dois arquivos que só diferem nas maiúsculas são o mesmo no Windows, com o mesmo temporário: a
/// cópia do segundo só começa depois da do primeiro. O primeiro é um canal nomeado, que segura a
/// cópia enquanto o teste conta as tarefas.
#[cfg(unix)]
#[tokio::test]
async fn arquivos_que_so_diferem_nas_maiusculas_nao_sao_copiados_juntos() {
    let dir = temp_dir();
    let pack_dir = dir.path().join("pack");
    TestPack::default()
        .with_file("config/A.txt", "um")
        .with_file("config/a.txt", "dois")
        .write_to(&pack_dir, "http://sem-rede.invalid");
    let pipe = pack_dir.join("config/A.txt");
    fs::remove_file(&pipe).unwrap();
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    let reading = Arc::new(Notify::new());
    let opened = Arc::clone(&reading);
    let (release, released) = std::sync::mpsc::channel::<()>();
    let feed = std::thread::spawn(move || {
        // Só abre quando a cópia já está lendo do outro lado.
        let mut file = fs::OpenOptions::new().write(true).open(pipe).unwrap();
        opened.notify_one();
        let _ = released.recv();
        std::io::Write::write_all(&mut file, b"um").unwrap();
    });
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    // As cópias são as únicas tarefas do executor, que roda numa thread só: esta contagem vem
    // depois de todas as que podiam começar.
    let (report, copying) = tokio::join!(
        materialize_ok(&sources, &pack_dir, &instance, &options),
        async {
            reading.notified().await;
            let copying = tokio::runtime::Handle::current()
                .metrics()
                .num_alive_tasks();
            release.send(()).unwrap();
            copying
        }
    );
    feed.join().unwrap();
    assert_eq!(copying, 1, "o segundo arquivo não esperou o primeiro");
    assert!(report.is_complete() && report.written == 2, "{report:?}");
}

/// O app materializa dentro de tarefas que mudam de thread (`tokio::spawn`, comandos do Tauri): o
/// futuro das duas entradas precisa ser `Send`. O defeito aparece ao compilar.
#[tokio::test]
async fn materializar_funciona_dentro_de_uma_tarefa() {
    let dir = temp_dir();
    let pack_dir = dir.path().join("pack");
    files_pack(2, 8).write_to(&pack_dir, "http://sem-rede.invalid");
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let task = tokio::spawn(async move {
        let options = MaterializeOptions::default();
        let cancel = CancellationToken::new();
        let progress: &dyn ProgressSink = &NoProgress;
        let first =
            materialize(&sources, &pack_dir, &instance, &options, progress, &cancel).await?;
        let second = materialize_cached(
            &sources.cache,
            &pack_dir,
            &instance,
            &options,
            &FetchedFiles::default(),
            progress,
            &cancel,
        )
        .await?;
        Ok::<_, Error>((first, second))
    });
    let (first, second) = task.await.unwrap().unwrap();
    assert!(
        matches!(&first, Outcome::Done(report) if report.written == 2),
        "{first:?}"
    );
    assert!(
        matches!(&second, CopyOutcome::Done(report) if report.unchanged == 2),
        "{second:?}"
    );
}

/// As cópias terminam fora de ordem, mas o relatório segue a ordem dos itens.
#[tokio::test]
async fn relatorio_da_copia_segue_a_ordem_dos_itens() {
    let dir = temp_dir();
    let pack_dir = dir.path().join("pack");
    files_pack(24, 4096).write_to(&pack_dir, "http://sem-rede.invalid");
    let names: Vec<String> = (0..24).map(|n| format!("config/{n:03}.txt")).collect();
    let (missing, edited) = names.split_at(12);
    for name in missing {
        fs::remove_file(pack_dir.join(name)).unwrap();
    }
    for name in edited {
        fs::write(pack_dir.join(name), "editado").unwrap();
    }
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    let failed: Vec<&str> = report
        .failed
        .iter()
        .map(|item| item.path.as_str())
        .collect();
    assert_eq!(failed, missing);
    assert_eq!(report.stale_index, edited);
}

/// Cancela quando a terceira cópia termina.
struct CancelAtThird(CancellationToken);

impl ProgressSink for CancelAtThird {
    fn stage(&self, _stage: &str, _label_key: &str) {}

    fn progress(&self, progress: Progress) {
        if progress.current >= 3 {
            self.0.cancel();
        }
    }
}

/// CA-T22-01 com várias cópias em andamento: ao cancelar, nenhuma continua depois da volta, e o
/// manifesto tem exatamente o que chegou à instância.
#[tokio::test]
async fn cancelar_no_meio_da_copia_deixa_o_manifesto_igual_a_instancia() {
    let dir = temp_dir();
    let pack_dir = dir.path().join("pack");
    files_pack(40, 1024 * 1024).write_to(&pack_dir, "http://sem-rede.invalid");
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let options = MaterializeOptions::default();
    let cancel = CancellationToken::new();
    let progress = CancelAtThird(cancel.clone());
    let result = materialize(&sources, &pack_dir, &instance, &options, &progress, &cancel).await;
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");

    let files: Vec<String> = tree(&instance.game_dir)
        .into_keys()
        .filter(|path| !path.ends_with('/'))
        .collect();
    let manifest = Manifest::load(&instance.state_dir).unwrap();
    let recorded: Vec<String> = manifest.files.into_keys().collect();
    assert_eq!(files, recorded);
    assert!((3..40).contains(&files.len()), "{files:?}");

    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert_eq!(report.unchanged as usize, files.len(), "{report:?}");
    assert!(report.is_complete());
}

/// O que a versão 1.1.2 deixava ao marcar `path` como pessoal e desmarcar: a cópia guardada saía,
/// a pasta dela e o `personal.json` ficavam, e o manifesto da instância não mudava.
fn unmarked_in_1_1_2(personal_dir: &Path, path: &str) -> PersonalConfigs {
    let mut personal = PersonalConfigs::load(personal_dir).unwrap();
    personal.mark(path).unwrap();
    personal.store(path, b"a = 1\n").unwrap();
    personal.unmark(path).unwrap();
    personal
}

/// pa-28: a config desmarcada na 1.1.2 está no manifesto e fora do pack. O primeiro teste a deixa na
/// instância; o que não tem rastro, e o que sai do pack depois, é apagado como sempre.
#[tokio::test]
async fn config_desmarcada_na_1_1_2_fica_no_primeiro_teste() {
    let dir = temp_dir();
    let pack_dir = dir.path().join("pack");
    let write_pack = |files: &[&str]| {
        let _ = fs::remove_dir_all(&pack_dir);
        files
            .iter()
            .fold(TestPack::default(), |pack, file| {
                pack.with_file(file, "a = 1\n")
            })
            .write_to(&pack_dir, "http://sem-rede.invalid");
    };
    write_pack(&["config/create.toml", "config/outra.toml", "kubejs/velho.js"]);
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    let without = MaterializeOptions::default();
    materialize_ok(&sources, &pack_dir, &instance, &without).await;
    // Quem não informa as configs pessoais não gasta a conferência.
    assert!(
        !Manifest::load(&instance.state_dir)
            .unwrap()
            .unmarked_checked
    );

    let personal = unmarked_in_1_1_2(&dir.path().join("personal"), "config/create.toml");
    write_pack(&["config/outra.toml"]);
    let options = MaterializeOptions {
        unmarked: Some(personal),
        ..MaterializeOptions::default()
    };
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    let game = |path: &str| instance.game_dir.join(path);
    assert!(game("config/create.toml").is_file(), "{report:?}");
    assert_eq!(report.kept_unmarked, ["config/create.toml"]);
    assert!(!game("kubejs/velho.js").exists());
    assert_eq!(report.removed, 1);
    let manifest = Manifest::load(&instance.state_dir).unwrap();
    assert!(manifest.unmarked_checked);
    assert_eq!(manifest.schema_version, 1);
    assert_eq!(
        manifest.files.keys().collect::<Vec<_>>(),
        ["config/outra.toml"]
    );

    // Uma vez só: a que sai do pack agora está na mesma pasta e é apagada.
    write_pack(&[]);
    let report = materialize_ok(&sources, &pack_dir, &instance, &options).await;
    assert!(!game("config/outra.toml").exists());
    assert_eq!((report.removed, report.kept_unmarked), (1, Vec::new()));
    assert!(game("config/create.toml").is_file());
}

/// pa-28: a cópia que para e pede revisão de outro arquivo não gasta a conferência, e a config
/// desmarcada que mudou no teste não entra na pergunta.
#[tokio::test]
async fn revisao_pendente_nao_gasta_a_conferencia_da_config_desmarcada() {
    let dir = temp_dir();
    let pack_dir = dir.path().join("pack");
    TestPack::default()
        .with_file("config/create.toml", "a = 1\n")
        .with_file("config/outra.toml", "a = 1\n")
        .write_to(&pack_dir, "http://sem-rede.invalid");
    let sources = sources(&dir.path().join("cache"), None);
    let instance = dirs(&dir.path().join("instancia"));
    materialize_ok(
        &sources,
        &pack_dir,
        &instance,
        &MaterializeOptions::default(),
    )
    .await;
    let personal = unmarked_in_1_1_2(&dir.path().join("personal"), "config/create.toml");
    fs::remove_file(pack_dir.join("config/create.toml")).unwrap();
    TestPack::default()
        .with_file("config/outra.toml", "a = 20\n")
        .write_to(&pack_dir, "http://sem-rede.invalid");
    for path in ["config/create.toml", "config/outra.toml"] {
        fs::write(instance.game_dir.join(path), "a = 300\n").unwrap();
    }

    let mut options = MaterializeOptions {
        unmarked: Some(personal),
        ..MaterializeOptions::default()
    };
    let fetched = FetchedFiles::default();
    let outcome = copy_cached(&sources, &pack_dir, &instance, &options, &fetched).await;
    let CopyOutcome::NeedsReview(modified) = outcome else {
        panic!("devia pedir revisão: {outcome:?}");
    };
    let asked: Vec<&str> = modified.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(asked, ["config/outra.toml"]);

    options.on_modified = OnModified::Overwrite;
    let outcome = copy_cached(&sources, &pack_dir, &instance, &options, &fetched).await;
    assert!(
        matches!(&outcome, CopyOutcome::Done(report) if report.kept_unmarked.len() == 1),
        "{outcome:?}"
    );
    let read = |path: &str| fs::read_to_string(instance.game_dir.join(path)).unwrap();
    assert_eq!(read("config/create.toml"), "a = 300\n");
    assert_eq!(read("config/outra.toml"), "a = 20\n");
}
