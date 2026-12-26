//! Registro local dos packs, sem guardar estado de máquina dentro deles.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use warden_core::{PackId, atomic_write, resolve_inside};
use warden_packwiz::read_manifest;
use warden_versioning::{FileChangeKind, PackRepo};

use crate::{Error, ProjectErrorCode as Code, Result};

/// Dados locais de um pack. Campos futuros são preservados ao gravar.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackRecord {
    /// Identificador estável.
    pub id: PackId,
    /// Último nome legível, inclusive se a pasta sumir.
    #[serde(default)]
    pub name: String,
    /// Pasta atual.
    pub path: PathBuf,
    /// Estado do último teste, registrado por L-04.
    #[serde(default)]
    pub last_test: Option<String>,
    /// Preferências e campos de versões futuras.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Situação de uma linha de Meus packs.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum PackStatus {
    /// Pack legível e pasta presente.
    Ready,
    /// Pasta registrada não existe mais.
    FolderMissing,
    /// Manifesto não pôde ser lido.
    InvalidPack,
}

/// Linha pronta para a lista, sem executar diagnóstico.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PackRow {
    /// Identificador.
    pub id: PackId,
    /// Pasta.
    pub path: PathBuf,
    /// Nome legível, quando o manifesto puder ser lido.
    pub name: String,
    /// Versão do Minecraft.
    pub minecraft: Option<String>,
    /// Loader.
    pub loader: Option<String>,
    /// Versão do loader.
    pub loader_version: Option<String>,
    /// Versão do pack.
    pub version: Option<String>,
    /// Última alteração conhecida dos arquivos do pack, em milissegundos Unix.
    pub modified_at_ms: Option<f64>,
    /// Estado da pasta.
    pub status: PackStatus,
    /// Detalhe técnico se o manifesto for inválido.
    pub detail: Option<String>,
    /// Motivo pelo qual o repositório só pode ser aberto para leitura.
    pub read_only_reason: Option<String>,
    /// Quantidade de arquivos alterados desde a última versão salva.
    pub unsaved_files: u32,
    /// Último teste.
    pub last_test: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegistryData {
    #[serde(default = "schema_version")]
    schema_version: u32,
    #[serde(default)]
    packs: Vec<PackRecord>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

/// O `packs.json` estava estragado ao abrir. O arquivo original está em `backup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ListRecovery {
    /// Cópia do arquivo como ele estava.
    pub backup: PathBuf,
    /// `true`: só uma parte não deu para ler, e o resto da lista continua. `false`: a lista
    /// recomeçou vazia.
    pub partial: bool,
}

/// Campos fixos de [`PackRecord`] no JSON; não podem ser usados como chave de `extra`.
const RESERVED_KEYS: [&str; 4] = ["id", "name", "path", "lastTest"];

fn schema_version() -> u32 {
    1
}

fn empty_list() -> RegistryData {
    RegistryData {
        schema_version: schema_version(),
        ..RegistryData::default()
    }
}

