//! "Limpar" da higiene com o packwiz real: nada some sem volta (ADR-0081).
//!
//! A Lixeira é simulada por uma pasta temporária: nenhum teste toca na do sistema.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

use warden_core::{CancellationToken, rename_with_retry};
use warden_packwiz_cli::{Packwiz, RunContext};
use warden_project::create::{CreatePack, create};
use warden_project::registry::Registry;
use warden_project::{ProjectErrorCode as Code, hygiene};
use warden_versioning::{PackRepo, Snapshot};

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

/// Atalho de pasta, o mesmo que a pessoa cria: link simbólico no Linux, junção no Windows (não
/// pede permissão de administrador).
#[cfg(unix)]
fn link_folder(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn link_folder(target: &Path, link: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

/// Pack criado pelo Warden (com os arquivos de controle e o ponto inicial) e a Lixeira simulada.
struct Bench {
    _temp: tempfile::TempDir,
    root: PathBuf,
    trash: PathBuf,
    cli: Packwiz,
}

impl Bench {
    async fn new() -> Option<Self> {
        let binary = binary()?;
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("dados");
        let trash = temp.path().join("lixeira");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&trash).unwrap();
        let registry = Registry::open(data.join("packs.json")).unwrap();
        let cli = Packwiz::new(binary, data.join("cache"), data.join("config.toml"));
        let made = create(
            &CreatePack {
                name: "Pack Teste".into(),
                author: "Autor".into(),
                description: "Descrição".into(),
                destination: Some(temp.path().join("pack")),
                minecraft: "1.20.1".into(),
                loader: None,
                loader_version: None,
            },
            temp.path(),
            &registry,
            &cli,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        Some(Self {
            root: made.path,
            trash,
            cli,
            _temp: temp,
        })
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    /// Limpa com a Lixeira simulada, que recusa os caminhos terminados em `refused`.
    async fn clean(
        &self,
        chosen: &[&str],
        refused: Option<&'static str>,
    ) -> warden_project::Result<Vec<String>> {
        let chosen: Vec<String> = chosen.iter().map(|path| (*path).to_owned()).collect();
        let trash = self.trash.clone();
        hygiene::fix_with(
            &self.root,
            &chosen,
            "Autor",
            &self.cli,
            &CancellationToken::new(),
            move |path| {
                if refused.is_some_and(|name| path.ends_with(name)) {
                    return Err("unidade sem Lixeira".into());
                }
                rename_with_retry(path, &trash.join(path.file_name().unwrap()))
                    .map_err(|e| e.to_string())
            },
        )
        .await
    }

    /// `privado/a.txt` no índice e fora do git.
    async fn write_private_in_index(&self) {
        // Uma regra só do usuário: o git ignora a pasta, o packwiz não.
        let mut rules = fs::read(self.root.join(".gitignore")).unwrap();
        rules.extend_from_slice(b"/privado/\n");
        fs::write(self.root.join(".gitignore"), rules).unwrap();
        self.write("privado/a.txt", b"meu");
        self.refresh().await;
        assert!(self.index_files().contains(&"privado/a.txt".to_owned()));
    }

    async fn refresh(&self) {
        self.cli
            .refresh(
                &self.root,
                false,
                RunContext::new(&CancellationToken::new()),
            )
            .await
            .unwrap();
    }

    /// Pasta fora do pack, com um arquivo que nenhum teste pode perder.
    fn outside(&self) -> PathBuf {
        let outside = self.trash.with_file_name("fora");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("level.dat"), b"mundo").unwrap();
        outside
    }

    /// Índice escrito à mão, com um só arquivo.
    fn index_only(&self, file: &str) {
        let index =
            format!("hash-format = \"sha256\"\n\n[[files]]\nfile = \"{file}\"\nhash = \"00\"\n");
        fs::write(self.root.join("index.toml"), index).unwrap();
        assert_eq!(self.index_files(), [file]);
    }

    /// Limpa o atalho `extras` e o `extras/x.bak` que o índice ainda lista por baixo dele.
    async fn clean_link_and_indexed_child(&self) {
        self.index_only("extras/x.bak");

        let deleted = self.clean(&["extras", "extras/x.bak"], None).await.unwrap();

        assert_eq!(deleted, ["extras", "extras/x.bak"]);
        assert!(!self.is_on_disk("extras"));
        assert!(!self.index_files().contains(&"extras/x.bak".to_owned()));
        assert_eq!(fs::read_dir(&self.trash).unwrap().count(), 0);
    }

    fn is_on_disk(&self, path: &str) -> bool {
        fs::symlink_metadata(self.root.join(path)).is_ok()
    }

    fn safety_points(&self) -> Vec<String> {
        PackRepo::open(&self.root)
            .unwrap()
            .safety_points()
            .unwrap()
            .into_iter()
            .map(|point| point.name)
            .collect()
    }

    /// Conteúdo de um arquivo no único ponto de segurança do pack.
    fn in_safety_point(&self, path: &str) -> Option<Vec<u8>> {
        let points = self.safety_points();
        assert_eq!(points.len(), 1, "{points:?}");
        PackRepo::open(&self.root)
            .unwrap()
            .read_file_at(&Snapshot::SafetyPoint(points[0].clone()), path)
            .unwrap()
    }

    fn in_trash(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(self.trash.join(path)).ok()
    }

    fn index_files(&self) -> Vec<String> {
        warden_packwiz::read_pack(&self.root)
            .unwrap()
            .index
            .unwrap()
            .value
            .files
            .into_iter()
            .map(|entry| entry.file)
            .collect()
    }
}

#[tokio::test]
async fn o_que_o_ponto_de_seguranca_nao_guarda_vai_para_a_lixeira() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    bench.write("saves/Mundo/level.dat", b"mundo");
    bench.write("saves/Mundo/region/r.0.0.mca", b"regiao");
    bench.write("mods/X.jar.disabled", b"mod desligado");
    bench.write("anotacoes.txt", b"solto na raiz");

    let deleted = bench
        .clean(&["saves", "mods/X.jar.disabled", "anotacoes.txt"], None)
        .await
        .unwrap();

    assert_eq!(
        deleted,
        [
            "anotacoes.txt",
            "mods/X.jar.disabled",
            "saves/Mundo/level.dat",
            "saves/Mundo/region/r.0.0.mca",
        ]
    );
    // O .gitignore do modelo deixa os mundos e o mod desligado fora do ponto de segurança.
    assert_eq!(bench.in_safety_point("saves/Mundo/level.dat"), None);
    assert_eq!(bench.in_safety_point("mods/X.jar.disabled"), None);
    // A pasta vai inteira, para voltar inteira.
    assert_eq!(
        bench.in_trash("saves/Mundo/level.dat").as_deref(),
        Some(&b"mundo"[..])
    );
    assert_eq!(
        bench.in_trash("saves/Mundo/region/r.0.0.mca").as_deref(),
        Some(&b"regiao"[..])
    );
    assert_eq!(
        bench.in_trash("X.jar.disabled").as_deref(),
        Some(&b"mod desligado"[..])
    );
    // O que o ponto guarda sai direto, sem encher a Lixeira.
    assert_eq!(
        bench.in_safety_point("anotacoes.txt").as_deref(),
        Some(&b"solto na raiz"[..])
    );
    assert_eq!(bench.in_trash("anotacoes.txt"), None);
    for path in ["saves", "mods/X.jar.disabled", "anotacoes.txt"] {
        assert!(!bench.root.join(path).exists(), "{path}");
    }
}

#[tokio::test]
async fn lixeira_que_recusa_deixa_o_item_no_disco_e_avisa() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    bench.write("saves/Mundo/level.dat", b"mundo");
    bench.write("screenshots/a.png", b"captura");
    bench.write("anotacoes.txt", b"solto na raiz");

    let error = bench
        .clean(&["saves", "screenshots", "anotacoes.txt"], Some("saves"))
        .await
        .unwrap_err();

    assert_eq!(error.code, Code::TrashFailed);
    assert_eq!(error.params.get("path").map(String::as_str), Some("saves"));
    assert!(
        error.detail.contains("unidade sem Lixeira"),
        "{}",
        error.detail
    );
    assert_eq!(
        fs::read(bench.root.join("saves/Mundo/level.dat")).unwrap(),
        b"mundo"
    );
    // O resto da limpeza vale.
    assert_eq!(
        bench.in_trash("screenshots/a.png").as_deref(),
        Some(&b"captura"[..])
    );
    assert!(!bench.root.join("anotacoes.txt").exists());

    // "Tente de novo" com a mesma lista: o que já saiu não atrapalha o que falta.
    let deleted = bench
        .clean(&["saves", "screenshots", "anotacoes.txt"], None)
        .await
        .unwrap();

    assert_eq!(deleted, ["saves/Mundo/level.dat"]);
    assert_eq!(
        bench.in_trash("saves/Mundo/level.dat").as_deref(),
        Some(&b"mundo"[..])
    );
    assert!(!bench.root.join("saves").exists());
}

