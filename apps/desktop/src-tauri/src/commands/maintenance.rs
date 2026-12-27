//! Manutenção dos mods (SPEC T29; ADR-0042; ARCHITECTURE §21.2): `maintenance_check`.
//!
//! - Modrinth: dois lotes (`GET /projects?ids=` e `POST /version_files`), com o resultado guardado
//!   por 24 h no cache de metadados. CurseForge: dois lotes (`POST /mods` e `POST /mods/files`),
//!   uma vez por execução do Warden, **só na memória** (termos da API).
//! - `force` ("Verificar agora" e, na publicação, sempre) consulta as duas de novo.
//! - Os lotes omitem sem avisar: o que foi pedido e não voltou é o que sumiu. Uma consulta que
//!   falha não vira omissão: vale o resultado anterior, com a data dele, ou nenhum.
//! - A trava do pack só cobre a leitura dos `.pw.toml`, nunca a rede (ADR-0078).
//!
//! O resultado não se mistura com o relatório do pré-teste, que vai para o disco.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;
use warden_catalog::Refresh;
use warden_core::PackId;
use warden_curseforge::CurseforgeClient;
use warden_diagnostics::Finding;
use warden_diagnostics::maintenance::{ModrinthEvidence, Observation, Releases};
use warden_modrinth::{HashAlgorithm, ModrinthClient, PROJECT_TTL};
use warden_packwiz::Metafile;
use warden_project::inventory::{InventoryItem, ItemSource, read_mod_files};

use super::diagnostics::report::{
    ReportFinding, ReportItem, apply_ignored, finding_id, read_ignored,
};
use super::inventory::{curseforge, pack_root};
use crate::error::AppError;
use crate::state::AppState;

/// Projeto e arquivo na CurseForge.
type CurseKey = (u64, u64);
/// O que a CurseForge respondeu sobre cada arquivo, e quando (milissegundos desde 1970).
type CurseEvidence = HashMap<CurseKey, (u64, Observation)>;

/// O que a CurseForge respondeu nesta execução, por pack (só memória). A trava de cada pack
/// também impede que duas verificações dele peçam a mesma coisa ao mesmo tempo.
#[derive(Debug, Default)]
pub(crate) struct Session {
    packs: Mutex<HashMap<PackId, Arc<tokio::sync::Mutex<CurseEvidence>>>>,
}

impl Session {
    fn pack(&self, pack: PackId) -> Arc<tokio::sync::Mutex<CurseEvidence>> {
        let mut packs = self.packs.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(packs.entry(pack).or_default())
    }
}

/// O arquivo exato que um mod do Modrinth aponta.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct ModrinthKey {
    project: String,
    algorithm: HashAlgorithm,
    hash: String,
}

impl ModrinthKey {
    /// `None`: o metafile não tem um projeto e um hash que dê para perguntar ao Modrinth.
    fn read(file: &Metafile) -> Option<Self> {
        let (project, _) = file.modrinth_ids()?;
        let hash = file.download.hash.trim().to_ascii_lowercase();
        let algorithm = match file.download.hash_format.to_ascii_lowercase().as_str() {
            "sha512" if hash.len() == 128 => HashAlgorithm::Sha512,
            "sha1" if hash.len() == 40 => HashAlgorithm::Sha1,
            _ => return None,
        };
        (hash.bytes().all(|b| b.is_ascii_hexdigit()) && !project.trim().is_empty()).then(|| Self {
            project: project.into(),
            algorithm,
            hash,
        })
    }
}

/// Um resultado do Modrinth guardado no cache de metadados. Nunca leva dados da CurseForge.
#[derive(Serialize, Deserialize)]
struct Saved {
    key: ModrinthKey,
    at: u64,
    evidence: ModrinthEvidence,
}

/// O que perguntar sobre um mod.
enum Lookup {
    Modrinth(ModrinthKey),
    Curseforge(CurseKey),
    /// Sem os IDs ou o hash no metafile: fica "Não verificado".
    Unreadable,
}

/// Os mods do pack, lidos do disco.
struct Mods {
    checkable: Vec<(InventoryItem, Lookup)>,
    /// Arquivos do computador e links diretos: não têm manutenção.
    local: u32,
}