/// O que dá para ler de uma lista estragada, registro a registro. `None`: nem o formato da lista
/// se reconhece.
fn salvage(json: &[u8]) -> Option<RegistryData> {
    let Ok(Value::Object(mut fields)) = serde_json::from_slice(json) else {
        return None;
    };
    let Some(Value::Array(packs)) = fields.remove("packs") else {
        return None;
    };
    let schema = fields
        .remove("schemaVersion")
        .and_then(|version| serde_json::from_value(version).ok());
    Some(RegistryData {
        schema_version: schema.unwrap_or_else(schema_version),
        packs: packs
            .into_iter()
            .filter_map(|pack| serde_json::from_value(pack).ok())
            .collect(),
        extra: fields.into_iter().collect(),
    })
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Registro protegido para comandos concorrentes.
#[derive(Debug)]
pub struct Registry {
    path: PathBuf,
    data: Mutex<RegistryData>,
    recovery: Option<ListRecovery>,
}

impl Registry {
    /// Abre `packs.json`; arquivo ausente significa lista vazia.
    ///
    /// Conteúdo estragado não impede o app de abrir: o original vai para
    /// `packs.json.corrompido-<data>`, o que deu para ler continua na lista e
    /// [`Self::recovery`] conta o que houve. Sem conseguir fazer a cópia, é erro, porque a
    /// gravação seguinte apagaria a única lista que existe. Falha ao ler o arquivo (permissão,
    /// disco) também é erro, sem mexer nele.
    pub fn open(path: PathBuf) -> Result<Self> {
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    path,
                    data: Mutex::new(empty_list()),
                    recovery: None,
                });
            }
            Err(e) => return Err(Error::new(Code::Internal, format!("ler packs.json: {e}"))),
        };
        // Editores do Windows podem salvar com BOM, que o JSON não aceita.
        let json = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        let error = match serde_json::from_slice(json) {
            Ok(data) => {
                return Ok(Self {
                    path,
                    data: Mutex::new(data),
                    recovery: None,
                });
            }
            Err(error) => error,
        };
        let backup = back_up_damaged(&path, &bytes, unix_seconds())?;
        let data = salvage(json).unwrap_or_else(empty_list);
        let recovery = ListRecovery {
            backup,
            partial: !data.packs.is_empty(),
        };
        tracing::warn!(
            %error,
            backup = %recovery.backup.display(),
            packs = data.packs.len(),
            "packs.json estragado; a lista segue com o que deu para ler"
        );
        let registry = Self {
            path,
            data: Mutex::new(data.clone()),
            recovery: Some(recovery),
        };
        // Gravada já, para a próxima abertura não fazer outra cópia. Se não der, a lista em
        // memória vale, e a próxima mudança a grava.
        if let Err(error) = registry.save(&data) {
            tracing::warn!(%error, "lista de packs recuperada ainda não gravada");
        }
        Ok(registry)
    }

    /// O que aconteceu com a lista nesta abertura, se o `packs.json` estava estragado (`None`:
    /// lido por inteiro).
    pub fn recovery(&self) -> Option<&ListRecovery> {
        self.recovery.as_ref()
    }

    /// Cópia dos registros, na ordem persistida.
    pub fn records(&self) -> Vec<PackRecord> {
        self.data
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .packs
            .clone()
    }

    /// Busca pelo identificador.
    pub fn get(&self, id: PackId) -> Result<PackRecord> {
        self.records()
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| Error::new(Code::PackNotFound, id.to_string()))
    }

    /// Recusa a pasta de um pack que já está na lista, mesmo que ela não exista mais no disco.
    /// Para conferir antes do trabalho de criar ou importar; o [`Self::insert`] recusa de novo.
    ///
    /// Erro: [`Code::AlreadyRegistered`], com os parâmetros `path` e `name` (o pack da lista).
    pub fn ensure_path_free(&self, path: &Path) -> Result<()> {
        match self
            .records()
            .iter()
            .find(|record| same_path(&record.path, path))
        {
            Some(record) => Err(already_registered(record, path)),
            None => Ok(()),
        }
    }

    /// Registra um pack sem substituir outro ID ou caminho.
    pub fn insert(&self, record: PackRecord) -> Result<()> {
        let mut data = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = data
            .packs
            .iter()
            .find(|p| p.id == record.id || same_path(&p.path, &record.path))
        {
            return Err(already_registered(existing, &record.path));
        }
        let mut updated = data.clone();
        updated.packs.push(record);
        self.save(&updated)?;
        *data = updated;
        Ok(())
    }

    /// Retira só da lista; não escreve na pasta do pack.
    pub fn forget(&self, id: PackId) -> Result<()> {
        let mut data = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        let before = data.packs.len();
        let mut updated = data.clone();
        updated.packs.retain(|p| p.id != id);
        if updated.packs.len() == before {
            return Err(Error::new(Code::PackNotFound, id.to_string()));
        }
        self.save(&updated)?;
        *data = updated;
        Ok(())
    }

    /// Aponta um pack perdido para a sua pasta nova, preservando os dados locais.
    pub fn relocate(&self, id: PackId, path: PathBuf) -> Result<()> {
        let mut data = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        if data
            .packs
            .iter()
            .any(|p| p.id != id && same_path(&p.path, &path))
        {
            return Err(Error::new(
                Code::AlreadyRegistered,
                path.display().to_string(),
            ));
        }
        let mut updated = data.clone();
        let item = updated
            .packs
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| Error::new(Code::PackNotFound, id.to_string()))?;
        item.path = path;
        self.save(&updated)?;
        *data = updated;
        Ok(())
    }

    /// Atualiza o nome legível guardado (usado quando a pasta some), preservando o resto.
    pub fn rename(&self, id: PackId, name: &str) -> Result<()> {
        self.update(id, |record| {
            name.clone_into(&mut record.name);
            Ok(())
        })
    }

    /// Grava o resultado do último teste (`ok`, `crashed`; `None` apaga), registrado pela L-04.
    pub fn set_last_test(&self, id: PackId, value: Option<&str>) -> Result<()> {
        self.update(id, |record| {
            record.last_test = value.map(ToOwned::to_owned);
            Ok(())
        })
    }

    /// Grava (`Some`) ou remove (`None`) uma preferência local em `extra`, preservando as
    /// outras. Os nomes dos campos fixos do registro são recusados, porque `extra` é achatado
    /// no JSON e duplicaria a chave.
    pub fn set_extra(&self, id: PackId, key: &str, value: Option<Value>) -> Result<()> {
        if key.is_empty() || RESERVED_KEYS.contains(&key) {
            return Err(
                Error::new(Code::InvalidInput, format!("chave reservada: {key:?}"))
                    .param("field", "key"),
            );
        }
        self.update(id, |record| {
            match value {
                Some(value) => {
                    record.extra.insert(key.to_owned(), value);
                }
                None => {
                    record.extra.remove(key);
                }
            }
            Ok(())
        })
    }

    /// Aplica uma mudança a um registro e grava; em falha, nada muda na memória.
    fn update(&self, id: PackId, change: impl FnOnce(&mut PackRecord) -> Result<()>) -> Result<()> {
        let mut data = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        let mut updated = data.clone();
        let item = updated
            .packs
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| Error::new(Code::PackNotFound, id.to_string()))?;
        change(item)?;
        self.save(&updated)?;
        *data = updated;
        Ok(())
    }

    /// Monta a lista tolerando pasta ausente e manifesto inválido. As linhas são montadas em
    /// paralelo (cada uma lê o `pack.toml` e o git do pack), na ordem do registro.
    pub fn list(&self) -> Vec<PackRow> {
        let records = self.records();
        let workers = std::thread::available_parallelism()
            .map_or(1, std::num::NonZero::get)
            .clamp(1, 8)
            .min(records.len().max(1));
        let chunk = records.len().div_ceil(workers).max(1);
        std::thread::scope(|scope| {
            let handles: Vec<_> = records
                .chunks(chunk)
                .map(|part| (part, scope.spawn(move || part.iter().map(row).collect())))
                .collect();
            handles
                .into_iter()
                .flat_map(|(part, handle)| {
                    // Montar uma linha não entra em pânico (QUALITY §2); se entrar, os packs do
                    // bloco aparecem como ilegíveis em vez de sumir da lista.
                    handle.join().unwrap_or_else(|_| {
                        part.iter()
                            .map(|record| unreadable(record, "a leitura do pack parou"))
                            .collect::<Vec<_>>()
                    })
                })
                .collect()
        })
    }

    /// A linha de um pack só (a página do pack), sem montar a lista toda.
    pub fn row(&self, id: PackId) -> Result<PackRow> {
        self.get(id).map(|record| row(&record))
    }

    fn save(&self, data: &RegistryData) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(data)
            .map_err(|e| Error::new(Code::Internal, e.to_string()))?;
        atomic_write(&self.path, &bytes).map_err(|e| Error::new(Code::Internal, e.to_string()))
    }
}

