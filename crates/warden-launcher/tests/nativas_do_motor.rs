//! Emenda do `zip` do `portablemc` (ADR-0072; `third_party/portablemc/WARDEN.md`): o motor
//! extrai as bibliotecas nativas (`.dll`, `.so`) de um jar com o `zip` 9, e um jar que ele não
//! sabe ler vira erro da instalação, sem derrubar a thread do motor.
//!
//! A instalação roda no Java falso (`src/bin/java_fake.rs`), sem rede. Os instaladores do Forge
//! e do NeoForge, que o motor sempre baixa, são cobertos por `tests/rede_matriz.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::io::{Cursor, Write as _};
use std::path::Path;
use std::process::{Command, Output};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Um jar com as entradas dadas (nome, método, conteúdo).
fn jar(entries: &[(&str, CompressionMethod, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, method, content) in entries {
        let options = SimpleFileOptions::default().compression_method(*method);
        zip.start_file(*name, options).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Instala a versão mínima com o jar de nativas, em `dir`.
fn install(dir: &Path, jar: &[u8]) -> Output {
    let source = dir.join("nativas.jar");
    std::fs::write(&source, jar).unwrap();
    Command::new(env!("CARGO_BIN_EXE_java-fake"))
        .arg("instalar")
        .arg(dir.join("jogo"))
        .arg(source)
        .env("WARDEN_JAVA_FAKE_REPORT", dir.join("java-relatorio.txt"))
        .output()
        .unwrap()
}

/// Os arquivos extraídos, por nome.
fn extracted(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for bin in std::fs::read_dir(dir.join("jogo").join("bin")).unwrap() {
        for file in std::fs::read_dir(bin.unwrap().path()).unwrap() {
            let file = file.unwrap();
            out.insert(
                file.file_name().to_string_lossy().into_owned(),
                std::fs::read(file.path()).unwrap(),
            );
        }
    }
    out
}

#[test]
fn extrai_so_as_nativas_do_jar() {
    let dir = tempfile::tempdir().unwrap();
    let big = b"nativa ".repeat(20_000);
    let output = install(
        dir.path(),
        &jar(&[
            ("META-INF/MANIFEST.MF", CompressionMethod::Deflated, b"x"),
            ("lwjgl64.dll", CompressionMethod::Deflated, &big),
            ("linux/x64/liblwjgl.so", CompressionMethod::Stored, b"so"),
            ("leiame.txt", CompressionMethod::Stored, b"texto"),
            ("../fora.dll", CompressionMethod::Stored, b"fora"),
        ]),
    );
    assert!(
        output.status.success(),
        "instalação falhou: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected = BTreeMap::from([
        ("liblwjgl.so".to_owned(), b"so".to_vec()),
        ("lwjgl64.dll".to_owned(), big),
    ]);
    assert_eq!(extracted(dir.path()), expected);
    assert!(!dir.path().join("jogo/bin/fora.dll").exists());
}

#[test]
fn jar_com_compressao_desconhecida_e_erro_e_nao_panico() {
    /// Método `WavPack` (97), que nenhuma versão do `zip` lê.
    const UNKNOWN_METHOD: [u8; 2] = [97, 0];
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = jar(&[("lwjgl64.dll", CompressionMethod::Stored, b"nativa")]);
    // Troca o método no cabeçalho local (posição 8) e no diretório central (posição 10).
    for (signature, offset) in [(b"PK\x03\x04", 8), (b"PK\x01\x02", 10)] {
        let start = bytes.windows(4).position(|w| w == signature).unwrap();
        bytes[start + offset..start + offset + 2].copy_from_slice(&UNKNOWN_METHOD);
    }
    let output = install(dir.path(), &bytes);
    let stderr = String::from_utf8_lossy(&output.stderr);
    // 99 é o erro tratado do Java falso; um pânico sairia com 101.
    assert_eq!(output.status.code(), Some(99), "{stderr}");
}
