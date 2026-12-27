//! Cache por hash do jar: `cache/jarindex/materiais/<sha256>.json`, junto do índice da D-05.
//!
//! As regras são as do [`JarIndexCache`], que também guarda o hash de cada arquivo já visto: com
//! o arquivo igual, a segunda leitura não abre o jar. Um arquivo pela metade ou de outra versão é
//! ignorado e refeito, então a gravação é direta.

use std::path::PathBuf;

use warden_core::CoreError;

use super::{JarMaterials, MATERIALS_FORMAT};
use crate::index::JarIndexCache;

/// Subpasta do cache dos índices.
pub const MATERIALS_DIR_NAME: &str = "materiais";

/// Cache das leituras de materiais.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialsCache {
    index: JarIndexCache,
}

impl MaterialsCache {
    /// Junto do cache dos índices.
    #[must_use]
    pub fn new(index: JarIndexCache) -> Self {
        Self { index }
    }

    /// Os hashes já conhecidos de cada arquivo.
    #[must_use]
    pub fn index(&self) -> &JarIndexCache {
        &self.index
    }

    /// Arquivo de um jar; `None` se o texto não é um SHA-256 (nunca vira caminho).
    #[must_use]
    pub fn path_for(&self, sha256: &str) -> Option<PathBuf> {
        let file = self.index.path_for(sha256)?;
        Some(
            self.index
                .dir()
                .join(MATERIALS_DIR_NAME)
                .join(file.file_name()?),
        )
    }

    /// A leitura guardada, se for legível, do formato atual e do mesmo hash.
    #[must_use]
    pub fn load(&self, sha256: &str) -> Option<JarMaterials> {
        let bytes = std::fs::read(self.path_for(sha256)?).ok()?;
        let found: JarMaterials = serde_json::from_slice(&bytes).ok()?;
        (found.format == MATERIALS_FORMAT && found.sha256 == sha256).then_some(found)
    }

    /// Guarda uma leitura.
    ///
    /// # Errors
    ///
    /// Falha de disco ou hash inválido.
    pub fn store(&self, materials: &JarMaterials) -> Result<(), CoreError> {
        let dir = self.index.dir().join(MATERIALS_DIR_NAME);
        let invalid = |text: String| std::io::Error::new(std::io::ErrorKind::InvalidInput, text);
        let path = self.path_for(&materials.sha256).ok_or_else(|| {
            let error = invalid("a leitura não tem um SHA-256 válido".to_owned());
            CoreError::io("gravar", &dir, error)
        })?;
        let json = serde_json::to_vec(materials)
            .map_err(|e| CoreError::io("gravar", &path, invalid(e.to_string())))?;
        std::fs::create_dir_all(&dir).map_err(|e| CoreError::io("criar a pasta", &dir, e))?;
        std::fs::write(&path, json).map_err(|e| CoreError::io("gravar", &path, e))
    }
}
