//! Inspeção e entrada de packs packwiz existentes.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Serialize;
use toml_edit::{DocumentMut, value};
use warden_core::{PackId, remove_temp_files};
use warden_packwiz::hygiene::{
    GITATTRIBUTES_TEMPLATE, ensure_required_block, gitignore_template, missing_patterns,
    packwizignore_template,
};
use warden_packwiz::{
    Loader, PACKWIZIGNORE_FILE, appended_lines, ignore_text, line_ending, read_ignore_file,
    read_pack,
};
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo};

use crate::create::project_toml;
use crate::hygiene::{HygieneFinding, findings};
use crate::registry::{PackRecord, Registry};
use crate::transaction::PackTransaction;
use crate::{Error, ProjectErrorCode as Code, Result};

/// Diagnóstico de uma pasta antes de importar, sem alterações no disco.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    /// Pasta proposta.
    pub path: PathBuf,
    /// Nome do pack.
    pub name: String,
    /// Minecraft.
    pub minecraft: Option<String>,
    /// Loader ou `null` para vanilla.
    pub loader: Option<String>,
    /// Arquivos que a higiene propõe limpar, com tamanho e motivo (SPEC T04, passo 3).
    pub hygiene: Vec<HygieneFinding>,
    /// Controles padrão ausentes; o bloco obrigatório é aplicado sempre.
    pub missing_controls: Vec<String>,
    /// Proposta para cada arquivo de controle ausente ou diferente.
    pub control_diffs: Vec<ControlDiff>,
    /// Git existente em estado que impede alterações.
    pub read_only_reason: Option<String>,
}

/// Mudança proposta em um arquivo de controle, apresentada antes de aplicar.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ControlDiff {
    /// Caminho relativo.
    pub path: String,
    /// Conteúdo atual, ou `null` se não existe.
    pub current: Option<String>,
    /// Conteúdo proposto, preservando padrões adicionais do usuário.
    pub suggested: String,
}

/// Resultado da importação.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportedPack {
    /// Identificador registrado.
    pub id: PackId,
    /// Pasta registrada.
    pub path: PathBuf,
    /// Um ID de uma cópia foi substituído.
    pub copied_id_replaced: bool,
    /// A pasta é de um pack da lista que não está mais na pasta antiga: o registro dele passou
    /// a apontar para ela, com o mesmo identificador.
    pub relocated: bool,
    /// Linhas acrescentadas ao bloco obrigatório.
    pub required_ignore_added: Vec<String>,
    /// Estado somente leitura do git.
    pub read_only_reason: Option<String>,
}

/// Lê o identificador de `.warden/project.toml` sem descartar tabelas futuras.
pub fn project_id(path: &Path) -> Result<Option<PackId>> {
    let text = match fs::read_to_string(path.join(".warden/project.toml")) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::new(Code::InvalidPack, e.to_string())),
    };
    let doc = text
        .parse::<DocumentMut>()
        .map_err(|e| Error::new(Code::InvalidPack, format!(".warden/project.toml: {e}")))?;
    let id = doc
        .get("id")
        .and_then(|value| value.as_str())
        .ok_or_else(|| Error::new(Code::InvalidPack, ".warden/project.toml sem id"))?
        .parse()
        .map_err(|e| Error::new(Code::InvalidPack, format!("id inválido: {e}")))?;
    Ok(Some(id))
}

/// Confere o manifesto e o loader antes de qualquer escrita.
pub fn preview(path: &Path) -> Result<ImportPreview> {
    let pack = read_pack(path).map_err(|e| Error::new(Code::InvalidPack, e.to_string()))?;
    let loaders = pack.pack.value.loaders();
    if loaders.len() > 1 {
        return Err(
            Error::new(Code::UnsupportedLoader, "o pack contém mais de um loader")
                .param("reason", "multiple"),
        );
    }
    if let Some((loader, _)) = loaders.first()
        && matches!(loader, Loader::Quilt | Loader::LiteLoader)
    {
        return Err(Error::new(
            Code::UnsupportedLoader,
            format!("{} ainda não é suportado", loader.key()),
        )
        .param("loader", loader.key()));
    }
    let unknown_loader = pack.pack.value.versions.as_ref().is_some_and(|versions| {
        versions
            .keys()
            .any(|key| key != "minecraft" && !Loader::ALL.iter().any(|loader| loader.key() == key))
    });
    if unknown_loader {
        return Err(
            Error::new(Code::UnsupportedLoader, "loader desconhecido").param("reason", "unknown")
        );
    }
    let hygiene = findings(path, pack.index.as_ref().ok().map(|index| &index.value))?;
    let missing_controls = [".gitattributes", ".packwizignore", ".gitignore"]
        .into_iter()
        .filter(|name| !path.join(name).exists())
        .map(str::to_owned)
        .collect();
    let control_diffs = control_changes(path)?
        .into_iter()
        .map(|change| change.diff)
        .collect();
    let read_only_reason = PackRepo::open(path)
        .ok()
        .and_then(|repo| repo.check_writable().err().map(|e| e.to_string()));
    Ok(ImportPreview {
        path: path.to_path_buf(),
        name: pack.pack.value.name.clone(),
        minecraft: pack.pack.value.minecraft_version().map(str::to_owned),
        loader: loaders.first().map(|(loader, _)| loader.key().to_owned()),
        hygiene,
        missing_controls,
        control_diffs,
        read_only_reason,
    })
}

