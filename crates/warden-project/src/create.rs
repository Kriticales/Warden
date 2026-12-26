//! Criação de um pack novo sem `packwiz init`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use warden_catalog::Loader;
use warden_core::{CancellationToken, PackId, rename_with_retry, retry_on_sharing_error};
use warden_packwiz::hygiene::{GITATTRIBUTES_TEMPLATE, gitignore_template, packwizignore_template};
use warden_packwiz::{PackIndex, PackManifest, slugify_name};
use warden_packwiz_cli::Packwiz;
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo};

use crate::registry::{PackRecord, Registry};
use crate::transaction::PackTransaction;
use crate::{Error, ProjectErrorCode as Code, Result};

/// Pedido final do assistente de criação. Mods iniciais são acrescentados pela P1-18.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CreatePack {
    /// Nome, de 1 a 64 caracteres.
    pub name: String,
    /// Autor.
    pub author: String,
    /// Descrição opcional.
    pub description: String,
    /// Pasta escolhida; vazia significa usar a pasta padrão e o slug do nome.
    pub destination: Option<PathBuf>,
    /// Id exato do manifesto da Mojang.
    pub minecraft: String,
    /// `None` = vanilla.
    pub loader: Option<Loader>,
    /// Versão exata do loader, obrigatória se houver loader.
    pub loader_version: Option<String>,
}

/// Resultado de uma criação.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CreatedPack {
    /// Identificador estável.
    pub id: PackId,
    /// Pasta final.
    pub path: PathBuf,
}

/// Confere campos e destino sem escrever nada.
pub fn validate(request: &CreatePack, default_dir: &Path) -> Result<PathBuf> {
    if request.minecraft.trim().is_empty()
        || request.minecraft.len() > 64
        || request.minecraft.chars().any(char::is_control)
    {
        return Err(Error::new(
            Code::InvalidInput,
            "versão do Minecraft inválida",
        ));
    }
    if request.author.len() > 256 || request.description.len() > 4096 {
        return Err(Error::new(
            Code::InvalidInput,
            "autor ou descrição longo demais",
        ));
    }
    if request.loader.is_some() != request.loader_version.is_some()
        || request
            .loader_version
            .as_deref()
            .is_some_and(|v| v.trim().is_empty() || v.len() > 128)
    {
        return Err(Error::new(
            Code::InvalidLoaderVersion,
            "loader e versão precisam ser escolhidos juntos",
        ));
    }
    resolve_destination(&request.name, request.destination.as_deref(), default_dir)
}

