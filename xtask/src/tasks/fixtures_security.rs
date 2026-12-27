//! Grava os jars sintéticos dos sinais de segurança numa pasta (padrão: `target/fixtures-security`).
//!
//! Os testes e o `check-signatures` montam os mesmos jars na memória; esta tarefa serve para
//! olhá-los ou testar o app à mão. Eles não são versionados (ADR-0300): um antivírus pode apagar
//! até um jar que só imita o formato de um programa malicioso. Nenhum tem função real.

use std::path::PathBuf;

use anyhow::Result;

use crate::util::{Cmd, target_dir};

/// Argumentos de `cargo xtask fixtures-security`.
#[derive(clap::Args)]
pub struct Args {
    /// Pasta de destino (criada se não existir).
    #[arg(long)]
    pub out: Option<PathBuf>,
}

/// `cargo xtask fixtures-security`.
pub fn run(args: &Args) -> Result<()> {
    let out = match &args.out {
        Some(dir) => dir.clone(),
        None => target_dir()?.join("fixtures-security"),
    };
    Cmd::cargo()
        .args(["run", "--quiet", "--locked", "-p", "warden-security"])
        .args(["--example", "fixtures_security", "--"])
        .args([out])
        .run()
}
