//! `cargo xtask test-network`: roda os testes contra APIs reais (QUALITY §4.1).
//!
//! Convenção dos testes de rede: marcados `#[ignore = "rede"]` (ficam fora do `check`) e com
//! nome começando por `rede_`, que é o filtro usado aqui (o nextest não filtra pelo motivo do
//! `ignore`). As chaves vêm do `.env` do repositório principal, sem imprimir valores.
//!
//! São duas etapas, para nenhuma chave chegar à compilação: um build script pode gravar o
//! ambiente inteiro dentro de `target/` (RUSTSEC-2026-0418), e na CI essa pasta vai para um
//! cache.
//!
//! 1. Compila tudo **sem** as chaves, tirando também as que vieram herdadas, e guarda a lista
//!    dos executáveis de teste e os metadados do cargo.
//! 2. Roda os testes **com** as chaves a partir dessa lista. Assim o nextest não chama o
//!    `cargo build`: nada compila nesta etapa, nem se o código mudou no meio do caminho. Se o
//!    filtro não achar nenhum teste, falha: um job verde sem testar nada esconderia o problema.

use std::ffi::OsString;
use std::fs;

use anyhow::{Context as _, Result, bail};

use crate::env_file::{self, EnvVars};
use crate::util::Cmd;

/// Filtro do nextest para os testes de rede.
pub const FILTER: &str = "test(/(^|::)rede_/)";

/// O que as duas etapas compilam: tudo, com o `Cargo.lock` como está.
const SCOPE: [&str; 2] = ["--workspace", "--locked"];

/// `cargo xtask test-network`.
pub fn run() -> Result<()> {
    let path = env_file::main_repo_env_path()?;
    let Some(vars) = env_file::load(&path)? else {
        bail!(
            "test-network: {} não existe. Crie o .env com as chaves (CURSEFORGE_API_KEY, \
             GEMINI_API_KEY) entre aspas simples.",
            path.display()
        );
    };
    println!(
        "test-network: variáveis carregadas do .env: {}",
        vars.names().join(", ")
    );
    let inherited = std::env::vars_os().map(|(name, _)| name);
    compile_then_test(&Cmd::cargo, &vars, inherited)
}