#[tokio::test]
async fn repetir_depois_do_indice_falhar_tira_do_indice_o_que_ja_saiu() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    bench.write_private_in_index().await;
    // Cancelar durante a Lixeira faz falhar só a atualização do índice que vem depois dela.
    let cancel = CancellationToken::new();
    let (trash, during) = (bench.trash.clone(), cancel.clone());
    hygiene::fix_with(
        &bench.root,
        &["privado".to_owned()],
        "Autor",
        &bench.cli,
        &cancel,
        move |path| {
            during.cancel();
            rename_with_retry(path, &trash.join(path.file_name().unwrap()))
                .map_err(|e| e.to_string())
        },
    )
    .await
    .unwrap_err();
    assert!(!bench.root.join("privado").exists());
    assert!(bench.index_files().contains(&"privado/a.txt".to_owned()));

    let deleted = bench.clean(&["privado"], None).await.unwrap();

    assert!(deleted.is_empty(), "{deleted:?}");
    assert!(!bench.index_files().contains(&"privado/a.txt".to_owned()));
}

/// O Limpar da tela Publicar não manda o mundo na lista: é a linha `/saves/`, acrescentada às
/// regras, que o tira do que vai para quem joga. Vale também para o mundo liberado com `!`, senão
/// o Publicar fica recusando sem saída pela tela (ADR-0335).
#[tokio::test]
async fn limpar_sem_caminhos_tira_do_indice_o_mundo_liberado_com_exclamacao() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    for name in [".gitignore", ".packwizignore"] {
        let rules = fs::read_to_string(bench.root.join(name)).unwrap();
        let rules = rules.replace("\n/saves/\n", "\n/saves/*\n!/saves/Exemplo\n");
        bench.write(name, rules.as_bytes());
    }
    bench.write("saves/Exemplo/level.dat", b"mundo");
    bench
        .cli
        .refresh(
            &bench.root,
            false,
            RunContext::new(&CancellationToken::new()),
        )
        .await
        .unwrap();
    let world = "saves/Exemplo/level.dat".to_owned();
    assert!(bench.index_files().contains(&world));

    let deleted = bench.clean(&[], None).await.unwrap();

    assert!(deleted.is_empty(), "{deleted:?}");
    assert!(!bench.index_files().contains(&world));
    assert!(bench.root.join(&world).is_file());
}

