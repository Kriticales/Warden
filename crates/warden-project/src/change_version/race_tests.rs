//! O pack que muda enquanto "Trocar de versão" consulta a loja (ADR-0078; revisão de 24/12/2026).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use warden_packwiz::{
    CurseForgeFile, HashFormat, IndexEntry, Loader, Metafile, ModOption, ModrinthFile, PackIndex,
    PackManifest, Side,
};

use super::*;
use crate::add::SourceFile;
use crate::search::ProjectKind;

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

fn metafile(project: &str, version: &str) -> Metafile {
    Metafile::modrinth(
        &ModrinthFile {
            title: project.into(),
            project_id: project.into(),
            version_id: version.into(),
            filename: format!("{project}-{version}.jar"),
            url: format!("https://cdn.modrinth.com/data/{project}/{version}.jar"),
            hash_format: HashFormat::Sha512,
            hash: "ab".repeat(64),
        },
        Side::Both,
    )
}

/// O Modrinth simulado, com qualquer versão de `ALFA`. `edit` muda o pack quando as versões são
/// pedidas.
struct Shop {
    calls: Arc<AtomicUsize>,
    edit: Box<dyn Fn() + Send + Sync>,
}

#[async_trait::async_trait]
impl AddSource for Shop {
    fn id(&self) -> SourceId {
        SourceId::Modrinth
    }

    async fn projects(&self, ids: &[String], _: &CancellationToken) -> Result<Vec<SourceProject>> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok(ids
            .iter()
            .map(|id| SourceProject {
                source: SourceId::Modrinth,
                id: id.clone(),
                slug: id.to_lowercase(),
                title: id.clone(),
                summary: String::new(),
                kind: Some(ProjectKind::Mod),
                icon_url: None,
                side: None,
            })
            .collect())
    }

    async fn compatible_versions(
        &self,
        _: &SourceProject,
        _: &PackTarget,
        _: &CancellationToken,
    ) -> Result<Vec<SourceVersion>> {
        Ok(Vec::new())
    }

    async fn versions(&self, ids: &[String], _: &CancellationToken) -> Result<Vec<SourceVersion>> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        (self.edit)();
        Ok(ids
            .iter()
            .map(|id| SourceVersion {
                source: SourceId::Modrinth,
                id: id.clone(),
                project_id: "ALFA".into(),
                number: id.clone(),
                channel: VersionChannel::Release,
                published: String::new(),
                game_versions: vec!["1.20.1".into()],
                loaders: vec!["fabric".into()],
                file: Some(SourceFile {
                    name: format!("{id}.jar"),
                    url: String::new(),
                    sha1: None,
                    sha512: None,
                }),
                side: SideChoice::Both,
                side_note: None,
                dependencies: Vec::new(),
            })
            .collect())
    }

    async fn versions_by_sha1(
        &self,
        _: &[String],
        _: &CancellationToken,
    ) -> Result<HashMap<String, SourceVersion>> {
        Ok(HashMap::new())
    }

    fn metafile(
        &self,
        project: &SourceProject,
        version: &SourceVersion,
        _: SideChoice,
    ) -> Result<Metafile> {
        Ok(metafile(&project.id, &version.id))
    }
}

fn save(root: &Path, path: &str, metafile: &Metafile) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, metafile.to_toml_string()).unwrap();
}

fn read(root: &Path, path: &str) -> Option<String> {
    fs::read_to_string(root.join(path)).ok()
}

fn saved(root: &Path) -> Metafile {
    Metafile::parse(&read(root, MOD).unwrap()).unwrap().value
}

fn set_versions(root: &Path, minecraft: &str, loader: Loader) {
    let mut manifest = PackManifest::new("Pack", minecraft);
    manifest.set_loader_version(loader, "0.16.14");
    fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
}

struct Race {
    _temp: tempfile::TempDir,
    root: PathBuf,
    result: Result<VersionChanged>,
    /// Pedidos feitos à loja.
    calls: usize,
}