/// Etapa "Nome e pasta" do assistente: confere o nome e devolve a pasta final (a escolhida, ou
/// `<pasta dos packs>/<slug do nome>`), recusando destino com arquivos antes de qualquer escrita
/// (CA-T03-04). Não escreve nada.
pub fn resolve_destination(
    name: &str,
    destination: Option<&Path>,
    default_dir: &Path,
) -> Result<PathBuf> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(
            Error::new(Code::InvalidInput, "nome deve ter de 1 a 64 caracteres")
                .param("field", "name"),
        );
    }
    let path = if let Some(path) = destination {
        path.to_path_buf()
    } else {
        let slug = slugify_name(name);
        if slug.is_empty() {
            return Err(
                Error::new(Code::InvalidInput, "nome não gera uma pasta válida")
                    .param("field", "name"),
            );
        }
        default_dir.join(slug)
    };
    if !path.is_absolute() || path.parent().is_none() {
        return Err(
            Error::new(Code::InvalidInput, "destino deve ser absoluto").param("field", "path")
        );
    }
    match fs::read_dir(&path) {
        Ok(entries) => {
            if entries.count() > 0 {
                return Err(
                    Error::new(Code::DestinationNotEmpty, path.display().to_string())
                        .param("path", path.display().to_string()),
                );
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => {
            return Err(
                Error::new(Code::DestinationNotEmpty, path.display().to_string())
                    .param("path", path.display().to_string()),
            );
        }
        Err(e) => return Err(Error::new(Code::Internal, e.to_string())),
    }
    Ok(path)
}

/// Cria em pasta irmã temporária, valida com o packwiz, grava o ponto inicial e só então publica.
pub async fn create(
    request: &CreatePack,
    default_dir: &Path,
    registry: &Registry,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<CreatedPack> {
    let path = validate(request, default_dir)?;
    registry.ensure_path_free(&path)?;
    let parent = path
        .parent()
        .ok_or_else(|| Error::new(Code::InvalidInput, "destino sem pasta pai"))?;
    fs::create_dir_all(parent).map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    let id = PackId::new();
    let stage = parent.join(format!(".warden-creating-{id}"));
    fs::create_dir(&stage).map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    let result = async {
        let mut manifest = PackManifest::new(request.name.trim(), &request.minecraft);
        manifest.author = request.author.trim().to_owned();
        manifest.description = request.description.trim().to_owned();
        "0.1.0".clone_into(&mut manifest.version);
        if let (Some(loader), Some(version)) = (request.loader, &request.loader_version) {
            let key = match loader {
                Loader::Forge => "forge",
                Loader::NeoForge => "neoforge",
                Loader::Fabric => "fabric",
            };
            manifest
                .versions
                .get_or_insert_with(BTreeMap::new)
                .insert(key.to_owned(), version.clone());
        }
        let mut tx = PackTransaction::new(stage.clone());
        tx.write("pack.toml", manifest.to_toml_string().into_bytes())?;
        tx.write(
            "index.toml",
            PackIndex::default().to_toml_string().into_bytes(),
        )?;
        tx.write(".gitattributes", GITATTRIBUTES_TEMPLATE.as_bytes().to_vec())?;
        tx.write(".packwizignore", packwizignore_template().into_bytes())?;
        tx.write(".gitignore", gitignore_template().into_bytes())?;
        tx.write(".warden/project.toml", project_toml(id).into_bytes())?;
        tx.write(
            "CHANGELOG.md",
            "# Histórico de versões\n".as_bytes().to_vec(),
        )?;
        tx.commit(packwiz, cancel).await?;
        PackRepo::init(
            &stage,
            InitialPoint::Created,
            &Identity::for_pack(&request.author, None),
            Moment::now_utc(),
        )
        .map_err(|e| Error::new(Code::Internal, e.to_string()))?;
        let record = PackRecord {
            id,
            name: request.name.trim().to_owned(),
            path: path.clone(),
            last_test: None,
            extra: BTreeMap::new(),
        };
        publish(&stage, record, registry)?;
        Ok(CreatedPack { id, path })
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}

/// Põe a pasta montada em `stage` no lugar final (`record.path`, inexistente ou vazia) e
/// registra o pack: o último passo de criar e de importar.
///
/// Os arquivos acabaram de ser gravados, e no Windows o antivírus ou o indexador pode segurar um
/// deles por instantes; mover a pasta repete esse erro (ARCHITECTURE §15). Se mover ou registrar
/// falhar, o conteúdo volta para `stage`, que o chamador apaga, e a pasta vazia volta ao lugar.
pub fn publish(stage: &Path, record: PackRecord, registry: &Registry) -> Result<()> {
    let path = record.path.clone();
    let existed = path.is_dir();
    if existed {
        retry_on_sharing_error(|| fs::remove_dir(&path)).map_err(|error| {
            Error::new(Code::Internal, format!("trocar a pasta do pack: {error}"))
        })?;
    }
    let result = rename_with_retry(stage, &path)
        .map_err(|error| {
            Error::new(
                Code::Internal,
                format!("mover o pack para a pasta final: {error}"),
            )
        })
        .and_then(|()| {
            registry.insert(record).inspect_err(|_| {
                if let Err(error) = rename_with_retry(&path, stage) {
                    tracing::warn!(%error, "pack não registrado continua na pasta final");
                }
            })
        });
    if result.is_err()
        && existed
        && let Err(error) = fs::create_dir(&path)
    {
        tracing::warn!(%error, "pasta vazia do pack não recriada");
    }
    result
}

/// Documento mínimo do Warden. Leitores futuros preservam as demais tabelas.
#[must_use]
pub fn project_toml(id: PackId) -> String {
    format!("schemaVersion = 1\nid = \"{id}\"\n")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn destino_padrao_vem_do_nome_e_nada_e_escrito() {
        let temp = tempfile::tempdir().unwrap();
        let path = resolve_destination("Vale Sereno (Beta)", None, temp.path()).unwrap();
        assert_eq!(path, temp.path().join("vale-sereno"));
        assert!(!path.exists());
    }

    fn record(path: &Path) -> PackRecord {
        PackRecord {
            id: PackId::new(),
            name: "Vale".into(),
            path: path.to_path_buf(),
            last_test: None,
            extra: BTreeMap::new(),
        }
    }

    /// Uma pasta de montagem com um arquivo, a pasta final vazia e o registro.
    fn staged(root: &Path) -> (PathBuf, PathBuf, Registry) {
        let stage = root.join(".warden-creating-x");
        fs::create_dir(&stage).unwrap();
        fs::write(stage.join("pack.toml"), b"montado").unwrap();
        let path = root.join("vale");
        fs::create_dir(&path).unwrap();
        (
            stage,
            path,
            Registry::open(root.join("packs.json")).unwrap(),
        )
    }

    #[test]
    fn publicar_troca_a_pasta_vazia_e_registra() {
        let temp = tempfile::tempdir().unwrap();
        let (stage, path, registry) = staged(temp.path());
        publish(&stage, record(&path), &registry).unwrap();
        assert!(!stage.exists());
        assert_eq!(fs::read(path.join("pack.toml")).unwrap(), b"montado");
        assert_eq!(registry.records().len(), 1);
    }

    #[test]
    fn registro_recusado_devolve_a_montagem_e_a_pasta_vazia() {
        let temp = tempfile::tempdir().unwrap();
        let (stage, path, registry) = staged(temp.path());
        registry.insert(record(&path)).unwrap();
        let error = publish(&stage, record(&path), &registry).unwrap_err();
        assert_eq!(error.code, Code::AlreadyRegistered);
        assert_eq!(fs::read(stage.join("pack.toml")).unwrap(), b"montado");
        assert_eq!(fs::read_dir(&path).unwrap().count(), 0);
        assert_eq!(registry.records().len(), 1);
    }

    /// O antivírus segura um arquivo recém-gravado da montagem e o solta em 150 ms: a primeira
    /// tentativa de mover a pasta é recusada, e a publicação espera em vez de jogar o pack fora.
    #[cfg(windows)]
    #[test]
    fn windows_publicar_espera_o_arquivo_preso_da_montagem() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let temp = tempfile::tempdir().unwrap();
        let (stage, path, registry) = staged(temp.path());
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(stage.join("pack.toml"))
            .unwrap();
        let refused = fs::rename(&stage, temp.path().join("outra")).unwrap_err();
        assert!(warden_core::is_windows_sharing_error(&refused), "{refused}");
        let holder = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(held);
        });
        publish(&stage, record(&path), &registry).unwrap();
        holder.join().unwrap();
        assert_eq!(fs::read(path.join("pack.toml")).unwrap(), b"montado");
        assert_eq!(registry.records().len(), 1);
    }

    #[test]
    fn recusas_dizem_o_campo() {
        let temp = tempfile::tempdir().unwrap();
        let long = "a".repeat(65);
        for name in ["", "   ", long.as_str(), "nome\u{7}"] {
            let error = resolve_destination(name, None, temp.path()).unwrap_err();
            assert_eq!(error.code, Code::InvalidInput);
            assert_eq!(error.params["field"], "name");
        }
        // 64 caracteres com acento contam como 64, não como bytes.
        let accented = "é".repeat(64);
        assert!(resolve_destination(&accented, Some(&temp.path().join("x")), temp.path()).is_ok());
        let error =
            resolve_destination("Vale", Some(Path::new("relativa")), temp.path()).unwrap_err();
        assert_eq!(error.params["field"], "path");
        let file = temp.path().join("arquivo");
        fs::write(&file, b"x").unwrap();
        let error = resolve_destination("Vale", Some(&file), temp.path()).unwrap_err();
        assert_eq!(error.code, Code::DestinationNotEmpty);
    }
}
