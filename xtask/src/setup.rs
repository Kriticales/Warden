//! `cargo xtask setup`: prepara a máquina para desenvolver o Warden, só no espaço do usuário
//! (QUALITY §13.1): ferramentas do cargo com versão fixada, o sidecar do packwiz e as
//! dependências do pnpm.
//!
//! As ferramentas vêm prontas, do pacote que cada projeto publica, com o SHA-256 fixado aqui
//! (ADR-0191). Hash diferente é erro: nunca cai na compilação, para não esconder um arquivo
//! trocado. Só sem pacote para a máquina a ferramenta é compilada com `cargo install`.
//!
//! Idempotente: ferramenta já instalada na versão certa não é baixada de novo, e o sidecar só é
//! recompilado quando o commit ou os patches mudam (`cargo xtask build-packwiz`). Nada aqui usa
//! instalador, administrador ou muda configuração do sistema.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, ensure};

use crate::installer::{Pinned, ensure_pinned};
use crate::packwiz::host_target;
use crate::util::{Cmd, find_program, warn_long_target};
use crate::{merge_driver, packwiz};

/// Uma ferramenta do cargo com a versão fixada.
#[derive(Debug)]
pub struct Tool {
    /// Nome da crate.
    pub name: &'static str,
    pub version: &'static str,
    /// Nome do executável, sem o `.exe`.
    pub executable: &'static str,
    /// Features do `cargo install`, quando não há pacote pronto.
    pub features: Option<&'static str>,
    /// Pacotes prontos, um por sistema.
    pub prebuilt: &'static [Prebuilt],
}

/// Pacote publicado pelo projeto da ferramenta, para um sistema.
#[derive(Debug)]
pub struct Prebuilt {
    /// Máquina em que o pacote serve, como em [`packwiz::TARGETS`].
    pub triple: &'static str,
    pub archive: Pinned,
    /// Pasta do executável dentro do pacote (com a `/` final), ou vazia.
    pub folder: &'static str,
}

