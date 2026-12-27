//! Confere a lista de sinais de segurança (`crates/warden-security/data/signatures.toml`): o formato e cada padrão contra um jar sintético.
//!
//! A conferência em si está na `warden-security` (exemplo `check_signatures`), que é quem entende
//! a lista (ADR-0300). Roda também no `cargo xtask check`, e portanto na CI.

use anyhow::Result;

use crate::util::Cmd;

/// Argumentos de `cargo xtask check-signatures`: nenhum.
#[derive(clap::Args)]
pub struct Args {}

/// `cargo xtask check-signatures`.
pub fn run(_args: &Args) -> Result<()> {
    check()
}

/// A conferência, como etapa do `cargo xtask check`.
pub fn check() -> Result<()> {
    Cmd::cargo()
        .args(["run", "--quiet", "--locked", "-p", "warden-security"])
        .args(["--example", "check_signatures"])
        .run()
}