/// Mudança em um arquivo de controle: o que a pessoa vê e o que se grava.
struct ControlChange {
    diff: ControlDiff,
    /// Conteúdo a gravar. Não é o texto de `diff.suggested`: num arquivo fora de UTF-8 aquele
    /// texto já perdeu os caracteres acentuados.
    bytes: Vec<u8>,
}

fn control_changes(path: &Path) -> Result<Vec<ControlChange>> {
    let mut result = Vec::new();
    for (name, template) in [
        (".gitattributes", GITATTRIBUTES_TEMPLATE.to_owned()),
        (PACKWIZIGNORE_FILE, packwizignore_template()),
        (".gitignore", gitignore_template()),
    ] {
        let original = read_ignore_file(&path.join(name)).map_err(|e| invalid_pack(&e))?;
        let Some(original) = original else {
            result.push(ControlChange {
                diff: ControlDiff {
                    path: name.to_owned(),
                    current: None,
                    suggested: template.clone(),
                },
                bytes: template.into_bytes(),
            });
            continue;
        };
        let Ok(current) = ignore_text(name, &original) else {
            // Linhas em UTF-8 no fim de um arquivo em UTF-16 só estragariam o texto.
            tracing::warn!(
                arquivo = name,
                "arquivo de controle em UTF-16 fica como está"
            );
            continue;
        };
        let (suggested, bytes) = if name == ".gitattributes" {
            (template.clone(), template.into_bytes())
        } else {
            let added = appended_lines(
                &current,
                &missing_lines(&current, &template),
                line_ending(&current),
            );
            let mut bytes = original.clone();
            bytes.extend_from_slice(added.as_bytes());
            (format!("{current}{added}"), bytes)
        };
        if bytes != original {
            result.push(ControlChange {
                diff: ControlDiff {
                    path: name.to_owned(),
                    current: Some(current.into_owned()),
                    suggested,
                },
                bytes,
            });
        }
    }
    Ok(result)
}

fn invalid_pack(error: &warden_packwiz::Error) -> Error {
    Error::new(Code::InvalidPack, error.to_string())
}

/// Os padrões do modelo que o arquivo ainda não tem.
fn missing_lines<'a>(current: &str, template: &'a str) -> Vec<&'a str> {
    let patterns: Vec<&str> = template
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    missing_patterns(current, &patterns)
}

/// Relação da pasta aberta com os packs da lista, pelo identificador do `project.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// Nenhum pack da lista usa o identificador.
    New,
    /// O pack da lista com o mesmo identificador continua na pasta dele: esta é uma cópia.
    Copy,
    /// O pack da lista não está mais na pasta dele: esta é a pasta dele, movida ou renomeada.
    Moved,
}

/// Diz se a pasta registrada ainda é a do pack `id`. Mover um pack pode deixar a pasta antiga
/// vazia, e outro pack pode ocupar o lugar. Na dúvida, ainda é: tomar uma cópia pelo original
/// tiraria o original da lista.
fn still_holds(path: &Path, id: PackId) -> bool {
    if !path.is_dir() {
        return false;
    }
    match project_id(path) {
        Ok(Some(found)) => found == id,
        // Um pack aberto só para leitura entra na lista sem ganhar `project.toml`.
        Ok(None) => path.join("pack.toml").try_exists().unwrap_or(true),
        Err(_) => true,
    }
}

/// Descobre a origem e o identificador com que a pasta entra na lista.
fn identify(original_id: Option<PackId>, registry: &Registry) -> (Origin, PackId) {
    let Some(id) = original_id else {
        return (Origin::New, PackId::new());
    };
    match registry.records().iter().find(|record| record.id == id) {
        None => (Origin::New, id),
        Some(record) if still_holds(&record.path, id) => (Origin::Copy, PackId::new()),
        Some(_) => (Origin::Moved, id),
    }
}

/// Grava a pasta no registro. Um pack movido guarda o último teste e as preferências locais.
fn register(
    registry: &Registry,
    origin: Origin,
    id: PackId,
    name: &str,
    path: &Path,
) -> Result<()> {
    if origin == Origin::Moved {
        return registry.relocate(id, path.to_path_buf());
    }
    registry.insert(PackRecord {
        id,
        name: name.to_owned(),
        path: path.to_path_buf(),
        last_test: None,
        extra: BTreeMap::new(),
    })
}