/// Ferramentas instaladas. Para trocar uma versão, troque também os endereços e os SHA-256 (o
/// GitHub mostra o de cada arquivo na página da versão; confira baixando).
pub const TOOLS: &[Tool] = &[
    Tool {
        name: "cargo-nextest",
        version: "0.9.146",
        executable: "cargo-nextest",
        features: None,
        prebuilt: &[
            Prebuilt {
                triple: "x86_64-pc-windows-msvc",
                archive: Pinned {
                    url: "https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.146/cargo-nextest-0.9.146-x86_64-pc-windows-msvc.zip",
                    file_name: "cargo-nextest-0.9.146-x86_64-pc-windows-msvc.zip",
                    sha256: "0fa689815c8157e4633225b6b173184b3d546eb6ffb754c3d0e6ea5973284a20",
                },
                folder: "",
            },
            Prebuilt {
                triple: "x86_64-unknown-linux-gnu",
                archive: Pinned {
                    url: "https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.146/cargo-nextest-0.9.146-x86_64-unknown-linux-gnu.tar.gz",
                    file_name: "cargo-nextest-0.9.146-x86_64-unknown-linux-gnu.tar.gz",
                    sha256: "682c21b777c333e96fd532e114d3a5a894e0729ab88d94c0a9f20f8419695428",
                },
                folder: "",
            },
        ],
    },
    Tool {
        name: "cargo-deny",
        version: "0.20.2",
        executable: "cargo-deny",
        features: None,
        prebuilt: &[
            Prebuilt {
                triple: "x86_64-pc-windows-msvc",
                archive: Pinned {
                    url: "https://github.com/EmbarkStudios/cargo-deny/releases/download/0.20.2/cargo-deny-0.20.2-x86_64-pc-windows-msvc.tar.gz",
                    file_name: "cargo-deny-0.20.2-x86_64-pc-windows-msvc.tar.gz",
                    sha256: "975a22143262fd27476d19ee00c7af67978426e40e1dee94eed6bbade1cf87dc",
                },
                folder: "cargo-deny-0.20.2-x86_64-pc-windows-msvc/",
            },
            Prebuilt {
                triple: "x86_64-unknown-linux-gnu",
                archive: Pinned {
                    url: "https://github.com/EmbarkStudios/cargo-deny/releases/download/0.20.2/cargo-deny-0.20.2-x86_64-unknown-linux-musl.tar.gz",
                    file_name: "cargo-deny-0.20.2-x86_64-unknown-linux-musl.tar.gz",
                    sha256: "9f12ed4c49936e09b48bf862b595cde2fe64fcbd9d74dfacac6131ca824c8d5f",
                },
                folder: "cargo-deny-0.20.2-x86_64-unknown-linux-musl/",
            },
        ],
    },
    Tool {
        name: "cargo-llvm-cov",
        version: "0.9.1",
        executable: "cargo-llvm-cov",
        features: None,
        prebuilt: &[
            Prebuilt {
                triple: "x86_64-pc-windows-msvc",
                archive: Pinned {
                    url: "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v0.9.1/cargo-llvm-cov-x86_64-pc-windows-msvc.zip",
                    file_name: "cargo-llvm-cov-x86_64-pc-windows-msvc.zip",
                    sha256: "656590cfa13bb7478595bbfdd3bc6bc075a4f7f3f0df5a439c1856cb03c5a4d2",
                },
                folder: "",
            },
            Prebuilt {
                triple: "x86_64-unknown-linux-gnu",
                archive: Pinned {
                    url: "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v0.9.1/cargo-llvm-cov-x86_64-unknown-linux-gnu.tar.gz",
                    file_name: "cargo-llvm-cov-x86_64-unknown-linux-gnu.tar.gz",
                    sha256: "b3f68e625481fed9b16444174f3fa5ebcdbde4a1878803a35eabe2dcefcdc41a",
                },
                folder: "",
            },
        ],
    },
    Tool {
        name: "tauri-cli",
        version: "2.12.1",
        executable: "cargo-tauri",
        features: None,
        prebuilt: &[
            Prebuilt {
                triple: "x86_64-pc-windows-msvc",
                archive: Pinned {
                    url: "https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v2.12.1/cargo-tauri-x86_64-pc-windows-msvc.zip",
                    file_name: "cargo-tauri-x86_64-pc-windows-msvc.zip",
                    sha256: "d3919ebe0bf7013dd98293862784dd37b8f76db2d650e13a3ec11c5dd799c519",
                },
                folder: "",
            },
            Prebuilt {
                triple: "x86_64-unknown-linux-gnu",
                archive: Pinned {
                    url: "https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v2.12.1/cargo-tauri-x86_64-unknown-linux-gnu.tgz",
                    file_name: "cargo-tauri-x86_64-unknown-linux-gnu.tgz",
                    sha256: "04ef3a9a2ed7b7dc479bef08ab40deee80065c99fc778f79ebce775eb72bbeff",
                },
                folder: "",
            },
        ],
    },
    // Os avisos de terceiros (`cargo xtask notices`); o executável só existe com a feature `cli`.
    Tool {
        name: "cargo-about",
        version: "0.9.2",
        executable: "cargo-about",
        features: Some("cli"),
        prebuilt: &[
            Prebuilt {
                triple: "x86_64-pc-windows-msvc",
                archive: Pinned {
                    url: "https://github.com/EmbarkStudios/cargo-about/releases/download/0.9.2/cargo-about-0.9.2-x86_64-pc-windows-msvc.tar.gz",
                    file_name: "cargo-about-0.9.2-x86_64-pc-windows-msvc.tar.gz",
                    sha256: "1c03e5890238562497c2d89a3b75b02560af349c1fc3e713d3284f532a5cd748",
                },
                folder: "cargo-about-0.9.2-x86_64-pc-windows-msvc/",
            },
            Prebuilt {
                triple: "x86_64-unknown-linux-gnu",
                archive: Pinned {
                    url: "https://github.com/EmbarkStudios/cargo-about/releases/download/0.9.2/cargo-about-0.9.2-x86_64-unknown-linux-musl.tar.gz",
                    file_name: "cargo-about-0.9.2-x86_64-unknown-linux-musl.tar.gz",
                    sha256: "9099a59e820c38a68b9d65f300662a567d56562f9a10f6aa4c7e86c17c2566af",
                },
                folder: "cargo-about-0.9.2-x86_64-unknown-linux-musl/",
            },
        ],
    },
    // O projeto Tauri não publica executável do `tauri-driver`.
    Tool {
        name: "tauri-driver",
        version: "2.1.0",
        executable: "tauri-driver",
        features: None,
        prebuilt: &[],
    },
];

