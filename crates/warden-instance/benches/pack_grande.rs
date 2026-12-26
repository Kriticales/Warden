//! Primeira cópia de um pack grande para a instância (instance-9): instância vazia e todos os
//! jars já no cache de downloads, como ao recriar a instância. Nada vem da rede.
//!
//! O pack é gerado: 300 jars de 2,6 MB (a média dos packs reais; `docs/DESEMPENHO.md`), metade
//! com o sha512 do Modrinth e metade com o sha1 da CurseForge, e 500 configs de 2 KB. São uns
//! 800 MB gravados por medida: por isso só o resumo, sem as rodadas do criterion.
//!
//! `cargo bench -p warden-instance` (a mediana e o pior caso saem no `stderr`).

#![allow(missing_docs, clippy::unwrap_used, clippy::panic)]

#[path = "../../warden-packwiz/benches/comum/medida.rs"]
mod medida;

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use warden_core::{CancellationToken, NoProgress};
use warden_http::{ExpectedHash, HttpClient, HttpConfig};
use warden_instance::{
    DownloadCache, FileOrigin, InstanceDirs, MaterializeOptions, Outcome, Report, Sources,
    materialize,
};
use warden_packwiz::HashFormat;
use warden_packwiz::hash::hash_bytes;

const MODS: usize = 300;
const JAR: usize = 2_600_000;
const CONFIGS: usize = 500;
const CONFIG: usize = 2_000;
/// Endereço que ninguém atende: a medida não pode depender da rede.
const SEM_REDE: &str = "http://sem-rede.invalid";

/// Bytes pseudoaleatórios (xorshift), diferentes por semente.
fn bytes(semente: usize, tamanho: usize) -> Vec<u8> {
    let mut estado = (semente as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut saida = Vec::with_capacity(tamanho + 8);
    while saida.len() < tamanho {
        estado ^= estado << 13;
        estado ^= estado >> 7;
        estado ^= estado << 17;
        saida.extend_from_slice(&estado.to_le_bytes());
    }
    saida.truncate(tamanho);
    saida
}

fn gravar(raiz: &Path, relativo: &str, conteudo: &[u8]) {
    let caminho = raiz.join(relativo);
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    fs::write(caminho, conteudo).unwrap();
}

/// Grava o pack em `raiz` e os jars dele no cache.
fn gerar(raiz: &Path, cache: &DownloadCache, rascunho: &Path) {
    let mut indice = String::from("hash-format = \"sha256\"\n");
    for n in 0..MODS {
        let jar = bytes(n, JAR);
        let formato = if n % 2 == 0 {
            HashFormat::Sha512
        } else {
            HashFormat::Sha1
        };
        let esperado = ExpectedHash::new(formato, hash_bytes(formato, &jar));
        let url = format!("{SEM_REDE}/mod{n}.jar");
        fs::write(rascunho, &jar).unwrap();
        cache
            .import_file(rascunho, &esperado, &FileOrigin::url(&url))
            .unwrap()
            .unwrap();
        let metafile = format!(
            "name = \"Mod {n}\"\nfilename = \"mod{n}.jar\"\nside = \"both\"\n\n[download]\n\
             url = \"{url}\"\nhash-format = \"{formato}\"\nhash = \"{}\"\n",
            esperado.value
        );
        entrada(
            raiz,
            &mut indice,
            &format!("mods/mod{n}.pw.toml"),
            metafile.as_bytes(),
        );
        indice.push_str("metafile = true\n");
    }
    for n in 0..CONFIGS {
        let config = config_de_texto(n);
        entrada(
            raiz,
            &mut indice,
            &format!("config/mod{n}.txt"),
            config.as_bytes(),
        );
    }
    gravar(raiz, "index.toml", indice.as_bytes());
    let pack = format!(
        "name = \"Pack grande\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \
         \"index.toml\"\nhash-format = \"sha256\"\nhash = \"{}\"\n\n[versions]\nfabric = \
         \"0.16.5\"\nminecraft = \"1.20.1\"\n",
        hash_bytes(HashFormat::Sha256, indice.as_bytes())
    );
    gravar(raiz, "pack.toml", pack.as_bytes());
}

/// Config de texto, diferente por número.
fn config_de_texto(n: usize) -> String {
    let mut texto = String::with_capacity(CONFIG + 32);
    while texto.len() < CONFIG {
        let linha = texto.len();
        let _ = writeln!(texto, "chave_{n}_{linha} = {linha}");
    }
    texto
}

/// Grava um arquivo do pack e a entrada dele no índice.
fn entrada(raiz: &Path, indice: &mut String, relativo: &str, conteudo: &[u8]) {
    gravar(raiz, relativo, conteudo);
    let hash = hash_bytes(HashFormat::Sha256, conteudo);
    let _ = write!(
        indice,
        "\n[[files]]\nfile = \"{relativo}\"\nhash = \"{hash}\"\n"
    );
}

fn main() {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("pack");
    let cache = Arc::new(DownloadCache::open(&dir.path().join("downloads")).unwrap());
    gerar(&pack, &cache, &dir.path().join("rascunho.jar"));
    let sources = Sources {
        http: HttpClient::new(HttpConfig::for_version("bench")).unwrap(),
        curseforge: None,
        cache,
    };
    let raiz = dir.path().join("instancia");
    let instancia = InstanceDirs {
        game_dir: raiz.join("minecraft"),
        state_dir: raiz.join("state"),
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let copiar = || -> Report {
        let resultado = runtime.block_on(materialize(
            &sources,
            &pack,
            &instancia,
            &MaterializeOptions::default(),
            &NoProgress,
            &CancellationToken::new(),
        ));
        match resultado {
            Ok(Outcome::Done(relatorio)) => relatorio,
            outro => panic!("a cópia deveria terminar: {outro:?}"),
        }
    };
    let relatorio = copiar();
    assert!(relatorio.is_complete(), "{relatorio:?}");
    assert_eq!(relatorio.written as usize, MODS + CONFIGS);
    medida::resumir(
        &format!("testar: primeira cópia para a instância ({MODS} mods + {CONFIGS} configs)"),
        Duration::from_secs(30),
        || fs::remove_dir_all(&raiz).unwrap(),
        |()| copiar(),
    );
    medida::resumir(
        &format!("testar: cópia sem mudanças ({MODS} mods + {CONFIGS} configs)"),
        Duration::from_secs(1),
        || (),
        |()| copiar(),
    );
}