/// Guarda o conteúdo da lista estragada em `<lista>.corrompido-<segundos>`, sem substituir uma
/// cópia que já exista.
fn back_up_damaged(path: &Path, bytes: &[u8], stamp: u64) -> Result<PathBuf> {
    let name = |suffix: &str| {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".corrompido-{stamp}{suffix}"));
        path.with_file_name(name)
    };
    let mut backup = name("");
    let mut number = 2_u32;
    // `symlink_metadata` também vê um link quebrado. Só um "não existe" libera o nome.
    while !matches!(
        backup.symlink_metadata(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound
    ) {
        backup = name(&format!("-{number}"));
        number = number
            .checked_add(1)
            .ok_or_else(|| Error::new(Code::Internal, "sem nome livre para a cópia da lista"))?;
    }
    atomic_write(&backup, bytes).map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    Ok(backup)
}

fn already_registered(existing: &PackRecord, path: &Path) -> Error {
    let path = path.display().to_string();
    Error::new(Code::AlreadyRegistered, path.clone())
        .param("path", path)
        .param("name", &existing.name)
}

pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => same_text(a, b, cfg!(windows)),
    }
}

/// Compara os caminhos escritos, quando um deles não está no disco para o sistema resolver. No
/// Windows, maiúsculas e minúsculas dão na mesma pasta.
fn same_text(a: &Path, b: &Path, ignore_case: bool) -> bool {
    if !ignore_case {
        return a == b;
    }
    let folded = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    folded(a) == folded(b)
}