/// Tudo o que um executável baixado, para dizer a versão, e o `tar`, para extrair, recebem do
/// ambiente (o `SystemRoot`, só no Windows). As chaves de quem chamou o xtask ficam de fora: o
/// teste de rede roda com elas.
const MINIMAL_ENV: &[&str] = &["PATH", "HOME", "SystemRoot"];

impl Tool {
    /// Pacote pronto para a máquina `triple`.
    fn prebuilt_for(&self, triple: &str) -> Option<&'static Prebuilt> {
        self.prebuilt
            .iter()
            .find(|prebuilt| prebuilt.triple == triple)
    }

    fn file_name(&self) -> String {
        format!("{}{}", self.executable, std::env::consts::EXE_SUFFIX)
    }

    /// Versão que o executável em `path` informa. O `cargo install --list` não serve: não vê o
    /// que foi copiado e continua citando a versão que ele instalou antes.
    fn reported_version(&self, path: &Path) -> Result<String> {
        // Como o cargo chama: `cargo-deny deny ...`. O `cargo-llvm-cov` só responde assim.
        let subcommand = self.executable.trim_start_matches("cargo-");
        let output = Cmd::new(path)
            .env_only(MINIMAL_ENV)
            .args([subcommand, "--version"])
            .read()?;
        parse_version(&output)
            .map(str::to_owned)
            .with_context(|| format!("versão não reconhecida em: {output}"))
    }
}

/// Versão na primeira linha de `--version`: `cargo-nextest 0.9.146 (8af696ddc 2026-09-21)`.
fn parse_version(output: &str) -> Option<&str> {
    output.lines().next()?.split_whitespace().nth(1)
}

/// Pasta dos executáveis do cargo, pela mesma regra do `cargo install`.
fn cargo_bin_dir(var: impl Fn(&str) -> Option<OsString>, home: Option<PathBuf>) -> Result<PathBuf> {
    ["CARGO_INSTALL_ROOT", "CARGO_HOME"]
        .into_iter()
        .filter_map(var)
        .find(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".cargo")))
        .map(|root| root.join("bin"))
        .context("pasta do cargo não encontrada (CARGO_HOME ou a pasta do usuário)")
}

/// O `tar` do sistema. No Windows, sempre o do `System32`, que também lê `.zip`: o do Git, que
/// pode vir antes no `PATH`, não lê e entende `C:` como nome de outra máquina.
fn tar_program() -> Result<PathBuf> {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").context("SystemRoot não definida")?;
        return Ok(PathBuf::from(root).join("System32").join("tar.exe"));
    }
    find_program("tar")
}

/// Extrai só `member` de `archive` em `destination` e devolve o caminho do arquivo.
fn extract(archive: &Path, member: &str, destination: &Path) -> Result<PathBuf> {
    Cmd::new(tar_program()?)
        // No Linux, o `tar` acha o `gzip` pelo `PATH`; o do Windows descompacta sozinho.
        .env_only(MINIMAL_ENV)
        .args(["-xf"])
        .args([archive])
        .args(["-C"])
        .args([destination])
        .args([member])
        .run()?;
    let path = destination.join(member);
    ensure!(path.is_file(), "o pacote não tem o arquivo {member}");
    Ok(path)
}

