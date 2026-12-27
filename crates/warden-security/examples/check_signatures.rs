//! Confere `data/signatures.toml`: o formato, e cada padrão contra um jar sintético. Roda pelo
//! `cargo xtask check-signatures`.

// Programa de linha de comando de desenvolvimento.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[path = "../tests/common/mod.rs"]
mod common;

use std::process::ExitCode;

use warden_security::{Level, SignatureList};

fn main() -> ExitCode {
    let list = match SignatureList::builtin() {
        Ok(list) => list,
        Err(error) => {
            eprintln!("check-signatures: {error}");
            return ExitCode::FAILURE;
        }
    };
    let (problems, tested) = common::check_list(list);
    if !problems.is_empty() {
        eprintln!("check-signatures: {} problema(s):", problems.len());
        for problem in problems {
            eprintln!("  {problem}");
        }
        return ExitCode::FAILURE;
    }
    let rules = list.rules();
    let signals = rules
        .iter()
        .filter(|r| r.level == Level::KnownSignal)
        .count();
    println!(
        "check-signatures: lista de {} certa: {signals} sinais conhecidos e {} pontos de atenção; \
         {tested} regras testadas com jars sintéticos e {} só de hash (formato conferido).",
        list.date(),
        rules.len() - signals,
        rules.len() - tested,
    );
    ExitCode::SUCCESS
}
