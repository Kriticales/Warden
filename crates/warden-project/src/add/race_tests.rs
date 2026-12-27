//! O pack que muda enquanto "Adicionar" consulta as lojas (ADR-0078; revisão de 24/12/2026).

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use warden_packwiz::{
    CurseForgeFile, HashFormat, IndexEntry, Loader, ModrinthFile, PackIndex, PackManifest, Side,
};
use warden_packwiz_cli::RunContext;

use super::*;

const SAME_FILE: &str = "1111111111111111111111111111111111111111";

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

fn modrinth(project: &str, title: &str, version: &str) -> Metafile {
    Metafile::modrinth(
        &ModrinthFile {
            title: title.into(),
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

fn curseforge(project: u32, title: &str, sha1: &str) -> Metafile {
    Metafile::curseforge(
        &CurseForgeFile {
            name: title.into(),
            project_id: project,
            file_id: 1,
            filename: format!("{project}.jar"),
            hash_format: HashFormat::Sha1,
            hash: sha1.into(),
        },
        Side::Both,
    )
}

/// Um mod por link direto, sem loja.
fn link(title: &str, hash: &str) -> Metafile {
    let mut metafile = modrinth("LINK", title, "1");
    metafile.update = None;
    metafile.download.hash = hash.repeat(64);
    metafile
}

/// Uma loja simulada: cada projeto tem uma versão (`<projeto>-v`), e `edit` muda o pack quando as
/// versões são pedidas.
struct Shop {
    id: SourceId,
    /// ID, nome e SHA-1 do arquivo.
    projects: Vec<(&'static str, &'static str, &'static str)>,
    edit: Arc<dyn Fn() + Send + Sync>,
}

#[async_trait::async_trait]
impl AddSource for Shop {
    fn id(&self) -> SourceId {
        self.id
    }

    async fn projects(&self, ids: &[String], _: &CancellationToken) -> Result<Vec<SourceProject>> {
        let wanted = self
            .projects
            .iter()
            .filter(|(id, ..)| ids.contains(&(*id).into()));
        Ok(wanted
            .map(|(id, title, _)| SourceProject {
                source: self.id,
                id: (*id).into(),
                slug: title.to_lowercase(),
                title: (*title).into(),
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
        (self.edit)();
        let wanted = self
            .projects
            .iter()
            .filter(|(id, ..)| ids.contains(&format!("{id}-v")));
        Ok(wanted
            .map(|(id, _, sha1)| SourceVersion {
                source: self.id,
                id: format!("{id}-v"),
                project_id: (*id).into(),
                number: "1.0".into(),
                channel: VersionChannel::Release,
                published: String::new(),
                game_versions: vec!["1.20.1".into()],
                loaders: vec!["fabric".into()],
                file: Some(SourceFile {
                    name: format!("{id}.jar"),
                    url: String::new(),
                    sha1: Some((*sha1).into()),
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
        Ok(match self.id {
            SourceId::Modrinth => modrinth(&project.id, &project.title, &version.id),
            SourceId::Curseforge => {
                curseforge(project.id.parse().unwrap(), &project.title, SAME_FILE)
            }
        })
    }
}

fn set_minecraft(root: &Path, version: &str) {
    let mut manifest = PackManifest::new("Pack", version);
    manifest.set_loader_version(Loader::Fabric, "0.16.14");
    fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
}

/// Grava um item e o põe no índice.
fn put(root: &Path, path: &str, metafile: &Metafile) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, metafile.to_toml_string()).unwrap();
    change_index(root, |index| {
        index.files.retain(|entry| entry.file != path);
        let mut entry = IndexEntry::new(path, "00");
        entry.metafile = true;
        index.files.push(entry);
    });
}

fn take(root: &Path, path: &str) {
    fs::remove_file(root.join(path)).unwrap();
    change_index(root, |index| index.files.retain(|entry| entry.file != path));
}

fn change_index(root: &Path, edit: impl FnOnce(&mut PackIndex)) {
    let path = root.join("index.toml");
    let text = fs::read_to_string(&path).unwrap();
    let mut index = PackIndex::parse(&text).unwrap().value;
    edit(&mut index);
    fs::write(path, index.to_toml_string()).unwrap();
}

/// Todos os arquivos do pack, com o texto.
fn files(root: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for folder in ["", "mods", "shaderpacks"] {
        for entry in fs::read_dir(root.join(folder)).into_iter().flatten() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let text = fs::read_to_string(&path).unwrap();
                let relative = path.strip_prefix(root).unwrap();
                found.insert(relative.to_str().unwrap().replace('\\', "/"), text);
            }
        }
    }
    found
}

type Files = Vec<(&'static str, Metafile)>;

struct Race {
    result: Result<AddResult>,
    /// O pack logo depois da mudança e no fim.
    edited: BTreeMap<String, String>,
    end: BTreeMap<String, String>,
    /// Os arquivos de `.warden/` no fim.
    files_in_warden: BTreeMap<String, String>,
}

impl Race {
    /// Os itens de `mods/` no fim.
    fn mods(&self) -> Vec<&str> {
        self.end
            .keys()
            .filter_map(|path| path.strip_prefix("mods/"))
            .collect()
    }

    /// Recusou por mudança no pack e não gravou nada.
    fn refused(&self) -> bool {
        let code = self.result.as_ref().err().map(|error| error.code);
        code == Some(Code::PackChangedMeanwhile) && self.end == self.edited
    }
}

/// Grava o pedido num pack com `before`; `edit` muda o pack durante a consulta.
async fn race(
    binary: &Path,
    before: Files,
    items: Vec<ApplyItem>,
    edit: impl Fn(&Path) + Send + Sync + 'static,
) -> Race {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("pack");
    fs::create_dir_all(root.join("mods")).unwrap();
    set_minecraft(&root, "1.20.1");
    fs::write(
        root.join("index.toml"),
        PackIndex::default().to_toml_string(),
    )
    .unwrap();
    for (path, metafile) in &before {
        put(&root, path, metafile);
    }
    let cli = Packwiz::new(
        binary.to_path_buf(),
        temp.path().join("cache"),
        temp.path().join("config.toml"),
    );
    cli.refresh(&root, false, RunContext::new(&CancellationToken::new()))
        .await
        .unwrap();
    let edited = Arc::new(std::sync::Mutex::new(BTreeMap::new()));
    let on_versions: Arc<dyn Fn() + Send + Sync> = {
        let (root, edited) = (root.clone(), Arc::clone(&edited));
        Arc::new(move || {
            edit(&root);
            *edited.lock().unwrap() = files(&root);
        })
    };
    let sources = AddSources::new()
        .with(Arc::new(Shop {
            id: SourceId::Modrinth,
            projects: vec![("ALFA", "Alfa", SAME_FILE), ("BETA", "Beta", "2222")],
            edit: Arc::clone(&on_versions),
        }))
        .with(Arc::new(Shop {
            id: SourceId::Curseforge,
            projects: vec![("10", "Alfa", SAME_FILE)],
            edit: on_versions,
        }));
    let request = AddApplyRequest { items };
    let result = add_apply(&root, &sources, &request, &cli, &CancellationToken::new()).await;
    let edited = edited.lock().unwrap().clone();
    assert!(!edited.is_empty(), "as versões não foram pedidas");
    Race {
        result,
        edited,
        end: files(&root),
        files_in_warden: fs::read_dir(root.join(".warden"))
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let path = entry.unwrap().path();
                let name = path.file_name()?.to_str()?.to_owned();
                Some((name, fs::read_to_string(path).ok()?))
            })
            .collect(),
    }
}

fn item(source: SourceId, project: &str, replaces: Option<&str>) -> ApplyItem {
    ApplyItem {
        source,
        project_id: project.into(),
        version_id: format!("{project}-v"),
        side: None,
        replaces: replaces.map(Into::into),
    }
}

fn alfa() -> Vec<ApplyItem> {
    vec![item(SourceId::Modrinth, "ALFA", None)]
}

/// proj-add-1: o pack era lido só antes da consulta, e o mesmo mod entrava duas vezes.
#[tokio::test]
async fn o_mesmo_mod_que_entrou_na_consulta_e_pulado() {
    let Some(binary) = binary() else { return };
    let race = race(&binary, vec![], alfa(), |root| {
        put(
            root,
            "mods/alfa.pw.toml",
            &modrinth("ALFA", "Alfa", "outra"),
        );
    })
    .await;
    let result = race.result.as_ref().unwrap();
    assert!(result.added.is_empty(), "{result:?}");
    assert_eq!(result.skipped, ["modrinth:ALFA"]);
    assert_eq!(race.end, race.edited);
}

/// O item a substituir.
const OLD: &str = "mods/antigo.pw.toml";

type Edit = fn(&Path);

/// O que a operação usou mudou: nada é gravado.
#[tokio::test]
async fn mudanca_no_que_o_adicionar_usou_recusa_sem_gravar() {
    let Some(binary) = binary() else { return };
    let store = || curseforge(10, "Antigo", "3333");
    let replacing = || vec![item(SourceId::Modrinth, "ALFA", Some(OLD))];
    let with_skipped = || {
        vec![
            item(SourceId::Modrinth, "ALFA", None),
            item(SourceId::Modrinth, "BETA", None),
        ]
    };
    let cases: Vec<(&str, Files, Vec<ApplyItem>, Edit)> = vec![
        (
            "o item a substituir saiu",
            vec![(OLD, store())],
            replacing(),
            |root| take(root, OLD),
        ),
        (
            "outro projeto no lugar do item a substituir",
            vec![(OLD, store())],
            replacing(),
            |root| put(root, OLD, &curseforge(99, "Antigo", "3333")),
        ),
        (
            "outro arquivo no item por link a substituir",
            vec![(OLD, link("Antigo", "aa"))],
            replacing(),
            |root| put(root, OLD, &link("Antigo", "bb")),
        ),
        (
            "o item pulado saiu do pack",
            vec![("mods/beta.pw.toml", modrinth("BETA", "Beta", "1"))],
            with_skipped(),
            |root| take(root, "mods/beta.pw.toml"),
        ),
        (
            "a troca já tinha o item novo no pack",
            vec![(OLD, store())],
            replacing(),
            |root| put(root, "mods/alfa.pw.toml", &modrinth("ALFA", "Alfa", "1")),
        ),
        ("Minecraft novo", vec![], alfa(), |root| {
            set_minecraft(root, "1.21.1");
        }),
        (
            "o mesmo mod entrou pela CurseForge, pelo nome",
            vec![],
            alfa(),
            |root| put(root, "mods/outro.pw.toml", &curseforge(10, "Alfa", "3333")),
        ),
        (
            "o mesmo mod entrou pela CurseForge, pelo arquivo",
            vec![],
            alfa(),
            |root| put(root, "mods/x.pw.toml", &curseforge(10, "Xis", SAME_FILE)),
        ),
        (
            "o mesmo mod entrou pelo Modrinth",
            vec![],
            vec![item(SourceId::Curseforge, "10", None)],
            |root| put(root, "mods/alfa.pw.toml", &modrinth("ALFA", "Alfa", "1")),
        ),
        ("o mesmo mod entrou por link", vec![], alfa(), |root| {
            put(root, "mods/alfa.pw.toml", &link("Alfa", "aa"));
        }),
    ];
    let mut wrong = Vec::new();
    for (what, before, items, edit) in cases {
        let race = race(&binary, before, items, edit).await;
        if !race.refused() {
            wrong.push(format!("{what}: {:?}", race.result));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// O duplicado que a pessoa já tinha visto no plano, e confirmado, não é conflito.
#[tokio::test]
async fn duplicado_que_ja_estava_no_pack_continua_sendo_gravado() {
    let Some(binary) = binary() else { return };
    let before = vec![("mods/alfa.pw.toml", curseforge(10, "Alfa", "3333"))];
    let race = race(&binary, before, alfa(), |_| {}).await;
    assert_eq!(race.result.as_ref().unwrap().added.len(), 1);
    assert_eq!(race.mods().len(), 2, "{:?}", race.mods());
}

/// Mudança no que a operação não usou não atrapalha, e o nome do arquivo novo sai do pack de agora.
#[tokio::test]
async fn mudanca_em_outros_itens_nao_atrapalha() {
    let Some(binary) = binary() else { return };
    let before = vec![
        ("mods/antigo.pw.toml", curseforge(20, "Antigo", "3333")),
        ("mods/beta.pw.toml", modrinth("BETA", "Beta", "1")),
    ];
    let items = vec![item(
        SourceId::Modrinth,
        "ALFA",
        Some("mods/antigo.pw.toml"),
    )];
    let race = race(&binary, before, items, |root| {
        take(root, "mods/beta.pw.toml");
        // O item a substituir foi atualizado: continua o mesmo projeto.
        let updated = curseforge(20, "Antigo", "4444");
        put(root, "mods/antigo.pw.toml", &updated);
        // Outro projeto ficou com o nome de arquivo que o novo usaria.
        let other = modrinth("GAMA", "Gama", "1");
        put(root, "mods/alfa.pw.toml", &other);
        let shader = curseforge(30, "Alfa", "5555");
        put(root, "shaderpacks/alfa.pw.toml", &shader);
    })
    .await;
    let result = race.result.as_ref().unwrap();
    assert_eq!(result.removed, ["mods/antigo.pw.toml"]);
    assert_eq!(race.mods(), ["alfa-modrinth.pw.toml", "alfa.pw.toml"]);
    assert!(race.end["mods/alfa.pw.toml"].contains("GAMA"));
}

/// O `packwiz refresh` deixaria o item novo fora do índice: recusa com a linha, sem gravar.
#[tokio::test]
async fn item_que_o_packwizignore_exclui_e_recusado() {
    let Some(binary) = binary() else { return };
    let race = race(&binary, vec![], alfa(), |root| {
        fs::write(root.join(".packwizignore"), "/mods/*.pw.toml\n").unwrap();
    })
    .await;
    let error = race.result.unwrap_err();
    assert_eq!(error.code, Code::InvalidInput);
    let param = |name: &str| error.params.get(name).map(String::as_str);
    assert_eq!(param("reason"), Some("ignored"));
    assert_eq!(param("rule"), Some("/mods/*.pw.toml"));
    assert_eq!(param("name"), Some("Alfa"));
    assert_eq!(race.end, race.edited);
}

/// CA-T31-02: trocar o mod pelo mesmo de outra fonte muda o arquivo e o projeto; a nota e os
/// grupos vão junto, em vez de saírem com o arquivo antigo.
#[tokio::test]
async fn a_nota_vai_com_o_mod_trocado_de_fonte() {
    const NOTES: &str = "schemaVersion = 1\n\
        [[groups]]\nid = \"g\"\nname = \"Visual\"\n\
        [items.\"mods/antigo.pw.toml\"]\n\
        project = \"curseforge:10\"\nnote = \"Fica\"\ngroups = [\"g\"]\n";
    let Some(binary) = binary() else { return };
    let race = race(
        &binary,
        vec![(OLD, curseforge(10, "Antigo", "3333"))],
        vec![item(SourceId::Modrinth, "ALFA", Some(OLD))],
        |root| {
            fs::create_dir_all(root.join(".warden")).unwrap();
            fs::write(root.join(".warden/mods.toml"), NOTES).unwrap();
        },
    )
    .await;
    assert_eq!(race.result.as_ref().unwrap().removed, [OLD]);
    let notes = &race.files_in_warden["mods.toml"];
    assert!(notes.contains("mods/alfa.pw.toml"), "{notes}");
    assert!(notes.contains("modrinth:ALFA") && notes.contains("Fica"));
    assert!(!notes.contains("mods/antigo.pw.toml") && !notes.contains("curseforge:10"));
}