/// Põe `new` no lugar de `target` de uma vez: o arquivo é copiado ao lado, com outro nome, e
/// só então troca de nome. Se a troca falhar, `target` continua como estava.
fn replace_executable(new: &Path, target: &Path) -> Result<()> {
    let dir = target.parent().context("executável sem pasta")?;
    fs::create_dir_all(dir).with_context(|| format!("falha ao criar {}", dir.display()))?;
    // Fechado antes da cópia; se algo falhar daqui em diante, o arquivo é apagado sozinho.
    let staged = tempfile::NamedTempFile::new_in(dir)
        .with_context(|| format!("falha ao gravar em {}", dir.display()))?
        .into_temp_path();
    fs::copy(new, &staged).with_context(|| format!("falha ao gravar em {}", dir.display()))?;
    staged
        .persist(target)
        .map_err(|error| error.error)
        .with_context(|| {
            format!(
                "não foi possível trocar {}, que continua como estava. Se ele estiver em uso \
                 (um `cargo xtask dev` aberto, por exemplo), feche-o e rode `cargo xtask setup` \
                 de novo",
                target.display()
            )
        })
}

/// Baixa, confere e instala o pacote pronto em `bin_dir`. Devolve `false` se a versão certa já
/// estava lá.
fn install_prebuilt(tool: &Tool, prebuilt: &Prebuilt, bin_dir: &Path) -> Result<bool> {
    let target = bin_dir.join(tool.file_name());
    let current = tool.reported_version(&target);
    if current.is_ok_and(|version| version == tool.version) {
        return Ok(false);
    }
    let temp = tempfile::tempdir().context("falha ao criar pasta temporária")?;
    let archive = ensure_pinned(temp.path(), &prebuilt.archive)?;
    let member = format!("{}{}", prebuilt.folder, tool.file_name());
    let executable = extract(&archive, &member, temp.path())?;
    let version = tool.reported_version(&executable)?;
    ensure!(
        version == tool.version,
        "o executável baixado informa a versão {version}, não a {}",
        tool.version
    );
    replace_executable(&executable, &target)?;
    Ok(true)
}

/// Compila a ferramenta com `cargo install`, se a versão certa ainda não foi instalada por ele.
fn cargo_install(tool: &Tool) -> Result<()> {
    let list = Cmd::cargo().args(["install", "--list"]).read()?;
    if installed(&list)
        .iter()
        .any(|(name, version)| name == tool.name && version == tool.version)
    {
        println!("setup: {} {} já instalado.", tool.name, tool.version);
        return Ok(());
    }
    Cmd::cargo()
        .args(["install", tool.name, "--version", tool.version, "--locked"])
        .args(
            tool.features
                .into_iter()
                .flat_map(|list| ["--features", list]),
        )
        .run()
}

/// Garante a ferramenta `name` de [`TOOLS`] na versão fixada.
pub fn ensure_tool(name: &str) -> Result<()> {
    let tool = TOOLS
        .iter()
        .find(|tool| tool.name == name)
        .with_context(|| format!("{name} não está nas ferramentas do setup"))?;
    ensure_installed(tool)
}

fn ensure_installed(tool: &Tool) -> Result<()> {
    let Some(prebuilt) = host_target().and_then(|host| tool.prebuilt_for(host.triple)) else {
        return cargo_install(tool);
    };
    let bin_dir = cargo_bin_dir(|name| std::env::var_os(name), std::env::home_dir())?;
    let installed_now = install_prebuilt(tool, prebuilt, &bin_dir)
        .with_context(|| format!("setup: falha ao instalar {} {}", tool.name, tool.version))?;
    let status = if installed_now {
        "instalado"
    } else {
        "já instalado"
    };
    println!("setup: {} {} {status}.", tool.name, tool.version);
    Ok(())
}