/// Registra uma pasta. Se ela for a de um pack da lista que mudou de lugar, atualiza o registro
/// dele em vez de criar outro. `add_controls` inclui modelos ausentes; com `false`, só o bloco obrigatório.
pub async fn import(path: &Path, add_controls: bool, registry: &Registry) -> Result<ImportedPack> {
    let inspection = preview(path)?;
    if registry
        .records()
        .iter()
        .any(|p| p.path.canonicalize().ok() == path.canonicalize().ok())
    {
        return Err(Error::new(
            Code::AlreadyRegistered,
            path.display().to_string(),
        ));
    }
    let project_path = path.join(".warden/project.toml");
    let old_project = match fs::read_to_string(&project_path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(Error::new(Code::Internal, e.to_string())),
    };
    let original_id = old_project
        .as_deref()
        .and_then(|text| text.parse::<DocumentMut>().ok())
        .and_then(|doc| doc.get("id")?.as_str()?.parse::<PackId>().ok());
    let (origin, id) = identify(original_id, registry);
    if inspection.read_only_reason.is_some() {
        register(registry, origin, id, &inspection.name, path)?;
        return Ok(ImportedPack {
            id,
            path: path.to_path_buf(),
            copied_id_replaced: origin == Origin::Copy,
            relocated: origin == Origin::Moved,
            required_ignore_added: Vec::new(),
            read_only_reason: inspection.read_only_reason,
        });
    }
    cleanup_temp_files(path)?;
    let mut tx = PackTransaction::new(path.to_path_buf());
    if old_project.is_none() {
        tx.write(".warden/project.toml", project_toml(id).into_bytes())?;
    } else if origin == Origin::Copy {
        let mut doc = old_project
            .unwrap_or_default()
            .parse::<DocumentMut>()
            .map_err(|e| Error::new(Code::InvalidPack, format!(".warden/project.toml: {e}")))?;
        doc["id"] = value(id.to_string());
        tx.write(".warden/project.toml", doc.to_string().into_bytes())?;
    }
    if add_controls {
        for change in control_changes(path)? {
            tx.write(&change.diff.path, change.bytes)?;
        }
    }
    let before_ignore =
        read_ignore_file(&path.join(PACKWIZIGNORE_FILE)).map_err(|e| invalid_pack(&e))?;
    let before_ignore = before_ignore
        .as_deref()
        .map(|bytes| ignore_text(PACKWIZIGNORE_FILE, bytes))
        .transpose()
        .map_err(|e| invalid_pack(&e))?;
    let required_ignore_added = ensure_required_block(before_ignore.as_deref())
        .added
        .into_iter()
        .map(str::to_owned)
        .collect();
    tx.commit_without_refresh().await?;
    if !path.join(".git").exists() {
        PackRepo::init(
            path,
            InitialPoint::Imported,
            &Identity::for_pack(&inspection.name, None),
            Moment::now_utc(),
        )
        .map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    }
    register(registry, origin, id, &inspection.name, path)?;
    Ok(ImportedPack {
        id,
        path: path.to_path_buf(),
        copied_id_replaced: origin == Origin::Copy,
        relocated: origin == Origin::Moved,
        required_ignore_added,
        read_only_reason: inspection.read_only_reason,
    })
}

/// Apaga os `.warden-tmp` que sobraram na pasta do pack. A pasta precisa existir.
fn cleanup_temp_files(root: &Path) -> Result<usize> {
    let entries = fs::read_dir(root).map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    cleanup_listed(root, entries)
}

fn cleanup_subfolder(dir: &Path) -> Result<usize> {
    match fs::read_dir(dir) {
        Ok(entries) => cleanup_listed(dir, entries),
        // Sumiu entre a listagem e a limpeza: já está limpa (QUALITY §13.9).
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(0),
        Err(e) => Err(Error::new(Code::Internal, e.to_string())),
    }
}

fn cleanup_listed(dir: &Path, entries: fs::ReadDir) -> Result<usize> {
    let mut removed =
        remove_temp_files(dir).map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::new(Code::Internal, e.to_string()))?;
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(Error::new(Code::Internal, e.to_string())),
        };
        if kind.is_dir() && entry.file_name() != ".git" {
            removed += cleanup_subfolder(&entry.path())?;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limpeza_de_temporarios_tolera_a_subpasta_que_some() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("config")).unwrap();
        fs::write(dir.path().join("config/a.toml.1-0.warden-tmp"), "x").unwrap();
        fs::create_dir(dir.path().join("some")).unwrap();
        // As pastas já listadas; uma some antes de a limpeza entrar nela.
        let listed: Vec<PathBuf> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        fs::remove_dir(dir.path().join("some")).unwrap();
        let removed: usize = listed
            .iter()
            .map(|path| cleanup_subfolder(path).unwrap())
            .sum();
        assert_eq!(removed, 1);
        // A pasta do pack não some: sem ela, é erro.
        assert!(cleanup_temp_files(&dir.path().join("some")).is_err());
    }
}
