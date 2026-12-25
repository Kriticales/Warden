//! O `server-overrides/` lido direto da origem (ARCHITECTURE §12.1): o `.packwizignore` do
//! Warden deixa a pasta fora do índice, para ela nunca chegar a quem joga, então a lista de
//! arquivos do índice não serve aqui.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use warden_packwiz::PackwizIgnore;
use warden_packwiz::hygiene::{PatternCategory, TEMPLATE_SECTIONS};

use super::content::OVERRIDES_DIR;
use crate::native::{SourceReader, err, link_in_pack};
use crate::{Error, Result};

/// Arquivos do sistema e temporários do Warden, além dos do modelo.
const EXTRA_JUNK: [&str; 2] = [".DS_Store", "*.warden-tmp"];

/// Os arquivos de `server-overrides/` da origem ([`list`]), com o conteúdo.
pub(super) fn read(reader: &SourceReader) -> Result<BTreeMap<String, Vec<u8>>> {
    list(reader)?
        .into_iter()
        .map(|path| {
            let bytes = reader.read(&path)?;
            Ok((path, bytes))
        })
        .collect()
}

/// Os caminhos de `server-overrides/` da origem, relativos ao pack, sem o lixo que o modelo do
/// Warden tira em qualquer pasta (`Thumbs.db`, `*.bak`...) e sem abrir nenhum arquivo. Sem a
/// pasta, vem vazio; link simbólico é recusado, como no resto do pack.
pub(super) fn list(reader: &SourceReader) -> Result<Vec<String>> {
    let junk = junk();
    Ok(match reader {
        SourceReader::Current(root) => {
            let mut paths = Vec::new();
            let dir = OVERRIDES_DIR.trim_end_matches('/');
            match fs::symlink_metadata(root.join(dir)) {
                Ok(metadata) if metadata.file_type().is_symlink() => return Err(link_in_pack(dir)),
                Ok(metadata) if metadata.is_dir() => collect(root, dir, &junk, &mut paths)?,
                // Um arquivo comum com o nome da pasta não é o `server-overrides/`.
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(err(error)),
            }
            paths
        }
        SourceReader::Saved { repo, snapshot } => repo
            .files_at(snapshot)
            .map_err(err)?
            .into_iter()
            .filter(|path| path.starts_with(OVERRIDES_DIR) && !junk.is_excluded(path))
            .collect(),
    })
}

fn junk() -> PackwizIgnore {
    PackwizIgnore::from_lines(
        TEMPLATE_SECTIONS
            .iter()
            .filter(|section| section.category == PatternCategory::AnyDepth)
            .flat_map(|section| section.patterns.iter().copied())
            .chain(EXTRA_JUNK),
    )
}

fn collect(root: &Path, dir: &str, junk: &PackwizIgnore, paths: &mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(root.join(dir)).map_err(err)? {
        let entry = entry.map_err(err)?;
        let name = entry.file_name();
        let name = name.to_str().ok_or_else(|| {
            Error::internal(format!(
                "nome de arquivo que não é UTF-8 em {dir}: {}",
                name.to_string_lossy()
            ))
        })?;
        let path = format!("{dir}/{name}");
        if junk.matches(&path) {
            continue;
        }
        let kind = entry.file_type().map_err(err)?;
        if kind.is_symlink() {
            return Err(link_in_pack(&path));
        }
        if kind.is_dir() {
            collect(root, &path, junk, paths)?;
        } else {
            paths.push(path);
        }
    }
    Ok(())
}