/// Lê a saída de `cargo install --list` (linhas `nome vX.Y.Z:`).
pub fn installed(list: &str) -> Vec<(String, String)> {
    list.lines()
        .filter(|line| !line.starts_with(char::is_whitespace))
        .filter_map(|line| {
            let mut parts = line.trim_end_matches(':').split_whitespace();
            let name = parts.next()?;
            let version = parts.next()?.strip_prefix('v')?;
            Some((name.to_owned(), version.to_owned()))
        })
        .collect()
}

/// `cargo xtask setup`.
pub fn run() -> Result<()> {
    warn_long_target();
    find_program("node").context("o Node 24 é pré-requisito (README.md)")?;
    find_program("pnpm").context("o pnpm 12 é pré-requisito (README.md)")?;

    for tool in TOOLS {
        ensure_installed(tool)?;
    }

    merge_driver::ensure()?;
    packwiz::run(false)?;

    Cmd::pnpm()?.args(["install", "--frozen-lockfile"]).run()?;
    println!("\nsetup: pronto. Próximos passos: `cargo xtask dev` ou `cargo xtask check`.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_a_lista_do_cargo_install() {
        let list = "cargo-nextest v0.9.146:\n    cargo-nextest.exe\ntauri-cli v2.11.4:\n    cargo-tauri.exe\nxtask v0.1.0 (/repo/xtask):\n    xtask.exe\n";
        assert_eq!(
            installed(list),
            [
                ("cargo-nextest".to_owned(), "0.9.146".to_owned()),
                ("tauri-cli".to_owned(), "2.11.4".to_owned()),
                ("xtask".to_owned(), "0.1.0".to_owned()),
            ]
        );
    }

    fn tool(name: &str) -> &'static Tool {
        TOOLS.iter().find(|tool| tool.name == name).unwrap()
    }

    #[test]
    fn pacote_certo_para_cada_sistema() {
        let deny = tool("cargo-deny");
        let windows = deny.prebuilt_for("x86_64-pc-windows-msvc").unwrap();
        assert!(windows.archive.file_name.contains("windows"));
        let linux = deny.prebuilt_for("x86_64-unknown-linux-gnu").unwrap();
        assert!(linux.archive.file_name.contains("linux"));
        assert!(deny.prebuilt_for("aarch64-apple-darwin").is_none());
        for target in packwiz::TARGETS {
            for tool in TOOLS {
                // Só o tauri-driver é compilado nas máquinas em que o Warden é desenvolvido.
                assert_eq!(
                    tool.prebuilt_for(target.triple).is_none(),
                    tool.name == "tauri-driver",
                    "{} {}",
                    tool.name,
                    target.triple
                );
            }
        }
    }

    /// Trocar a versão e esquecer o endereço instalaria a antiga; aqui aparece sem baixar nada.
    #[test]
    fn pacotes_com_a_versao_no_endereco_e_sha256_valido() {
        for tool in TOOLS {
            for prebuilt in tool.prebuilt {
                let Pinned {
                    url,
                    file_name,
                    sha256,
                } = prebuilt.archive;
                assert!(url.starts_with("https://github.com/"), "{url}");
                assert!(url.ends_with(&format!("/{file_name}")), "{url}");
                assert!(url.contains(tool.version), "{url}");
                assert_eq!(sha256.len(), 64, "{file_name}");
                assert!(
                    sha256
                        .chars()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
                    "{file_name}"
                );
            }
        }
    }

    #[test]
    fn le_a_versao_que_o_executavel_informa() {
        let nextest = "cargo-nextest 0.9.146 (8af696ddc 2026-09-21)\nrelease: 0.9.146\n";
        assert_eq!(parse_version(nextest), Some("0.9.146"));
        assert_eq!(parse_version("tauri-cli 2.12.1\r\n"), Some("2.12.1"));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("cargo-deny"), None);
    }

    #[test]
    fn pasta_do_cargo_segue_a_ordem_do_cargo_install() {
        let home = || Some(PathBuf::from("casa"));
        let vars = |pairs: &'static [(&str, &str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| OsString::from(value))
            }
        };
        let both = &[("CARGO_INSTALL_ROOT", "raiz"), ("CARGO_HOME", "cargo")];
        assert_eq!(
            cargo_bin_dir(vars(both), home()).unwrap(),
            Path::new("raiz").join("bin")
        );
        let empty_root = &[("CARGO_INSTALL_ROOT", ""), ("CARGO_HOME", "cargo")];
        assert_eq!(
            cargo_bin_dir(vars(empty_root), home()).unwrap(),
            Path::new("cargo").join("bin")
        );
        assert_eq!(
            cargo_bin_dir(vars(&[]), home()).unwrap(),
            Path::new("casa").join(".cargo").join("bin")
        );
        assert!(cargo_bin_dir(vars(&[]), None).is_err());
    }

    /// Usa o `tar` do sistema de verdade; no Windows, o do `System32`.
    #[test]
    fn extrai_so_o_executavel_do_tar_gz() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let source = temp.path().join("origem");
        fs::create_dir_all(source.join("pacote"))?;
        fs::write(source.join("pacote").join("cargo-x"), b"novo")?;
        fs::write(source.join("pacote").join("README.md"), b"x")?;
        let archive = temp.path().join("pacote.tar.gz");
        Cmd::new(tar_program()?)
            .args(["-czf"])
            .args([&archive])
            .args(["-C"])
            .args([&source])
            .args(["pacote"])
            .run()?;
        let output = temp.path().join("saida");
        fs::create_dir(&output)?;
        let path = extract(&archive, "pacote/cargo-x", &output)?;
        assert_eq!(fs::read(path)?, b"novo");
        assert!(!output.join("pacote").join("README.md").exists());
        assert!(extract(&archive, "pacote/cargo-y", &output).is_err());
        Ok(())
    }

    /// Os pacotes `.zip` só existem para o Windows, e só o `tar` de lá os lê.
    #[cfg(windows)]
    #[test]
    fn extrai_o_executavel_do_zip() -> Result<()> {
        use std::io::Write as _;

        let temp = tempfile::tempdir()?;
        let archive = temp.path().join("pacote.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive)?);
        zip.start_file("cargo-x.exe", zip::write::SimpleFileOptions::default())?;
        zip.write_all(b"novo")?;
        zip.finish()?;
        let path = extract(&archive, "cargo-x.exe", temp.path())?;
        assert_eq!(fs::read(path)?, b"novo");
        Ok(())
    }

    /// O teste se chama de novo num processo com uma chave falsa no ambiente, e esse processo
    /// pede a versão a um programa que grava tudo o que recebeu.
    #[cfg(unix)]
    #[test]
    fn o_programa_baixado_nao_recebe_as_chaves() -> Result<()> {
        use std::os::unix::fs::PermissionsExt as _;

        const PROGRAM: &str = "WARDEN_TESTE_PROGRAMA";
        if let Some(program) = std::env::var_os(PROGRAM) {
            assert!(std::env::var_os("FALSA_API_KEY").is_some());
            let version = tool("cargo-deny").reported_version(Path::new(&program))?;
            assert_eq!(version, "1.2.3");
            return Ok(());
        }
        let temp = tempfile::tempdir()?;
        let program = temp.path().join("cargo-x");
        fs::write(
            &program,
            "#!/bin/sh\nenv > \"$0.ambiente\"\necho cargo-x 1.2.3\n",
        )?;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
        Cmd::new(std::env::current_exe()?)
            .args([
                "--exact",
                "setup::tests::o_programa_baixado_nao_recebe_as_chaves",
            ])
            .env(PROGRAM, &program)
            .env("FALSA_API_KEY", "chave-falsa")
            .run()?;
        let received = fs::read_to_string(temp.path().join("cargo-x.ambiente"))?;
        assert!(received.lines().any(|line| line.starts_with("PATH=")));
        // Só os nomes: numa falha, os valores não vão para o log.
        let names: Vec<_> = received
            .lines()
            .filter_map(|line| Some(line.split_once('=')?.0))
            .collect();
        assert!(!names.contains(&"FALSA_API_KEY"), "{names:?}");
        Ok(())
    }

    /// Como o teste acima: o processo filho tem uma chave falsa no ambiente e, na frente do
    /// `PATH`, um `curl` e um `tar` que gravam tudo o que receberam.
    #[cfg(unix)]
    #[test]
    fn o_curl_e_o_tar_nao_recebem_as_chaves() -> Result<()> {
        use std::os::unix::fs::PermissionsExt as _;

        const FOLDER: &str = "WARDEN_TESTE_PASTA";
        if let Some(folder) = std::env::var_os(FOLDER) {
            let folder = Path::new(&folder);
            assert!(std::env::var_os("FALSA_API_KEY").is_some());
            // O `curl` de mentira não baixa nada: entrega um arquivo vazio.
            let pinned = Pinned {
                url: "https://example.invalid/pacote.tar.gz",
                file_name: "pacote.tar.gz",
                sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            };
            let archive = ensure_pinned(folder, &pinned)?;
            // O `tar` de mentira não extrai nada: o arquivo já está lá.
            fs::write(folder.join("cargo-x"), b"x")?;
            extract(&archive, "cargo-x", folder)?;
            return Ok(());
        }
        let temp = tempfile::tempdir()?;
        for (name, action) in [("curl", ": > \"$FALSO_DESTINO\""), ("tar", ":")] {
            let program = temp.path().join(name);
            fs::write(
                &program,
                format!("#!/bin/sh\nenv > \"$0.ambiente\"\n{action}\n"),
            )?;
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
        }
        let old_path = std::env::var_os("PATH").unwrap_or_default();
        let folders = std::iter::once(temp.path().to_path_buf());
        let path = std::env::join_paths(folders.chain(std::env::split_paths(&old_path)))?;
        Cmd::new(std::env::current_exe()?)
            .args([
                "--exact",
                "setup::tests::o_curl_e_o_tar_nao_recebem_as_chaves",
            ])
            .env(FOLDER, temp.path())
            .env("FALSO_DESTINO", temp.path().join("pacote.tar.gz.part"))
            .env("PATH", path)
            .env("HTTPS_PROXY", "http://proxy.invalid")
            .env("FALSA_API_KEY", "chave-falsa")
            .run()?;
        // Só os nomes: numa falha, os valores não vão para o log.
        let names = |program: &str| -> Result<Vec<String>> {
            let received = fs::read_to_string(temp.path().join(format!("{program}.ambiente")))?;
            Ok(received
                .lines()
                .filter_map(|line| Some(line.split_once('=')?.0.to_owned()))
                .collect())
        };
        let has = |names: &[String], name: &str| names.iter().any(|item| item == name);
        let curl = names("curl")?;
        assert!(!has(&curl, "FALSA_API_KEY"), "curl: {curl:?}");
        // O resto continua: sem o proxy, o `curl` de quem precisa dele não baixa.
        assert!(has(&curl, "HTTPS_PROXY") && has(&curl, "PATH"), "{curl:?}");
        let tar = names("tar")?;
        assert!(!has(&tar, "FALSA_API_KEY"), "tar: {tar:?}");
        assert!(!has(&tar, "HTTPS_PROXY"), "tar: {tar:?}");
        assert!(has(&tar, "PATH"), "{tar:?}");
        Ok(())
    }

    fn file_names(dir: &Path) -> Result<Vec<OsString>> {
        Ok(fs::read_dir(dir)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<std::io::Result<_>>()?)
    }

    #[test]
    fn troca_o_executavel_antigo_sem_deixar_sobra() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let new = temp.path().join("novo");
        fs::write(&new, b"novo")?;
        let bin = temp.path().join("bin");
        let target = bin.join("cargo-x");
        // Primeira instalação, com a pasta ainda por criar, e depois a troca.
        replace_executable(&new, &target)?;
        fs::write(&target, b"antigo")?;
        replace_executable(&new, &target)?;
        assert_eq!(fs::read(&target)?, b"novo");
        assert_eq!(file_names(&bin)?, ["cargo-x"]);
        Ok(())
    }

    /// Escrever por cima de um executável aberto falha no Linux ("Text file busy"); trocar o
    /// nome não. Também confere que a permissão de execução vem junto.
    #[cfg(unix)]
    #[test]
    fn troca_o_executavel_em_uso() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let target = temp.path().join("cargo-x");
        let shell = find_program("sh")?;
        fs::copy(&shell, &target)?;
        // Fica à espera de uma linha que nunca chega.
        let mut running = std::process::Command::new(&target)
            .args(["-c", "read linha"])
            .stdin(std::process::Stdio::piped())
            .spawn()?;
        let result = replace_executable(&shell, &target);
        running.kill()?;
        running.wait()?;
        result?;
        Cmd::new(&target).args(["-c", "exit 0"]).run()
    }

    #[test]
    fn troca_que_falha_explica_e_mantem_o_que_havia() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let new = temp.path().join("novo");
        fs::write(&new, b"novo")?;
        let bin = temp.path().join("bin");
        // Uma pasta com conteúdo no lugar do executável: trocar falha em qualquer sistema.
        let target = bin.join("cargo-x");
        fs::create_dir_all(target.join("dentro"))?;
        let error = replace_executable(&new, &target).unwrap_err();
        assert!(error.to_string().contains("feche"), "{error}");
        assert!(target.join("dentro").is_dir());
        assert_eq!(file_names(&bin)?, ["cargo-x"]);
        Ok(())
    }

    /// Como um `cargo-tauri.exe` com o `cargo xtask dev` aberto.
    #[cfg(windows)]
    #[test]
    fn executavel_em_uso_no_windows_explica_e_mantem_o_antigo() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt as _;

        let temp = tempfile::tempdir()?;
        let new = temp.path().join("novo.exe");
        fs::write(&new, b"novo")?;
        let bin = temp.path().join("bin");
        fs::create_dir(&bin)?;
        let target = bin.join("cargo-x.exe");
        fs::write(&target, b"antigo")?;
        let in_use = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&target)?;
        let error = replace_executable(&new, &target).unwrap_err();
        drop(in_use);
        assert!(error.to_string().contains("feche"), "{error}");
        assert_eq!(fs::read(&target)?, b"antigo");
        assert_eq!(file_names(&bin)?, ["cargo-x.exe"]);
        Ok(())
    }

    /// Instala de verdade os pacotes desta máquina, numa pasta temporária (nunca na do cargo).
    /// Também avisa se um arquivo publicado mudou ou sumiu antes de alguém precisar dele.
    #[test]
    #[ignore = "rede"]
    fn rede_instala_os_pacotes_prontos() -> Result<()> {
        let host = host_target().context("sem pacote para esta máquina")?;
        let bin = tempfile::tempdir()?;
        for tool in TOOLS {
            let Some(prebuilt) = tool.prebuilt_for(host.triple) else {
                continue;
            };
            // Um executável antigo ou estragado no lugar é trocado.
            let target = bin.path().join(tool.file_name());
            fs::write(&target, b"antigo")?;
            assert!(install_prebuilt(tool, prebuilt, bin.path())?);
            assert_eq!(tool.reported_version(&target)?, tool.version);
            assert!(!install_prebuilt(tool, prebuilt, bin.path())?);
        }
        Ok(())
    }
}