impl Mods {
    fn read(root: &Path) -> Result<Self, AppError> {
        let mut mods = Self {
            checkable: Vec::new(),
            local: 0,
        };
        for (item, file) in read_mod_files(root).map_err(|e| AppError::from_domain(&e))? {
            let file = file.as_ref();
            let lookup = match item.source {
                ItemSource::Url | ItemSource::Local => {
                    mods.local += 1;
                    continue;
                }
                ItemSource::Modrinth => file.and_then(ModrinthKey::read).map(Lookup::Modrinth),
                ItemSource::Curseforge => file
                    .and_then(Metafile::curseforge_ids)
                    .map(|(project, file)| Lookup::Curseforge((project.into(), file.into()))),
            };
            mods.checkable
                .push((item, lookup.unwrap_or(Lookup::Unreadable)));
        }
        Ok(mods)
    }

    fn modrinth(&self) -> HashSet<&ModrinthKey> {
        self.checkable
            .iter()
            .filter_map(|(_, lookup)| match lookup {
                Lookup::Modrinth(key) => Some(key),
                _ => None,
            })
            .collect()
    }

    fn curseforge(&self) -> BTreeSet<CurseKey> {
        self.checkable
            .iter()
            .filter_map(|(_, lookup)| match lookup {
                Lookup::Curseforge(key) => Some(*key),
                _ => None,
            })
            .collect()
    }
}

/// Por que uma plataforma não respondeu nesta verificação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub(crate) enum SourceProblem {
    /// Falta a chave da CurseForge.
    MissingKey,
    /// Sem conexão, tempo esgotado, limite ou serviço fora do ar.
    Offline,
    /// Outra falha (chave recusada, resposta que não deu para ler).
    Failed {
        /// O erro, para a interface mostrar.
        error: AppError,
    },
}

/// Um mod do Modrinth ou da CurseForge.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MaintenanceItem {
    /// Caminho do metafile (a chave do item no inventário).
    pub(crate) path: String,
    pub(crate) source: ItemSource,
    /// De quando é a resposta (`None`: não verificado).
    #[specta(type = Option<specta_typescript::Number>)]
    pub(crate) checked_at_ms: Option<u64>,
    /// Data (RFC 3339) do arquivo mais novo do projeto (CurseForge) ou da última atualização
    /// dele (Modrinth).
    pub(crate) latest_file: Option<String>,
    /// A situação (`None`: nada a dizer, ou não verificado).
    pub(crate) finding: Option<ReportFinding>,
}

/// A manutenção dos mods de um pack.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MaintenanceReport {
    pub(crate) items: Vec<MaintenanceItem>,
    /// Arquivos do computador e links diretos.
    pub(crate) local: u32,
    /// A versão final mais nova do Minecraft (`None`: sem o catálogo).
    pub(crate) latest_release: Option<String>,
    pub(crate) modrinth: Option<SourceProblem>,
    pub(crate) curseforge: Option<SourceProblem>,
}

/// A manutenção dos mods. `force` é o "Verificar agora": ignora o que está guardado.
#[tauri::command]
#[specta::specta]
pub(crate) async fn maintenance_check(
    state: State<'_, AppState>,
    pack_id: PackId,
    force: bool,
) -> Result<MaintenanceReport, AppError> {
    check(&state, pack_id, force).await
}

pub(crate) async fn check(
    state: &AppState,
    pack: PackId,
    force: bool,
) -> Result<MaintenanceReport, AppError> {
    let session = state.maintenance.pack(pack);
    let mut memory = session.lock().await;
    let (mods, ignored) = {
        let _lock = state.locks.read(pack).await;
        let root = pack_root(state, pack)?;
        tokio::task::spawn_blocking(move || {
            Ok::<_, AppError>((Mods::read(&root)?, read_ignored(&root)))
        })
        .await
        .map_err(|error| AppError::internal(format!("ler os mods: {error}")))??
    };
    let at = millis(SystemTime::now());
    let modrinth_keys = mods.modrinth();
    let curse_keys = mods.curseforge();
    let client = if curse_keys.is_empty() {
        None
    } else {
        Some(curseforge(state)?)
    };
    let modrinth = check_modrinth(&state.modrinth, pack, &modrinth_keys, at, force);
    let curse = check_curseforge(client.as_ref(), &curse_keys, &mut memory, at, force);
    let catalog = async {
        if modrinth_keys.is_empty() && curse_keys.is_empty() {
            return None;
        }
        // Sem o manifesto, só não se diz quem ficou para trás do Minecraft mais novo.
        state
            .catalog
            .minecraft_versions(Refresh::IfStale, None)
            .await
            .ok()
    };
    let ((saved, modrinth_problem), curse_problem, catalog) =
        tokio::join!(modrinth, curse, catalog);
    let releases = catalog.as_ref().map(Releases::from).unwrap_or_default();
    let modrinth: HashMap<&ModrinthKey, (u64, Observation)> = saved
        .iter()
        .map(|row| {
            let data = Observation::from(row.evidence.clone());
            (&row.key, (row.at, data))
        })
        .collect();
    let mut items: Vec<MaintenanceItem> = mods
        .checkable
        .iter()
        .map(|(item, lookup)| {
            let data = match lookup {
                Lookup::Modrinth(key) => modrinth.get(key),
                Lookup::Curseforge(key) => memory.get(key),
                Lookup::Unreadable => None,
            };
            let finding = data
                .and_then(|(at, data)| {
                    // A data da resposta, que sem internet pode ser antiga (a mesma do texto).
                    let checked = UNIX_EPOCH + Duration::from_millis(*at);
                    data.classify(&item.path, checked, &releases)
                })
                .map(|finding| entry(finding, item, &ignored));
            MaintenanceItem {
                path: item.path.clone(),
                source: item.source,
                checked_at_ms: data.map(|(at, _)| *at),
                latest_file: data.and_then(|(_, data)| data.latest_file().map(str::to_owned)),
                finding,
            }
        })
        .collect();
    items.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(MaintenanceReport {
        items,
        local: mods.local,
        latest_release: catalog.and_then(|catalog| catalog.latest_release),
        modrinth: modrinth_problem,
        curseforge: curse_problem,
    })
}