#[tokio::test]
async fn caminho_que_nao_e_achado_continua_recusado() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    bench.write("anotacoes.txt", b"solto na raiz");

    for path in ["pack.toml", "../fora.txt"] {
        let error = bench.clean(&["anotacoes.txt", path], None).await;
        assert_eq!(error.unwrap_err().code, Code::InvalidInput, "{path}");
    }

    assert!(bench.root.join("pack.toml").exists());
    assert!(bench.root.join("anotacoes.txt").exists());
}

#[tokio::test]
async fn item_da_lixeira_sai_tambem_do_indice() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    bench.write_private_in_index().await;

    bench.clean(&["privado"], None).await.unwrap();

    assert_eq!(
        bench.in_trash("privado/a.txt").as_deref(),
        Some(&b"meu"[..])
    );
    assert!(!bench.index_files().contains(&"privado/a.txt".to_owned()));
}

/// Uma falha ao apagar a nota do que foi para a Lixeira não deixa o índice listando o que já saiu
/// (W-08). A pasta das notas fica só de leitura; no Windows o atributo não impede a escrita, e ali
/// só o caminho normal é conferido.
#[tokio::test]
async fn nota_que_nao_grava_nao_impede_o_indice_depois_da_lixeira() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    // Um arquivo solto, fora do git e no índice: vai sozinho para a Lixeira, e a entrada dele nas
    // notas tem de ser regravada.
    let mut rules = fs::read(bench.root.join(".gitignore")).unwrap();
    rules.extend_from_slice(b"/segredo.txt\n");
    fs::write(bench.root.join(".gitignore"), rules).unwrap();
    bench.write("segredo.txt", b"meu");
    bench.refresh().await;
    assert!(bench.index_files().contains(&"segredo.txt".to_owned()));
    let notes = "schemaVersion = 1\n[items.\"segredo.txt\"]\nnote = \"minha\"\n";
    bench.write(".warden/mods.toml", notes.as_bytes());
    let folder = bench.root.join(".warden");
    let writable = fs::metadata(&folder).unwrap().permissions();
    let mut locked = writable.clone();
    locked.set_readonly(true);
    fs::set_permissions(&folder, locked).unwrap();

    let cleaned = bench.clean(&["segredo.txt"], None).await;
    fs::set_permissions(&folder, writable).unwrap();

    cleaned.unwrap();
    assert_eq!(bench.in_trash("segredo.txt").as_deref(), Some(&b"meu"[..]));
    assert!(!bench.index_files().contains(&"segredo.txt".to_owned()));
}