/// Linha de um pack que não deu para ler.
fn unreadable(record: &PackRecord, detail: &str) -> PackRow {
    let mut result = empty_row(record);
    result.status = PackStatus::InvalidPack;
    result.detail = Some(detail.to_owned());
    result
}

fn empty_row(record: &PackRecord) -> PackRow {
    PackRow {
        id: record.id,
        path: record.path.clone(),
        name: record.name.clone(),
        minecraft: None,
        loader: None,
        loader_version: None,
        version: None,
        modified_at_ms: None,
        status: PackStatus::Ready,
        detail: None,
        read_only_reason: None,
        unsaved_files: 0,
        last_test: record.last_test.clone(),
    }
}

/// A linha de Meus packs: só o `pack.toml` e os nomes dos arquivos alterados no git (sem ler o
/// índice, os metafiles nem o conteúdo das alterações: a lista abre em menos de 1 s com 50
/// packs, CA-T02-01).
fn row(record: &PackRecord) -> PackRow {
    let mut result = empty_row(record);
    if !record.path.is_dir() {
        result.status = PackStatus::FolderMissing;
        return result;
    }
    match read_manifest(&record.path) {
        Ok(parsed) => {
            let manifest = parsed.value;
            result.name.clone_from(&manifest.name);
            result.minecraft = manifest.minecraft_version().map(str::to_owned);
            if let Some((loader, version)) = manifest.loaders().first() {
                result.loader = Some(loader.key().to_owned());
                result.loader_version = Some((*version).to_owned());
            }
            result.modified_at_ms = ["pack.toml", manifest.index.file.as_str()]
                .iter()
                .filter_map(|name| resolve_inside(&record.path, name).ok())
                .filter_map(|path| fs::metadata(path).ok())
                .filter_map(|metadata| modified_at_ms(&metadata))
                .reduce(f64::max);
            result.version = Some(manifest.version);
            if let Ok(repo) = PackRepo::open(&record.path) {
                result.read_only_reason =
                    repo.check_writable().err().map(|error| error.to_string());
                if let Ok(files) = repo.files_changed_since_last_version() {
                    result.unsaved_files = u32::try_from(files.len()).unwrap_or(u32::MAX);
                    // Sem `resolve_inside`, que consulta o disco várias vezes por caminho: num pack
                    // nunca salvo, todos os arquivos passam por aqui. Estes caminhos não vêm de um
                    // texto do pack: a libgit2 os achou nesta pasta, e só a data de cada um é lida.
                    result.modified_at_ms = files
                        .iter()
                        .filter(|changed| changed.kind != FileChangeKind::Deleted)
                        .filter_map(|changed| {
                            record.path.join(&changed.path).symlink_metadata().ok()
                        })
                        .filter_map(|metadata| modified_at_ms(&metadata))
                        .chain(result.modified_at_ms)
                        .reduce(f64::max);
                }
            }
        }
        Err(e) => {
            result.status = PackStatus::InvalidPack;
            result.detail = Some(e.to_string());
        }
    }
    result
}

