//! Exclusão explícita de packs para a Lixeira do sistema.

use std::path::Path;

use warden_core::PackId;

use crate::hygiene::system_trash;
use crate::registry::Registry;
use crate::{Error, ProjectErrorCode as Code, Result};

/// Move a pasta para a Lixeira somente após confirmar o nome do manifesto.
pub fn trash_pack(registry: &Registry, id: PackId, confirmation: &str) -> Result<()> {
    trash_pack_with(registry, id, confirmation, system_trash)
}

/// [`trash_pack`] com a Lixeira de quem chama: `send_to_trash` recebe o caminho da pasta do pack.
/// Se ela recusar, o pack continua registrado.
pub fn trash_pack_with(
    registry: &Registry,
    id: PackId,
    confirmation: &str,
    send_to_trash: impl Fn(&Path) -> std::result::Result<(), String>,
) -> Result<()> {
    let record = registry.get(id)?;
    let pack = warden_packwiz::read_pack(&record.path)
        .map_err(|e| Error::new(Code::InvalidPack, e.to_string()))?;
    if pack.pack.value.name != confirmation {
        return Err(Error::new(
            Code::TrashConfirmation,
            "nome de confirmação diferente",
        ));
    }
    send_to_trash(&record.path).map_err(|reason| Error::new(Code::Internal, reason))?;
    registry.forget(id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use super::*;
    use crate::registry::PackRecord;

    fn registered_pack(dir: &Path) -> (Registry, PackId, PathBuf) {
        let path = dir.join("pack");
        std::fs::create_dir(&path).unwrap();
        let manifest = warden_packwiz::PackManifest::new("Vale", "1.20.1");
        std::fs::write(path.join("pack.toml"), manifest.to_toml_string()).unwrap();
        let registry = Registry::open(dir.join("packs.json")).unwrap();
        let id = PackId::new();
        let record = PackRecord {
            id,
            name: "Vale".into(),
            path: path.clone(),
            last_test: None,
            extra: BTreeMap::new(),
        };
        registry.insert(record).unwrap();
        (registry, id, path)
    }

    #[test]
    fn a_pasta_vai_para_a_lixeira_e_o_pack_sai_da_lista() {
        let dir = tempfile::tempdir().unwrap();
        let (registry, id, path) = registered_pack(dir.path());
        let trashed = dir.path().join("lixeira");
        trash_pack_with(&registry, id, "Vale", |folder| {
            std::fs::rename(folder, &trashed).map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(!path.exists());
        assert!(trashed.join("pack.toml").is_file());
        assert!(registry.get(id).is_err());
    }

    #[test]
    fn lixeira_que_recusa_deixa_o_pack_na_lista() {
        let dir = tempfile::tempdir().unwrap();
        let (registry, id, path) = registered_pack(dir.path());
        let refuse = |_: &Path| Err("recusada".to_owned());
        let error = trash_pack_with(&registry, id, "Vale", refuse).unwrap_err();
        assert!(error.to_string().contains("recusada"), "{error}");
        assert!(path.join("pack.toml").is_file());
        assert_eq!(registry.get(id).unwrap().path, path);
    }

    #[test]
    fn nome_errado_nem_chega_a_lixeira() {
        let dir = tempfile::tempdir().unwrap();
        let (registry, id, path) = registered_pack(dir.path());
        let reached = |_: &Path| panic!("chegou à Lixeira");
        let error = trash_pack_with(&registry, id, "vale", reached).unwrap_err();
        assert_eq!(error.code, Code::TrashConfirmation);
        assert!(path.join("pack.toml").is_file());
        assert!(registry.get(id).is_ok());
    }
}