#[tokio::test]
async fn pasta_limpa_some_do_disco_e_da_verificacao() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    // Pasta mista: parte entra no ponto de segurança, parte o .gitignore exclui. O registro de
    // dentro também é um achado, e os dois vêm marcados.
    bench.write("extras/sub/nota.txt", b"nota");
    bench.write("extras/x.log", b"registro");
    fs::create_dir_all(bench.root.join("extras/vazia")).unwrap();

    let deleted = bench
        .clean(&["extras", "extras/x.log"], None)
        .await
        .unwrap();

    assert_eq!(deleted, ["extras/sub/nota.txt", "extras/x.log"]);
    assert_eq!(
        bench.in_safety_point("extras/sub/nota.txt").as_deref(),
        Some(&b"nota"[..])
    );
    assert_eq!(bench.in_trash("x.log").as_deref(), Some(&b"registro"[..]));
    assert!(!bench.root.join("extras").exists());
    assert!(hygiene::scan(&bench.root).unwrap().is_empty());
}

#[tokio::test]
async fn pasta_ja_vazia_sai_sem_criar_ponto_de_seguranca() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    fs::create_dir_all(bench.root.join("logs/antigos")).unwrap();

    let deleted = bench.clean(&["logs"], None).await.unwrap();

    assert_eq!(deleted, ["logs"]);
    assert!(!bench.root.join("logs").exists());
    assert!(bench.safety_points().is_empty());
}

#[tokio::test]
async fn gitignore_fora_de_utf8_mantem_as_regras_do_usuario() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    // Windows-1252, como grava um editor antigo.
    let ansi = b"# configura\xe7\xe3o\r\n/minhas-notas/\r\n";
    fs::write(bench.root.join(".gitignore"), ansi).unwrap();
    bench.write("config/x.toml.bak", b"copia");

    bench.clean(&["config/x.toml.bak"], None).await.unwrap();

    let after = fs::read(bench.root.join(".gitignore")).unwrap();
    assert!(after.starts_with(ansi), "{after:?}");
    assert!(
        after[ansi.len()..]
            .windows(6)
            .any(|part| part == b"*.bak\n")
    );
}

