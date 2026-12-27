//! Grava os jars sintéticos dos sinais numa pasta, para olhar ou testar à mão. Roda pelo `cargo
//! xtask fixtures-security`.

// Programa de linha de comando de desenvolvimento.
#![allow(clippy::print_stdout)]

#[path = "../tests/common/mod.rs"]
mod common;

use std::error::Error;
use std::path::PathBuf;

use warden_security::SignatureList;

fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("falta a pasta de destino")?,
    );
    std::fs::create_dir_all(&dir)?;
    let samples = common::all_samples(SignatureList::builtin()?);
    for (name, jar) in &samples {
        std::fs::write(dir.join(name), jar)?;
    }
    println!(
        "fixtures-security: {} jars sintéticos em {}.",
        samples.len(),
        dir.display()
    );
    Ok(())
}