/// Troca `ALFA` da versão `velha` para a `nova`; `edit` muda o pack durante a consulta.
/// `expected` é a versão que o diálogo mostrou.
async fn race(binary: &Path, expected: &str, edit: impl Fn(&Path) + Send + Sync + 'static) -> Race {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("pack");
    fs::create_dir_all(&root).unwrap();
    set_versions(&root, "1.20.1", Loader::Fabric);
    save(&root, MOD, &metafile("ALFA", "velha"));
    save(&root, OTHER, &metafile("BETA", "velha"));
    let mut index = PackIndex::default();
    for path in [MOD, OTHER] {
        let mut entry = IndexEntry::new(path, "00");
        entry.metafile = true;
        index.files.push(entry);
    }
    fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
    let cli = Packwiz::new(
        binary.to_path_buf(),
        temp.path().join("cache"),
        temp.path().join("config.toml"),
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let sources = AddSources::new().with(Arc::new(Shop {
        calls: Arc::clone(&calls),
        edit: {
            let root = root.clone();
            Box::new(move || edit(&root))
        },
    }));
    let cancel = CancellationToken::new();
    let result = apply(&root, &sources, MOD, Some(expected), "nova", &cli, &cancel).await;
    Race {
        _temp: temp,
        root,
        result,
        calls: calls.load(Ordering::Relaxed),
    }
}

/// proj-atualizar-12: a edição feita durante a consulta era sobrescrita pelo arquivo de antes.
/// Mudança em outro item não atrapalha.
#[tokio::test]
async fn edicao_durante_a_consulta_continua_no_arquivo_trocado() {
    let Some(binary) = binary() else { return };
    let race = race(&binary, "velha", |root| {
        let mut edited = metafile("ALFA", "velha");
        edited.name = "Alfa do dono".into();
        edited.side = Side::Client;
        edited.pin = true;
        edited.option = Some(ModOption {
            optional: true,
            description: "Extra".into(),
            default: true,
        });
        save(root, MOD, &edited);
        save(root, OTHER, &metafile("BETA", "outra"));
    })
    .await;
    assert_eq!(race.result.as_ref().unwrap().name, "Alfa do dono");
    let saved = saved(&race.root);
    assert_eq!(saved.modrinth_ids(), Some(("ALFA", "nova")));
    assert_eq!(saved.filename, "ALFA-nova.jar");
    assert_eq!(saved.name, "Alfa do dono");
    assert_eq!(saved.side, Side::Client);
    assert!(saved.pin);
    assert!(saved.option.is_some_and(|option| option.optional));
    assert!(read(&race.root, OTHER).unwrap().contains("outra"));
}

type Edit = fn(&Path);

/// O que a troca usou mudou durante a consulta: nada é gravado.
#[tokio::test]
async fn mudanca_no_que_a_troca_usou_recusa_sem_gravar() {
    let Some(binary) = binary() else { return };
    let edits: [(&str, Edit, Code); 7] = [
        (
            "outra versão",
            |root| save(root, MOD, &metafile("ALFA", "outra")),
            Code::PackChangedMeanwhile,
        ),
        (
            "outro projeto",
            |root| save(root, MOD, &metafile("GAMA", "velha")),
            Code::PackChangedMeanwhile,
        ),
        (
            "outra loja",
            |root| {
                let file = CurseForgeFile {
                    name: "Alfa".into(),
                    project_id: 10,
                    file_id: 1,
                    filename: "alfa.jar".into(),
                    hash_format: HashFormat::Sha1,
                    hash: "1".repeat(40),
                };
                save(root, MOD, &Metafile::curseforge(&file, Side::Both));
            },
            Code::PackChangedMeanwhile,
        ),
        (
            "removido",
            |root| {
                let _ = fs::remove_file(root.join(MOD));
            },
            Code::PackChangedMeanwhile,
        ),
        (
            "Minecraft novo",
            |root| set_versions(root, "1.21.1", Loader::Fabric),
            Code::PackChangedMeanwhile,
        ),
        (
            "outro loader",
            |root| set_versions(root, "1.20.1", Loader::Forge),
            Code::PackChangedMeanwhile,
        ),
        (
            "índice ilegível",
            |root| fs::write(root.join("index.toml"), "quebrado [").unwrap(),
            Code::InvalidPack,
        ),
    ];
    let mut wrong = Vec::new();
    for (what, edit, code) in edits {
        let race = race(&binary, "velha", edit).await;
        let end = read(&race.root, MOD);
        edit(&race.root);
        let refused = race.result.as_ref().err().map(|error| error.code) == Some(code);
        if !refused || end != read(&race.root, MOD) {
            wrong.push(format!("{what}: {:?}", race.result));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Quem já está desatualizado não espera a internet para saber.
#[tokio::test]
async fn versao_que_ja_mudou_recusa_antes_da_consulta() {
    // Nada chega ao packwiz: o caminho dele não precisa existir.
    let race = race(Path::new("sem-packwiz"), "mostrada", |_| {}).await;
    assert_eq!(race.result.unwrap_err().code, Code::PackChangedExternally);
    assert_eq!(race.calls, 0);
    let before = metafile("ALFA", "velha").to_toml_string();
    assert_eq!(read(&race.root, MOD).unwrap(), before);
}
