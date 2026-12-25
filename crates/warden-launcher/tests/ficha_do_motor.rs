//! Emenda da ficha da versão no `portablemc` (ADR-0110; `third_party/portablemc/WARDEN.md`): o JSON
//! do loader só ganha o nome final inteiro, e a falha de escrita é erro.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use portablemc::base::write_file;

fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn ficha_nova_substitui_a_antiga_sem_deixar_sobra() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("versao.json");
    std::fs::write(&file, r#"{"id":"antiga","sobra":"de uma ficha maior"}"#).unwrap();
    // A sobra de uma gravação interrompida também não atrapalha.
    std::fs::write(dir.path().join("versao.json.part"), vec![b'x'; 1_000]).unwrap();
    write_file(&file, br#"{"id":"nova"}"#).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), br#"{"id":"nova"}"#);
    assert_eq!(names(dir.path()), ["versao.json"]);
}

/// `/dev/full` aceita abrir e responde "sem espaço" a toda escrita.
#[cfg(target_os = "linux")]
#[test]
fn disco_cheio_ao_gravar_a_ficha_e_erro_e_nao_deixa_arquivo() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("versao.json");
    std::os::unix::fs::symlink("/dev/full", &file).unwrap();
    std::os::unix::fs::symlink("/dev/full", dir.path().join("versao.json.part")).unwrap();
    write_file(&file, br#"{"id":"nova"}"#).expect_err("a falta de espaço foi ignorada");
    // O arquivo que estava lá não foi trocado por um pela metade.
    assert_eq!(names(dir.path()), ["versao.json"]);
}
