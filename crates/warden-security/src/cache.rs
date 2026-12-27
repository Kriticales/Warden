//! Cache das leituras: `cache/security/<sha256 do jar>.json` (ARCHITECTURE §21.1).
//!
//! O resultado só depende dos bytes do jar e da lista de sinais. O arquivo guarda a versão da lista
//! ([`crate::SignatureList::version`]); com outra versão ele é ignorado, o jar é lido de novo e o
//! arquivo, regravado. Como em `cache/jarindex`, a gravação é direta, sem trocar o arquivo de uma
//! vez: o que ficar pela metade não é um JSON válido e é recusado na leitura.

use std::path::{Path, PathBuf};

use warden_core::CoreError;

use crate::model::JarReport;

/// Nome da pasta dentro de `cache/`.
pub const CACHE_DIR_NAME: &str = "security";

/// A pasta do cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityCache {
    dir: PathBuf,
}

impl SecurityCache {
    /// Cache na pasta dada. Ela é criada na primeira gravação.
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Cache em `<cache>/security`.
    #[must_use]
    pub fn in_cache_dir(cache_dir: &Path) -> Self {
        Self::new(cache_dir.join(CACHE_DIR_NAME))
    }

    /// Arquivo de um jar; `None` se o texto não é um SHA-256 (nunca vira caminho).
    #[must_use]
    pub fn path_for(&self, sha256: &str) -> Option<PathBuf> {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        (sha256.len() == 64 && sha256.bytes().all(hex))
            .then(|| self.dir.join(format!("{sha256}.json")))
    }

    /// A leitura guardada deste jar, se foi feita com esta versão da lista.
    #[must_use]
    pub fn load(&self, sha256: &str, list_version: &str) -> Option<JarReport> {
        let bytes = std::fs::read(self.path_for(sha256)?).ok()?;
        let report: JarReport = serde_json::from_slice(&bytes).ok()?;
        (report.hashes.sha256 == sha256 && report.list_version == list_version).then_some(report)
    }

    /// Guarda a leitura de um jar.
    ///
    /// # Errors
    ///
    /// Falha de disco ao criar a pasta ou gravar, ou SHA-256 inválido no relatório.
    pub fn store(&self, report: &JarReport) -> Result<(), CoreError> {
        let invalid = |why: String| {
            let source = std::io::Error::new(std::io::ErrorKind::InvalidInput, why);
            CoreError::io("gravar", &self.dir, source)
        };
        let path = self
            .path_for(&report.hashes.sha256)
            .ok_or_else(|| invalid("o relatório não tem um SHA-256 válido".into()))?;
        let json = serde_json::to_vec(report).map_err(|e| invalid(e.to_string()))?;
        std::fs::create_dir_all(&self.dir)
            .map_err(|e| CoreError::io("criar a pasta", &self.dir, e))?;
        std::fs::write(&path, json).map_err(|e| CoreError::io("gravar", &path, e))
    }
}