#[tokio::test]
async fn gitignore_em_utf16_fica_como_esta() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    let utf16: Vec<u8> = "\u{feff}/minhas-notas/\r\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(bench.root.join(".gitignore"), &utf16).unwrap();
    bench.write("config/x.toml.bak", b"copia");

    bench.clean(&["config/x.toml.bak"], None).await.unwrap();

    assert_eq!(fs::read(bench.root.join(".gitignore")).unwrap(), utf16);
    assert!(!bench.root.join("config/x.toml.bak").exists());
}

#[tokio::test]
async fn atalho_para_fora_ou_quebrado_sai_sozinho_e_nao_trava_a_limpeza() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    let outside = bench.outside();
    let gone = outside.join("apagada");
    fs::create_dir(&gone).unwrap();
    link_folder(&outside, &bench.root.join("mundos"));
    link_folder(&gone, &bench.root.join("quebrado"));
    fs::remove_dir(&gone).unwrap();
    bench.write("anotacoes.txt", b"solto na raiz");

    let deleted = bench
        .clean(&["anotacoes.txt", "mundos", "quebrado"], None)
        .await
        .unwrap();

    assert_eq!(deleted, ["anotacoes.txt", "mundos", "quebrado"]);
    for path in ["anotacoes.txt", "mundos", "quebrado"] {
        assert!(!bench.is_on_disk(path), "{path}");
    }
    // Só o atalho sai: o conteúdo apontado não é apagado nem vai para a Lixeira.
    assert_eq!(fs::read(outside.join("level.dat")).unwrap(), b"mundo");
    assert_eq!(fs::read_dir(&bench.trash).unwrap().count(), 0);
    assert_eq!(
        bench.in_safety_point("anotacoes.txt").as_deref(),
        Some(&b"solto na raiz"[..])
    );
}

#[tokio::test]
async fn atalho_para_pasta_de_dentro_sai_e_o_destino_fica() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    bench.write("config/jei.toml", b"a = 1");
    link_folder(&bench.root.join("config"), &bench.root.join("atalho"));

    let deleted = bench.clean(&["atalho"], None).await.unwrap();

    assert_eq!(deleted, ["atalho"]);
    assert!(!bench.is_on_disk("atalho"));
    assert_eq!(
        fs::read(bench.root.join("config/jei.toml")).unwrap(),
        b"a = 1"
    );
    assert!(bench.index_files().contains(&"config/jei.toml".to_owned()));
}

// Só no Linux: no Windows, link de arquivo pede permissão de administrador.
#[cfg(unix)]
#[tokio::test]
async fn atalho_de_arquivo_listado_no_indice_sai_dos_dois() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    bench.write("config/jei.toml", b"a = 1");
    link_folder(
        &bench.root.join("config/jei.toml"),
        &bench.root.join("config/atalho.toml"),
    );
    bench.refresh().await;
    assert!(
        bench
            .index_files()
            .contains(&"config/atalho.toml".to_owned())
    );

    let deleted = bench.clean(&["config/atalho.toml"], None).await.unwrap();

    assert_eq!(deleted, ["config/atalho.toml"]);
    assert!(!bench.is_on_disk("config/atalho.toml"));
    assert_eq!(bench.index_files(), ["config/jei.toml"]);
    assert_eq!(
        fs::read(bench.root.join("config/jei.toml")).unwrap(),
        b"a = 1"
    );
}

#[tokio::test]
async fn atalho_dentro_de_pasta_marcada_sai_se_tambem_foi_marcado() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    let outside = bench.outside();
    // Pasta desconhecida na raiz: o atalho de dentro é outro achado, e os dois vêm marcados.
    bench.write("extras/nota.txt", b"nota");
    link_folder(&outside, &bench.root.join("extras").join("mundos"));

    let deleted = bench
        .clean(&["extras", "extras/mundos"], None)
        .await
        .unwrap();

    assert_eq!(deleted, ["extras/mundos", "extras/nota.txt"]);
    assert!(!bench.is_on_disk("extras"));
    assert_eq!(fs::read(outside.join("level.dat")).unwrap(), b"mundo");
}