fn modified_at_ms(metadata: &fs::Metadata) -> Option<f64> {
    let time = metadata.modified().ok()?;
    let elapsed = time.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(elapsed.as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry_with_pack(dir: &Path) -> (Registry, PackId) {
        let registry = Registry::open(dir.join("packs.json")).unwrap();
        let id = PackId::new();
        let mut extra = BTreeMap::new();
        extra.insert("futuro".to_owned(), Value::from(1));
        registry
            .insert(PackRecord {
                id,
                name: "Antigo".into(),
                path: dir.join("pack"),
                last_test: Some("ok".into()),
                extra,
            })
            .unwrap();
        (registry, id)
    }

    #[test]
    fn pasta_de_pack_da_lista_nao_esta_livre_mesmo_apagada() {
        let dir = tempfile::tempdir().unwrap();
        let (registry, _) = registry_with_pack(dir.path());
        let taken = dir.path().join("pack");
        assert!(!taken.exists());
        let error = registry.ensure_path_free(&taken).unwrap_err();
        assert_eq!(error.code, Code::AlreadyRegistered);
        assert_eq!(error.params["name"], "Antigo");
        assert_eq!(error.params["path"], taken.display().to_string());
        registry
            .ensure_path_free(&dir.path().join("outro"))
            .unwrap();
    }

    #[test]
    fn caminhos_escritos_ignoram_maiusculas_so_quando_o_sistema_ignora() {
        let (a, b) = (Path::new("/Packs/Ação"), Path::new("/packs/ação/"));
        assert!(same_text(a, b, true));
        assert!(!same_text(a, b, false));
        assert!(!same_text(a, Path::new("/packs/outro"), true));
    }

    #[test]
    fn lista_em_paralelo_mantem_a_ordem_e_row_monta_so_a_linha_pedida() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::open(dir.path().join("packs.json")).unwrap();
        let mut ids = Vec::new();
        for n in 0..23 {
            let path = dir.path().join(format!("p{n}"));
            fs::create_dir(&path).unwrap();
            let manifest = warden_packwiz::PackManifest::new(&format!("Pack {n}"), "1.20.1");
            fs::write(path.join("pack.toml"), manifest.to_toml_string()).unwrap();
            // Índice ilegível: a linha só precisa do `pack.toml`.
            fs::write(path.join("index.toml"), "= = =").unwrap();
            let id = PackId::new();
            ids.push(id);
            registry
                .insert(PackRecord {
                    id,
                    name: format!("Pack {n}"),
                    path,
                    last_test: None,
                    extra: BTreeMap::new(),
                })
                .unwrap();
        }
        let rows = registry.list();
        assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), ids);
        assert!(
            rows.iter()
                .all(|row| matches!(row.status, PackStatus::Ready))
        );
        let row = registry.row(ids[7]).unwrap();
        assert_eq!(row.name, "Pack 7");
        assert_eq!(row.minecraft.as_deref(), Some("1.20.1"));
        assert_eq!(
            registry.row(PackId::new()).unwrap_err().code,
            Code::PackNotFound
        );
    }

    #[test]
    fn ultimo_teste_grava_e_preserva_os_outros_campos() {
        let dir = tempfile::tempdir().unwrap();
        let (registry, id) = registry_with_pack(dir.path());
        registry.set_last_test(id, Some("crashed")).unwrap();
        let reopened = Registry::open(dir.path().join("packs.json")).unwrap();
        let record = reopened.get(id).unwrap();
        assert_eq!(record.last_test.as_deref(), Some("crashed"));
        assert_eq!(record.name, "Antigo");
        assert_eq!(record.extra["futuro"], Value::from(1));
        registry.set_last_test(id, None).unwrap();
        assert_eq!(registry.get(id).unwrap().last_test, None);
        assert!(registry.set_last_test(PackId::new(), Some("ok")).is_err());
    }

    #[test]
    fn rename_grava_e_preserva_os_outros_campos() {
        let dir = tempfile::tempdir().unwrap();
        let (registry, id) = registry_with_pack(dir.path());
        registry.rename(id, "Novo").unwrap();
        let reopened = Registry::open(dir.path().join("packs.json")).unwrap();
        let record = reopened.get(id).unwrap();
        assert_eq!(record.name, "Novo");
        assert_eq!(record.last_test.as_deref(), Some("ok"));
        assert_eq!(record.extra.get("futuro"), Some(&Value::from(1)));
        assert_eq!(
            registry.rename(PackId::new(), "x").unwrap_err().code,
            Code::PackNotFound
        );
    }

    #[test]
    fn set_extra_grava_remove_e_recusa_chave_reservada() {
        let dir = tempfile::tempdir().unwrap();
        let (registry, id) = registry_with_pack(dir.path());
        registry
            .set_extra(
                id,
                "testSettings",
                Some(serde_json::json!({ "memoryMb": 4096 })),
            )
            .unwrap();
        let reopened = Registry::open(dir.path().join("packs.json")).unwrap();
        let record = reopened.get(id).unwrap();
        assert_eq!(record.extra["testSettings"]["memoryMb"], 4096);
        assert_eq!(record.extra.get("futuro"), Some(&Value::from(1)));
        registry.set_extra(id, "testSettings", None).unwrap();
        let reopened = Registry::open(dir.path().join("packs.json")).unwrap();
        let record = reopened.get(id).unwrap();
        assert!(!record.extra.contains_key("testSettings"));
        assert_eq!(record.extra.get("futuro"), Some(&Value::from(1)));
        for key in ["name", "path", "id", "lastTest", ""] {
            assert_eq!(
                registry
                    .set_extra(id, key, Some(Value::from(true)))
                    .unwrap_err()
                    .code,
                Code::InvalidInput,
                "{key}"
            );
        }
        assert_eq!(registry.get(id).unwrap().name, "Antigo");
        assert_eq!(
            registry
                .set_extra(PackId::new(), "x", None)
                .unwrap_err()
                .code,
            Code::PackNotFound
        );
    }

    fn set_modified(path: &Path, when: std::time::SystemTime) {
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(when).unwrap();
    }

    fn unix_ms(when: std::time::SystemTime) -> f64 {
        let elapsed = when.duration_since(std::time::UNIX_EPOCH).unwrap();
        elapsed.as_secs_f64() * 1000.0
    }

    /// Um pack com git na pasta `pack` do registro, no ponto inicial.
    fn versioned_pack(dir: &Path) -> (Registry, PackId, PackRepo) {
        let (registry, id) = registry_with_pack(dir);
        let root = dir.join("pack");
        fs::create_dir_all(root.join("config")).unwrap();
        let manifest = warden_packwiz::PackManifest::new("Vale", "1.20.1");
        fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
        fs::write(root.join("index.toml"), "").unwrap();
        fs::write(root.join("config/a.toml"), "a = 1\n").unwrap();
        fs::write(root.join("config/b.toml"), "b = 1\n").unwrap();
        let repo = PackRepo::init(
            &root,
            warden_versioning::InitialPoint::Imported,
            &warden_versioning::Identity::for_pack("Vale", None),
            warden_versioning::Moment::now_utc(),
        )
        .unwrap();
        (registry, id, repo)
    }

    #[test]
    fn data_da_linha_e_a_do_arquivo_alterado_mais_novo() {
        let dir = tempfile::tempdir().unwrap();
        let (registry, id, repo) = versioned_pack(dir.path());
        let root = dir.path().join("pack");
        fs::write(root.join("config/c.toml"), "c = 1\n").unwrap();
        repo.save_version(&warden_versioning::SaveVersion {
            version: "1.0.0",
            tag_message: "Primeira versão",
            identity: &warden_versioning::Identity::for_pack("Vale", None),
            when: warden_versioning::Moment::now_utc(),
            mark_final: false,
        })
        .unwrap();
        fs::remove_file(root.join("config/a.toml")).unwrap();
        fs::write(root.join("config/b.toml"), "b = 22\n").unwrap();
        let future = std::time::SystemTime::now() + std::time::Duration::from_hours(1);
        set_modified(&root.join("config/b.toml"), future);

        let row = registry.row(id).unwrap();

        assert_eq!(row.unsaved_files, 2);
        let shown = row.modified_at_ms.unwrap();
        assert!((shown - unix_ms(future)).abs() < 1000.0, "{shown}");
    }

    // A data é a do próprio item, sem seguir o caminho até o destino: um link quebrado, que o
    // git lista como arquivo alterado, também tem data.
    #[cfg(unix)]
    #[test]
    fn data_do_arquivo_alterado_e_lida_sem_resolver_o_caminho() {
        let dir = tempfile::tempdir().unwrap();
        let (registry, id, _repo) = versioned_pack(dir.path());
        let root = dir.path().join("pack");
        let past = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        for folder in [root.clone(), root.join("config")] {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_file() {
                    set_modified(&path, past);
                }
            }
        }
        assert_eq!(
            registry.row(id).unwrap().modified_at_ms,
            Some(unix_ms(past))
        );

        std::os::unix::fs::symlink("nao-existe", root.join("config/link.toml")).unwrap();

        let shown = registry.row(id).unwrap().modified_at_ms.unwrap();
        assert!(shown > unix_ms(past), "{shown}");
    }

    /// As cópias da lista estragada que ficaram na pasta, com o conteúdo.
    fn damaged_copies(dir: &Path) -> Vec<Vec<u8>> {
        fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("packs.json.corrompido-")
            })
            .map(|entry| fs::read(entry.path()).unwrap())
            .collect()
    }

    #[test]
    fn lista_ilegivel_abre_vazia_com_o_original_guardado() {
        for broken in [
            &b"{ quebrado"[..],
            b"",
            b"\0\0\0\0",
            b"[]",
            br#"{"packs":7}"#,
            // O formato se reconhece, mas nenhum registro se salva.
            br#"{"packs":[{"path":null}]}"#,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("packs.json");
            fs::write(&path, broken).unwrap();

            let registry = Registry::open(path.clone()).unwrap();

            assert!(registry.records().is_empty());
            assert_eq!(damaged_copies(dir.path()), [broken]);
            let recovery = registry.recovery().unwrap();
            assert!(!recovery.partial);
            assert_eq!(fs::read(&recovery.backup).unwrap(), broken);

            // O aviso é de uma abertura só: a seguinte já lê a lista nova.
            registry.insert(record_in(dir.path(), "novo")).unwrap();
            let reopened = Registry::open(path).unwrap();
            assert_eq!(reopened.records().len(), 1);
            assert!(reopened.recovery().is_none());
            assert_eq!(damaged_copies(dir.path()).len(), 1);
        }
    }

    #[test]
    fn registro_ruim_sai_da_lista_e_os_outros_ficam() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("packs.json");
        let id = PackId::new();
        let original = serde_json::json!({
            "schemaVersion": 1,
            "futuroDaLista": true,
            "packs": [
                { "id": PackId::new(), "name": "Sem pasta", "path": null },
                { "id": id, "name": "Bom", "path": "/packs/bom", "lastTest": "ok", "futuro": 1 },
                7,
            ],
        })
        .to_string();
        fs::write(&path, &original).unwrap();

        let registry = Registry::open(path.clone()).unwrap();

        assert_eq!(registry.records().len(), 1);
        assert_eq!(damaged_copies(dir.path()), [original.as_bytes()]);
        let recovery = registry.recovery().unwrap();
        assert!(recovery.partial);
        assert_eq!(fs::read_to_string(&recovery.backup).unwrap(), original);
        // A lista consertada já está no disco: abrir de novo não faz outra cópia nem avisa.
        let reopened = Registry::open(path.clone()).unwrap();
        assert!(reopened.recovery().is_none());
        assert_eq!(damaged_copies(dir.path()).len(), 1);
        let record = reopened.get(id).unwrap();
        assert_eq!(record.name, "Bom");
        assert_eq!(record.last_test.as_deref(), Some("ok"));
        assert_eq!(record.extra["futuro"], Value::from(1));
        let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["futuroDaLista"], Value::from(true));
    }

    #[test]
    fn lista_salva_com_bom_abre_normalmente() {
        let dir = tempfile::tempdir().unwrap();
        let (_, id) = registry_with_pack(dir.path());
        let path = dir.path().join("packs.json");
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend(fs::read(&path).unwrap());
        fs::write(&path, bytes).unwrap();

        let registry = Registry::open(path).unwrap();

        assert_eq!(registry.get(id).unwrap().name, "Antigo");
        assert!(registry.recovery().is_none());
        assert!(damaged_copies(dir.path()).is_empty());
    }

    #[test]
    fn copia_da_lista_estragada_nunca_substitui_outra() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("packs.json");
        let first = back_up_damaged(&path, b"primeira", 1_700_000_000).unwrap();
        let second = back_up_damaged(&path, b"segunda", 1_700_000_000).unwrap();
        let third = back_up_damaged(&path, b"terceira", 1_700_000_000).unwrap();
        assert_eq!(
            first.file_name().unwrap(),
            "packs.json.corrompido-1700000000"
        );
        assert_eq!(fs::read(first).unwrap(), b"primeira");
        assert_eq!(fs::read(second).unwrap(), b"segunda");
        assert_eq!(fs::read(third).unwrap(), b"terceira");
    }

    // Sem a cópia, a gravação seguinte apagaria a única lista que existe: continua sendo erro.
    #[cfg(unix)]
    #[test]
    fn lista_ilegivel_que_nao_da_para_copiar_e_erro_e_fica_intacta() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        fs::create_dir(&config).unwrap();
        let path = config.join("packs.json");
        fs::write(&path, b"{ quebrado").unwrap();
        fs::set_permissions(&config, fs::Permissions::from_mode(0o555)).unwrap();
        // Quem ignora as permissões (root) não tem como ver esta falha.
        let blocked = fs::write(config.join("teste"), b"").is_err();
        let opened = Registry::open(path.clone());
        fs::set_permissions(&config, fs::Permissions::from_mode(0o755)).unwrap();
        if blocked {
            assert!(opened.is_err());
            assert_eq!(fs::read(&path).unwrap(), b"{ quebrado");
        }
    }

    #[test]
    fn falha_ao_ler_a_lista_continua_sendo_erro() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("packs.json");
        fs::create_dir(&path).unwrap();
        assert_eq!(Registry::open(path).unwrap_err().code, Code::Internal);
        assert!(damaged_copies(dir.path()).is_empty());
    }

    fn record_in(dir: &Path, name: &str) -> PackRecord {
        PackRecord {
            id: PackId::new(),
            name: name.to_owned(),
            path: dir.join(name),
            last_test: None,
            extra: BTreeMap::new(),
        }
    }
}