/// As duas etapas. `cargo` monta o comando de base, com a pasta e o ambiente herdado, e
/// `inherited` são os nomes das variáveis desse ambiente.
fn compile_then_test(
    cargo: &dyn Fn() -> Cmd,
    vars: &EnvVars,
    inherited: impl IntoIterator<Item = OsString>,
) -> Result<()> {
    let secrets = env_file::secret_names(vars, inherited);
    let without_keys = || secrets.iter().fold(cargo(), Cmd::env_remove);

    println!("test-network: etapa 1 de 2, compilar sem as chaves.");
    without_keys()
        .args(["nextest", "run", "--no-run"])
        .args(SCOPE)
        .run()?;
    let binaries = without_keys()
        .args(["nextest", "list", "--list-type", "binaries-only"])
        .args(["--message-format", "json"])
        .args(SCOPE)
        .read()?;
    let metadata = without_keys()
        .args(["metadata", "--format-version", "1", "--locked"])
        .read()?;
    let dir = tempfile::tempdir().context("falha ao criar pasta temporária")?;
    let binaries_path = dir.path().join("binaries.json");
    let metadata_path = dir.path().join("metadata.json");
    fs::write(&binaries_path, binaries)?;
    fs::write(&metadata_path, metadata)?;

    println!("test-network: etapa 2 de 2, rodar os testes com as chaves, sem compilar.");
    let mut tests = cargo()
        .args(["nextest", "run", "--binaries-metadata"])
        .args([&binaries_path])
        .args(["--cargo-metadata"])
        .args([&metadata_path])
        .args(["--run-ignored", "only", "--no-tests=fail", "-E", FILTER]);
    for (name, value) in vars.iter() {
        tests = tests.env(name, value);
    }
    tests.run()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// Chave falsa que não aparece em mais lugar nenhum.
    const FAKE_KEY: &str = "chave-falsa-da-parte-5-nao-pode-ir-para-o-target";

    /// Projeto mínimo cujo build script grava o ambiente inteiro, como o do `libz-sys`.
    fn leaky_project(dir: &Path) {
        let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
        fs::create_dir(dir.join("src")).unwrap();
        write(
            "Cargo.toml",
            "[package]\nname = \"vazador\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[workspace]\n",
        );
        write(
            "Cargo.lock",
            "version = 4\n\n[[package]]\nname = \"vazador\"\nversion = \"0.0.0\"\n",
        );
        write(
            "build.rs",
            r#"fn main() {
    println!("cargo::rerun-if-env-changed=GEMINI_API_KEY");
    for (name, value) in std::env::vars_os() {
        println!("{name:?} = {value:?}");
    }
}
"#,
        );
        write(
            "src/lib.rs",
            r#"#[test]
#[ignore = "rede"]
fn rede_a_chave_chega_ao_teste() {
    assert!(std::env::var("GEMINI_API_KEY").is_ok_and(|key| key.starts_with("chave-falsa")));
    std::fs::write(std::env::var_os("MARCA_DO_TESTE").unwrap(), "rodou").unwrap();
}
"#,
        );
    }

    /// Arquivos de `dir` que contêm `text`.
    fn files_with(dir: &Path, text: &str) -> Vec<std::path::PathBuf> {
        let mut found = Vec::new();
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(files_with(&path, text));
            } else {
                let bytes = fs::read(&path).unwrap();
                if bytes
                    .windows(text.len())
                    .any(|part| part == text.as_bytes())
                {
                    found.push(path);
                }
            }
        }
        found
    }

    /// O cargo no projeto mínimo, com a chave falsa já no ambiente herdado e sem o que o
    /// nextest e a cobertura deste próprio teste deixam no ambiente.
    fn cargo_in(project: &Path, target: &Path, mark: &Path) -> Cmd {
        let own = std::env::vars_os().map(|(name, _)| name).filter(|name| {
            let name = name.to_string_lossy();
            name.starts_with("NEXTEST") || name.contains("LLVM") || name.contains("RUSTFLAGS")
        });
        own.fold(Cmd::cargo(), Cmd::env_remove)
            .env_remove("RUSTC_WRAPPER")
            .env_remove("RUSTC_WORKSPACE_WRAPPER")
            .cwd(project)
            .env("CARGO_TARGET_DIR", target)
            .env("MARCA_DO_TESTE", mark)
            .env("GEMINI_API_KEY", FAKE_KEY)
    }

    #[test]
    fn a_chave_chega_ao_teste_e_nunca_a_compilacao() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("vazador");
        fs::create_dir(&project).unwrap();
        leaky_project(&project);
        let vars = env_file::parse(&format!("GEMINI_API_KEY='{FAKE_KEY}'")).unwrap();

        let target = dir.path().join("target");
        let mark = dir.path().join("rodou.txt");
        let cargo = || cargo_in(&project, &target, &mark);
        compile_then_test(&cargo, &vars, [OsString::from("GEMINI_API_KEY")]).unwrap();
        assert!(mark.is_file(), "o teste de rede não rodou");
        assert_eq!(files_with(&target, FAKE_KEY), [] as [std::path::PathBuf; 0]);

        // Controle: compilando com a chave no ambiente, como era antes, ela fica gravada. Sem
        // isto, o teste passaria mesmo se a busca acima não achasse nada nunca.
        let leaky_target = dir.path().join("target-com-chave");
        cargo_in(&project, &leaky_target, &mark)
            .args(["nextest", "run", "--no-run", "--workspace", "--locked"])
            .run()
            .unwrap();
        assert!(!files_with(&leaky_target, FAKE_KEY).is_empty());
    }

    #[test]
    fn sem_nenhum_teste_de_rede_o_comando_falha() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("vazador");
        fs::create_dir(&project).unwrap();
        leaky_project(&project);
        // O teste perdeu o prefixo `rede_`: o filtro não acha nada.
        let lib = project.join("src/lib.rs");
        let text = fs::read_to_string(&lib).unwrap();
        fs::write(&lib, text.replace("fn rede_", "fn ")).unwrap();
        let vars = env_file::parse(&format!("GEMINI_API_KEY='{FAKE_KEY}'")).unwrap();

        let target = dir.path().join("target");
        let mark = dir.path().join("rodou.txt");
        let built = std::cell::Cell::new(0);
        let cargo = || {
            built.set(built.get() + 1);
            cargo_in(&project, &target, &mark)
        };
        assert!(compile_then_test(&cargo, &vars, []).is_err());
        assert_eq!(built.get(), 4, "quem falha é a etapa dos testes");
        assert!(!mark.exists());
    }

    #[test]
    fn a_segunda_etapa_nao_compila_nem_com_o_codigo_alterado() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("vazador");
        fs::create_dir(&project).unwrap();
        leaky_project(&project);
        let vars = env_file::parse(&format!("GEMINI_API_KEY='{FAKE_KEY}'")).unwrap();

        let target = dir.path().join("target");
        let mark = dir.path().join("rodou.txt");
        // O código para de compilar assim que o comando dos testes é montado, que é depois da
        // etapa 1 inteira: se a etapa 2 chamasse o compilador, falharia.
        let built = std::cell::Cell::new(0);
        let cargo = || {
            built.set(built.get() + 1);
            if built.get() == 4 {
                fs::write(project.join("src/lib.rs"), "isto não compila").unwrap();
                fs::write(project.join("build.rs"), "isto não compila").unwrap();
            }
            cargo_in(&project, &target, &mark)
        };
        compile_then_test(&cargo, &vars, []).unwrap();
        assert_eq!(built.get(), 4, "três comandos sem as chaves e um com elas");
        assert!(mark.is_file(), "o teste de rede não rodou");
        let error = cargo()
            .args(["nextest", "run", "--no-run", "--workspace", "--locked"])
            .run();
        assert!(error.is_err(), "o código alterado não podia compilar");
    }
}