/// O achado como a interface o mostra, com o "ignorado por você" do pack.
fn entry(finding: Finding, item: &InventoryItem, ignored: &BTreeSet<String>) -> ReportFinding {
    let items = vec![ReportItem {
        path: Some(item.path.clone()),
        name: item.name.clone(),
    }];
    let mut entry = ReportFinding {
        id: finding_id(&finding, &items),
        finding,
        items,
        pattern: None,
        labels: BTreeMap::new(),
        ignored: false,
    };
    apply_ignored(std::slice::from_mut(&mut entry), ignored);
    entry
}

fn millis(time: SystemTime) -> u64 {
    u64::try_from(
        time.duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or_default()
}

/// Os resultados do Modrinth destes arquivos: os guardados há menos de 24 h e, para o resto,
/// os lotes. Se eles falham, ficam os guardados (mesmo vencidos) e o motivo da falha.
async fn check_modrinth(
    client: &ModrinthClient,
    pack: PackId,
    keys: &HashSet<&ModrinthKey>,
    at: u64,
    force: bool,
) -> (Vec<Saved>, Option<SourceProblem>) {
    if keys.is_empty() {
        return (Vec::new(), None);
    }
    let kind = format!("maintenance-v1/{pack}");
    let mut saved: Vec<Saved> = match client.cache() {
        Some(cache) => cache
            .tag(&kind)
            .await
            .ok()
            .flatten()
            .and_then(|row| serde_json::from_str(&row.value).ok())
            .unwrap_or_default(),
        None => Vec::new(),
    };
    saved.retain(|row| keys.contains(&row.key));
    let ttl = PROJECT_TTL.as_millis();
    let fresh: HashSet<&ModrinthKey> = saved
        .iter()
        .filter(|row| {
            !force
                && at
                    .checked_sub(row.at)
                    .is_some_and(|age| u128::from(age) < ttl)
        })
        .map(|row| &row.key)
        .collect();
    let pending: Vec<ModrinthKey> = keys
        .iter()
        .filter(|key| !fresh.contains(*key))
        .map(|key| (*key).clone())
        .collect();
    if pending.is_empty() {
        return (saved, None);
    }
    let new = match fetch_modrinth(client, &pending, at).await {
        Ok(new) => new,
        Err(error) if error.is_offline() => return (saved, Some(SourceProblem::Offline)),
        Err(error) => {
            let error = AppError::from_domain(&error);
            return (saved, Some(SourceProblem::Failed { error }));
        }
    };
    let asked: HashSet<&ModrinthKey> = pending.iter().collect();
    saved.retain(|row| !asked.contains(&row.key));
    saved.extend(new);
    if let Some(cache) = client.cache()
        && let Ok(json) = serde_json::to_string(&saved)
        && let Err(error) = cache.put_tag(&kind, json).await
    {
        tracing::warn!(%error, "não foi possível guardar a manutenção do Modrinth");
    }
    (saved, None)
}

/// Os dois lotes do Modrinth.
async fn fetch_modrinth(
    client: &ModrinthClient,
    keys: &[ModrinthKey],
    at: u64,
) -> Result<Vec<Saved>, warden_modrinth::Error> {
    let ids: Vec<String> = keys
        .iter()
        .map(|key| key.project.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let projects = client.projects_now(&ids).await?;
    let mut found: HashSet<String> = HashSet::new();
    for algorithm in [HashAlgorithm::Sha512, HashAlgorithm::Sha1] {
        let hashes: Vec<String> = keys
            .iter()
            .filter(|key| key.algorithm == algorithm)
            .map(|key| key.hash.clone())
            .collect();
        if !hashes.is_empty() {
            found.extend(
                client
                    .version_files(&hashes, algorithm, None)
                    .await?
                    .into_keys(),
            );
        }
    }
    Ok(keys
        .iter()
        .map(|key| Saved {
            key: key.clone(),
            at,
            evidence: ModrinthEvidence::new(projects.get(&key.project), found.contains(&key.hash)),
        })
        .collect())
}

/// Os lotes da CurseForge para o que ainda não foi perguntado nesta execução (com `force`, tudo).
/// Numa falha, o que já estava na memória continua, com a data dele.
async fn check_curseforge(
    client: Option<&CurseforgeClient>,
    keys: &BTreeSet<CurseKey>,
    memory: &mut CurseEvidence,
    at: u64,
    force: bool,
) -> Option<SourceProblem> {
    memory.retain(|key, _| keys.contains(key));
    let client = client?;
    if !client.has_key() {
        memory.clear();
        return Some(SourceProblem::MissingKey);
    }
    let pending: Vec<CurseKey> = keys
        .iter()
        .copied()
        .filter(|key| force || !memory.contains_key(key))
        .collect();
    if pending.is_empty() {
        return None;
    }
    match fetch_curseforge(client, &pending).await {
        Ok(found) => {
            memory.extend(found.into_iter().map(|(key, data)| (key, (at, data))));
            None
        }
        Err(error) if error.is_offline() => Some(SourceProblem::Offline),
        Err(error) => Some(SourceProblem::Failed {
            error: AppError::from_domain(&error),
        }),
    }
}

/// Os dois lotes da CurseForge.
async fn fetch_curseforge(
    client: &CurseforgeClient,
    keys: &[CurseKey],
) -> Result<Vec<(CurseKey, Observation)>, warden_curseforge::Error> {
    let projects: Vec<u64> = keys.iter().map(|&(project, _)| project).collect();
    let projects: HashMap<u64, warden_curseforge::Mod> = client
        .projects(&projects, None)
        .await?
        .into_iter()
        .map(|project| (project.id, project))
        .collect();
    let files: Vec<u64> = keys.iter().map(|&(_, file)| file).collect();
    let files: HashMap<CurseKey, warden_curseforge::File> = client
        .files_by_id(&files, None)
        .await?
        .into_iter()
        .map(|file| ((file.mod_id, file.id), file))
        .collect();
    Ok(keys
        .iter()
        .map(|key| {
            let data = Observation::curseforge(projects.get(&key.0), files.get(key));
            (*key, data)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::{Value, json};
    use warden_http::{HttpClient, HttpConfig};
    use warden_modrinth::MetadataCache;
    use warden_packwiz::{
        CurseForgeFile, HashFormat, IndexEntry, Metafile, ModrinthFile, PackIndex, Side,
    };

    use super::*;
    use crate::commands::diagnostics::report::write_ignored;
    use crate::lock_rule_tests::gate::{Answer, NetGate};
    use crate::lock_rule_tests::support::{case_state, pack_with_mods, save_curseforge_key};

    const PROJECTS: &str = include_str!(
        "../../../../../crates/warden-modrinth/tests/fixtures/http/2026-10-04-projects-3.json"
    );
    const HASHES: &str = include_str!(
        "../../../../../crates/warden-modrinth/tests/fixtures/http/2026-10-04-version_files-sha1.json"
    );
    const SODIUM: &str = "2172d0e9a5fbdd6791c27769867334382ba6be02";

    fn state_at(dir: &Path, gate: &NetGate) -> AppState {
        let mut state = case_state(dir, gate);
        state.modrinth = ModrinthClient::with_base_url(
            HttpClient::new(HttpConfig::default()).unwrap(),
            &gate.url("/v2/"),
            Some(MetadataCache::open(&state.paths.metadata_db_file()).unwrap()),
        )
        .unwrap();
        gate.answer(
            "GET",
            "/catalog/mc/game/version_manifest_v2.json",
            Answer::json(&json!({
                "latest": { "release": "1.21.1" },
                "versions": [{"id":"1.21.1", "type":"release", "url":"https://example.org/a",
                    "releaseTime":"2024-08-08T12:00:00Z", "sha1":"a".repeat(40)}]
            })),
        );
        state
    }

    fn set_mods(root: &Path, mr: usize, cf: usize) {
        set_mixed_mods(root, mr, cf, mr);
    }

    /// Como [`set_mods`], com os mods do Modrinth a partir de `sha512_from` apontando sha512.
    fn set_mixed_mods(root: &Path, mr: usize, cf: usize, sha512_from: usize) {
        let mut index = PackIndex::default();
        let mut write = |path: String, meta: Metafile| {
            let text = meta.to_toml_string();
            fs::write(root.join(&path), &text).unwrap();
            let hash = crate::bisect_session::tests::sha256(text.as_bytes());
            let mut entry = IndexEntry::new(&path, &hash);
            entry.metafile = true;
            index.files.push(entry);
        };
        for n in 0..mr {
            let file = ModrinthFile {
                title: format!("MR {n}"),
                project_id: if n == 0 {
                    "AANobbMI".into()
                } else {
                    format!("PROJ{n:04}")
                },
                version_id: format!("VERS{n:04}"),
                filename: format!("mr-{n}.jar"),
                url: "https://cdn.modrinth.com/test.jar".into(),
                hash_format: if n < sha512_from {
                    HashFormat::Sha1
                } else {
                    HashFormat::Sha512
                },
                hash: if n == 0 {
                    SODIUM.into()
                } else if n < sha512_from {
                    format!("{n:040x}")
                } else {
                    format!("{n:0128x}")
                },
            };
            write(
                format!("mods/mr{n}.pw.toml"),
                Metafile::modrinth(&file, Side::Both),
            );
        }
        for n in 0..u32::try_from(cf).unwrap() {
            let file = CurseForgeFile {
                name: format!("CF {n}"),
                project_id: 400 + n,
                file_id: 500 + n,
                filename: format!("cf-{n}.jar"),
                hash_format: HashFormat::Sha1,
                hash: "ab".repeat(20),
            };
            write(
                format!("mods/cf{n}.pw.toml"),
                Metafile::curseforge(&file, Side::Both),
            );
        }
        fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
    }

    // Mesmo formato do contrato real abaixo. A CI roda sem rede e sem armazenar dados da CurseForge.
    fn reply(gate: &NetGate) {
        let mut projects: Value = serde_json::from_str(PROJECTS).unwrap();
        for row in projects.as_array_mut().unwrap() {
            if row["id"] == "AANobbMI" {
                row["status"] = json!("archived");
            }
        }
        gate.answer("GET", "/v2/projects", Answer::json(&projects));
        gate.answer(
            "POST",
            "/v2/version_files",
            Answer::json(&serde_json::from_str(HASHES).unwrap()),
        );
        // cf0: abandonado, como a API os devolve (`isAvailable` falso). cf2: aprovado e também
        // fora da busca, com o arquivo no ar. cf1 e os demais faltam nos dois lotes.
        gate.answer(
            "POST",
            "/v1/mods",
            Answer::json(&json!({"data": [cf_project(0, 8, false), cf_project(2, 4, false)]})),
        );
        gate.answer(
            "POST",
            "/v1/mods/files",
            Answer::json(&json!({"data": [cf_file(0), cf_file(2)]})),
        );
    }

    /// Um arquivo no formato das respostas reais (os mesmos campos que a API manda).
    fn cf_file(n: u32) -> Value {
        json!({
            "id": 500 + n, "gameId": 432, "modId": 400 + n, "isAvailable": true,
            "displayName": "EXCLUSIVO_CF_ARQUIVO", "fileName": "EXCLUSIVO_CF_ARQUIVO.jar",
            "releaseType": 1, "fileStatus": 4,
            "hashes": [{"value": "ab".repeat(20), "algo": 1}],
            "fileDate": "2013-04-04T08:18:37Z", "fileLength": 1024, "downloadCount": 7,
            "downloadUrl": "https://edge.forgecdn.net/files/1/2/a.jar",
            "gameVersions": ["EXCLUSIVO_CF_VERSAO", "Forge"], "sortableGameVersions": [],
            "dependencies": [], "alternateFileId": 0, "isServerPack": false,
            "fileFingerprint": 1, "modules": []
        })
    }

    /// Um projeto no formato das respostas reais, no estado e com o `isAvailable` pedidos.
    fn cf_project(n: u32, status: u32, available: bool) -> Value {
        json!({
            "id": 400 + n, "gameId": 432, "name": "EXCLUSIVO_CF_PROJETO", "slug": "exclusivo",
            "links": {"websiteUrl": "https://www.curseforge.com/minecraft/mc-mods/exclusivo",
                "wikiUrl": null, "issuesUrl": null, "sourceUrl": null},
            "summary": "Resumo", "status": status, "downloadCount": 10, "isFeatured": false,
            "primaryCategoryId": 421, "categories": [], "classId": 6, "authors": [], "logo": null,
            "screenshots": [], "mainFileId": 500 + n,
            // Sem datas: nada aqui pode virar "sem atualização" com o passar do tempo.
            "latestFiles": [], "latestFilesIndexes": [], "latestEarlyAccessFilesIndexes": [],
            "dateCreated": "2016-01-01T00:00:00Z", "dateModified": "2026-10-01T00:00:00Z",
            "dateReleased": "2026-10-01T00:00:00Z", "allowModDistribution": true,
            "gamePopularityRank": 1, "isAvailable": available, "hasCommentsEnabled": false,
            "thumbsUpCount": 0
        })
    }

    fn requests(gate: &NetGate, prefix: &str) -> usize {
        gate.requests()
            .iter()
            .filter(|r| r.path.starts_with(prefix))
            .count()
    }

    fn row<'a>(report: &'a MaintenanceReport, path: &str) -> &'a MaintenanceItem {
        report.items.iter().find(|row| row.path == path).unwrap()
    }

    fn rule<'a>(report: &'a MaintenanceReport, path: &str) -> Option<&'a str> {
        let finding = row(report, path).finding.as_ref()?;
        Some(finding.finding.rule().as_str())
    }

    fn inspect(dir: &Path) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                inspect(&path);
            } else {
                let bytes = fs::read(&path).unwrap();
                for marker in [
                    "EXCLUSIVO_CF",
                    "2013-04-04T08:18:37Z",
                    "status=8",
                    "CF 0",
                    "cf-0.jar",
                ] {
                    assert!(
                        !bytes.windows(marker.len()).any(|w| w == marker.as_bytes()),
                        "{path:?}"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn ca_t29_01_02_03_lotes_omissoes_reabertura_e_reinicio() {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        reply(&gate);
        let state = state_at(dir.path(), &gate);
        let pack = pack_with_mods(&state, dir.path(), 0);
        let root = pack_root(&state, pack).unwrap();
        // Mais que os 200 + 50 do CA-T29-02: a meta da SPEC vale para 300 mods de uma fonte só.
        set_mods(&root, 300, 50);
        save_curseforge_key(&state);
        let (one, two) = tokio::join!(check(&state, pack, false), check(&state, pack, false));
        for report in [one.unwrap(), two.unwrap()] {
            assert_eq!(report.items.len(), 350);
            for path in ["mods/mr1.pw.toml", "mods/cf1.pw.toml"] {
                assert_eq!(rule(&report, path), Some("E_MAINT_FILE_REMOVED"));
            }
            assert_eq!(rule(&report, "mods/mr0.pw.toml"), Some("W_MAINT_ARCHIVED"));
            let abandoned = row(&report, "mods/cf0.pw.toml").finding.as_ref().unwrap();
            assert_eq!(abandoned.finding.title_key(), "W_MAINT_ABANDONED");
            assert_eq!(rule(&report, "mods/cf2.pw.toml"), None);
        }
        // Só SHA-1: um lote de projetos e um de arquivos.
        assert_eq!(requests(&gate, "/v2/"), 2);
        assert_eq!(requests(&gate, "/v1/"), 2);
        for request in gate.requests().iter().filter(|r| r.method == "POST") {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let (field, count) = match request.path.as_str() {
                "/v2/version_files" => ("hashes", 300),
                "/v1/mods" => ("modIds", 50),
                "/v1/mods/files" => ("fileIds", 50),
                other => panic!("pedido inesperado: {other}"),
            };
            assert_eq!(body[field].as_array().unwrap().len(), count);
        }
        let data = state.paths.data_dir().to_owned();
        drop(state);
        inspect(&data);

        let next = state_at(dir.path(), &gate);
        save_curseforge_key(&next);
        let report = check(&next, pack, false).await.unwrap();
        assert_eq!(report.items.len(), 350);
        assert_eq!(requests(&gate, "/v2/"), 2);
        assert_eq!(requests(&gate, "/v1/"), 4);
        check(&next, pack, true).await.unwrap();
        assert_eq!(requests(&gate, "/v2/"), 4);
        assert_eq!(requests(&gate, "/v1/"), 6);
    }

    #[tokio::test]
    async fn trezentos_mods_com_sha1_e_sha512_cabem_em_tres_consultas() {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        reply(&gate);
        let state = state_at(dir.path(), &gate);
        let pack = pack_with_mods(&state, dir.path(), 0);
        set_mixed_mods(&pack_root(&state, pack).unwrap(), 300, 0, 200);
        let report = check(&state, pack, false).await.unwrap();
        assert_eq!(report.items.len(), 300);
        assert_eq!(report.modrinth, None);
        // Um lote de projetos e um de arquivos por tipo de hash.
        assert_eq!(requests(&gate, "/v2/"), 3);
    }

    /// 01/10/2026, ao meio-dia (UTC), em milissegundos desde 1970.
    const OCTOBER: u64 = 1_790_856_000_000;

    /// Grava no cache o que o Modrinth teria respondido sobre o `mr0` numa verificação antiga.
    async fn save_modrinth(state: &AppState, pack: PackId, at: u64, updated: &str) {
        let mut projects: Vec<warden_modrinth::Project> = serde_json::from_str(PROJECTS).unwrap();
        let mut project = projects.swap_remove(0);
        project.status = warden_modrinth::ProjectStatus::Approved;
        project.updated = updated.into();
        project.game_versions = vec!["1.21.1".into()];
        let saved = vec![Saved {
            key: ModrinthKey {
                project: "AANobbMI".into(),
                algorithm: HashAlgorithm::Sha1,
                hash: SODIUM.into(),
            },
            at,
            evidence: ModrinthEvidence::new(Some(&project), true),
        }];
        let cache = state.modrinth.cache().unwrap();
        let kind = format!("maintenance-v1/{pack}");
        cache
            .put_tag(&kind, serde_json::to_string(&saved).unwrap())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn sem_internet_o_tempo_parado_e_contado_ate_a_data_da_consulta() {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        reply(&gate);
        let state = state_at(dir.path(), &gate);
        let pack = pack_with_mods(&state, dir.path(), 0);
        set_mods(&pack_root(&state, pack).unwrap(), 1, 0);
        let down = Answer::json(&json!({})).with_status(503);
        gate.answer("GET", "/v2/projects", down.clone());
        gate.answer("POST", "/v2/version_files", down);
        let mr = "mods/mr0.pw.toml";

        // Na consulta guardada o projeto estava parado havia 17 meses; hoje já passaram mais de
        // 18, mas ninguém sabe o que saiu depois.
        save_modrinth(&state, pack, OCTOBER, "2025-05-01T12:00:00Z").await;
        let report = check(&state, pack, false).await.unwrap();
        assert_eq!(report.modrinth, Some(SourceProblem::Offline));
        assert_eq!(row(&report, mr).checked_at_ms, Some(OCTOBER));
        assert_eq!(rule(&report, mr), None);

        // O que já estava parado havia mais de 18 meses na consulta continua apontado.
        save_modrinth(&state, pack, OCTOBER, "2025-01-01T12:00:00Z").await;
        let report = check(&state, pack, false).await.unwrap();
        assert_eq!(rule(&report, mr), Some("I_MAINT_STALE"));
    }

    #[tokio::test]
    async fn sem_chave_e_falha_de_lote_nao_sao_remocao() {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        reply(&gate);
        let state = state_at(dir.path(), &gate);
        let pack = pack_with_mods(&state, dir.path(), 0);
        set_mods(&pack_root(&state, pack).unwrap(), 1, 1);
        let (cf, mr) = ("mods/cf0.pw.toml", "mods/mr0.pw.toml");

        let first = check(&state, pack, false).await.unwrap();
        assert_eq!(first.curseforge, Some(SourceProblem::MissingKey));
        assert_eq!(first.modrinth, None);
        assert_eq!(row(&first, cf).checked_at_ms, None);
        assert_eq!(requests(&gate, "/v1/"), 0);

        save_curseforge_key(&state);
        let failed = Answer::json(&json!({})).with_status(400);
        gate.answer("POST", "/v1/mods/files", failed.clone());
        gate.answer("POST", "/v2/version_files", failed);
        let retry = check(&state, pack, true).await.unwrap();
        assert!(matches!(retry.modrinth, Some(SourceProblem::Failed { .. })));
        assert!(matches!(
            retry.curseforge,
            Some(SourceProblem::Failed { .. })
        ));
        // O Modrinth continua com o resultado anterior e a data dele; a CurseForge, sem nenhum.
        assert_eq!(row(&retry, mr).checked_at_ms, row(&first, mr).checked_at_ms);
        assert_eq!(rule(&retry, mr), rule(&first, mr));
        assert_eq!(row(&retry, cf).checked_at_ms, None);
        assert_eq!(rule(&retry, cf), None);

        // A resposta boa da CurseForge fica nesta execução mesmo que a seguinte falhe.
        reply(&gate);
        let good = check(&state, pack, true).await.unwrap();
        assert!(row(&good, cf).checked_at_ms.is_some());
        gate.answer(
            "POST",
            "/v1/mods",
            Answer::json(&json!({})).with_status(400),
        );
        let after = check(&state, pack, true).await.unwrap();
        assert!(matches!(
            after.curseforge,
            Some(SourceProblem::Failed { .. })
        ));
        assert_eq!(row(&after, cf).checked_at_ms, row(&good, cf).checked_at_ms);
    }

    /// Ignorar neste pack marca o achado; arquivo do computador e link não entram.
    #[tokio::test]
    async fn ignorado_no_pack_vem_marcado() {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        reply(&gate);
        let state = state_at(dir.path(), &gate);
        let pack = pack_with_mods(&state, dir.path(), 0);
        let root = pack_root(&state, pack).unwrap();
        set_mods(&root, 1, 0);
        let path = "mods/mr0.pw.toml";
        let id = row(&check(&state, pack, false).await.unwrap(), path)
            .finding
            .as_ref()
            .unwrap()
            .id
            .clone();
        assert_eq!(id, format!("W_MAINT_ARCHIVED|{path}"));
        write_ignored(&root, &id, true).unwrap();
        let report = check(&state, pack, false).await.unwrap();
        assert!(row(&report, path).finding.as_ref().unwrap().ignored);
    }

    /// Captura os dois lotes reais só na RAM e os reproduz no mesmo servidor dos testes
    /// sem rede. A chave real nunca é enviada ao servidor simulado.
    #[tokio::test]
    #[ignore = "rede"]
    async fn rede_t29_curseforge_respostas_reais_em_memoria() {
        use warden_curseforge::{API_KEY_HEADER, DEFAULT_BASE_URL, SecretString};
        use warden_http::HeaderName;
        let key = SecretString::from(std::env::var("CURSEFORGE_API_KEY").unwrap());
        let http = HttpClient::new(HttpConfig::default()).unwrap();
        let record = async |path: &str, body: Value| {
            http.post_json(
                warden_http::parse_url(&format!("{DEFAULT_BASE_URL}{path}")).unwrap(),
                &body,
            )
            .unwrap()
            .secret_header(HeaderName::from_static(API_KEY_HEADER), &key)
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()
        };
        let id = 238_222;
        let mut projects = record("mods", json!({"modIds":[id]})).await;
        let file = projects["data"][0]["mainFileId"].as_u64().unwrap();
        let files = record("mods/files", json!({"fileIds":[file]})).await;
        projects["data"][0]["status"] = json!(8);
        projects["data"][0]["isAvailable"] = json!(false);
        let gate = NetGate::start().await;
        let dir = tempfile::tempdir().unwrap();
        let state = state_at(dir.path(), &gate);
        save_curseforge_key(&state);
        gate.answer("POST", "/v1/mods", Answer::json(&projects));
        gate.answer("POST", "/v1/mods/files", Answer::json(&files));
        let client = curseforge(&state).unwrap();
        let key = (id, file);
        let keys = BTreeSet::from([key]);
        let mut memory = CurseEvidence::new();
        for present in [true, false] {
            if !present {
                gate.answer("POST", "/v1/mods/files", Answer::json(&json!({"data":[]})));
            }
            let fresh = curseforge(&state).unwrap();
            let asked = if present { &client } else { &fresh };
            assert_eq!(
                check_curseforge(Some(asked), &keys, &mut memory, 0, true).await,
                None
            );
            let result = memory[&key]
                .1
                .classify("mods/jei.pw.toml", SystemTime::now(), &Releases::default())
                .unwrap();
            assert_eq!(
                result.rule().as_str(),
                if present {
                    "W_MAINT_ARCHIVED"
                } else {
                    "E_MAINT_FILE_REMOVED"
                }
            );
        }
    }
}