// A pasta foi movida e um atalho ficou no lugar: o índice ainda lista o que havia nela, e o
// atalho e o arquivo do índice são achados separados.
#[tokio::test]
async fn atalho_para_fora_sai_com_o_que_o_indice_lista_dentro_dele() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    let outside = bench.outside();
    fs::write(outside.join("x.bak"), b"copia").unwrap();
    link_folder(&outside, &bench.root.join("extras"));

    bench.clean_link_and_indexed_child().await;

    assert_eq!(fs::read(outside.join("x.bak")).unwrap(), b"copia");
}

#[tokio::test]
async fn atalho_para_dentro_sai_com_o_que_o_indice_lista_dentro_dele() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    bench.write("config/x.bak", b"copia");
    link_folder(&bench.root.join("config"), &bench.root.join("extras"));

    bench.clean_link_and_indexed_child().await;

    assert_eq!(fs::read(bench.root.join("config/x.bak")).unwrap(), b"copia");
}

#[tokio::test]
async fn atalho_nao_marcado_dentro_da_pasta_recusa_dizendo_qual_e() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    let outside = bench.outside();
    bench.write("logs/latest.log", b"registro");
    link_folder(&outside, &bench.root.join("logs").join("antigos"));
    link_folder(&outside, &bench.root.join("mundos"));

    let error = bench.clean(&["mundos", "logs"], None).await.unwrap_err();

    assert_eq!(error.code, Code::InvalidInput);
    assert!(error.detail.contains("logs/antigos"), "{}", error.detail);
    // Recusada antes de mudar qualquer coisa.
    assert!(bench.is_on_disk("mundos"));
    assert!(bench.is_on_disk("logs/latest.log"));
    assert_eq!(fs::read(outside.join("level.dat")).unwrap(), b"mundo");
}

#[cfg(unix)]
#[tokio::test]
async fn atalho_no_lugar_de_arquivo_de_controle_e_recusado() {
    for name in ["pack.toml", ".gitignore"] {
        let Some(bench) = Bench::new().await else {
            return;
        };
        let target = bench.outside().join(name);
        fs::copy(bench.root.join(name), &target).unwrap();
        fs::remove_file(bench.root.join(name)).unwrap();
        link_folder(&target, &bench.root.join(name));
        link_folder(&bench.outside(), &bench.root.join("mundos"));

        let error = bench.clean(&["mundos", name], None).await.unwrap_err();

        assert_eq!(error.code, Code::InvalidInput, "{name}");
        assert!(error.detail.contains(name), "{}", error.detail);
        assert!(bench.is_on_disk(name), "{name}");
        assert!(bench.is_on_disk("mundos"), "{name}");
    }
}

#[tokio::test]
async fn item_so_no_indice_conta_como_limpo() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    // O que sobra quando se apaga à mão um arquivo que o índice ainda lista.
    bench.index_only("mods/x.jar.disabled");

    let deleted = bench.clean(&["mods/x.jar.disabled"], None).await.unwrap();

    assert_eq!(deleted, ["mods/x.jar.disabled"]);
    assert!(
        !bench
            .index_files()
            .contains(&"mods/x.jar.disabled".to_owned())
    );
}

// "Limpar" de Publicar com mundos numa versão salva: eles ficam no computador e só deixam de ir
// para os jogadores.
#[tokio::test]
async fn limpar_sem_escolher_os_mundos_tira_do_indice_e_deixa_a_pasta() {
    let Some(bench) = Bench::new().await else {
        return;
    };
    // Pack feito fora do Warden, sem a regra dos mundos.
    let ignore = bench.root.join(".packwizignore");
    let rules = fs::read_to_string(&ignore).unwrap();
    fs::write(&ignore, rules.replace("/saves/\n", "")).unwrap();
    bench.write("saves/Mundo/level.dat", b"mundo");
    bench.refresh().await;
    let world = "saves/Mundo/level.dat".to_owned();
    assert!(bench.index_files().contains(&world));

    let deleted = bench.clean(&[], None).await.unwrap();

    assert!(deleted.is_empty(), "{deleted:?}");
    assert!(!bench.index_files().contains(&world));
    assert_eq!(fs::read(bench.root.join(&world)).unwrap(), b"mundo");
    assert_eq!(fs::read_dir(&bench.trash).unwrap().count(), 0);
}
