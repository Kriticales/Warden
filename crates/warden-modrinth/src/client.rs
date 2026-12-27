//! Cliente da API v2 do Modrinth (R3 §3.1; ARCHITECTURE §17).
//!
//! Usa os endpoints em lote sempre que possível: `/projects?ids=`, `/versions?ids=`,
//! `POST /version_files` e `POST /version_files/update` (uma requisição para o pack inteiro, em
//! vez de uma por mod como o packwiz). Os `POST` de consulta são marcados como idempotentes,
//! para o cliente HTTP poder repeti-los num 429 ou 5xx. As listas grandes são divididas em
//! lotes ([`ID_BATCH`], [`HASH_BATCH`]).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::de::DeserializeOwned;
use tokio::task::JoinHandle;
use tokio::time::{Instant, timeout};
use warden_core::CancellationToken;
use warden_core::lock_watch::{self, Wait};
use warden_http::{HttpClient, Url};

use crate::cache::{Cached, MetadataCache};
use crate::error::{Error, Result};
use crate::model::{
    CategoryTag, GameVersionTag, HashAlgorithm, LoaderTag, Project, SearchResults, Version,
};
use crate::query::{HashesBody, SearchQuery, UpdateBody, UpdateFilter, VersionFilter, json_list};
use crate::renewal::Renewals;

/// Endereço da API.
pub const DEFAULT_BASE_URL: &str = "https://api.modrinth.com/v2/";

/// Variável que troca o endereço da API, só em build de debug (ARCHITECTURE §17.1: servidor de
/// fixtures dos E2E).
pub const BASE_URL_ENV: &str = "WARDEN_API_BASE_MODRINTH";

/// IDs por requisição em `/projects?ids=` e `/versions?ids=` (a URL fica com menos de 2 KB).
pub const ID_BATCH: usize = 100;

/// IDs por requisição em [`ModrinthClient::projects_now`]: a meta da manutenção é no máximo três
/// consultas para 300 mods (SPEC §8), e duas delas podem ser as de arquivos (uma por tipo de
/// hash). Com 300 a URL fica com uns 5 KB, aceita pela API.
const PROJECTS_NOW_BATCH: usize = 300;

/// Hashes por requisição em `/version_files` e `/version_files/update`. A API não documenta
/// limite; 1000 cobre um pack grande numa requisição só.
pub const HASH_BATCH: usize = 1000;

/// Quanto [`ModrinthClient::projects`] espera a renovação dos projetos vencidos antes de
/// devolver o que está no cache. Com a rede boa, a resposta chega antes.
pub const STALE_WAIT: Duration = Duration::from_secs(1);

/// Cliente do Modrinth. Barato de clonar.
#[derive(Debug, Clone)]
pub struct ModrinthClient {
    http: HttpClient,
    base: Url,
    cache: Option<MetadataCache>,
    requests: Arc<AtomicU64>,
    renewals: Arc<Renewals>,
    stale_wait: Duration,
}

impl ModrinthClient {
    /// Cliente com o endereço oficial (ou o de `WARDEN_API_BASE_MODRINTH`, em build de debug)
    /// e o cache dado (`None`: sem cache).
    pub fn new(http: HttpClient, cache: Option<MetadataCache>) -> Result<Self> {
        let base = base_url_from_env().unwrap_or_else(|| DEFAULT_BASE_URL.to_owned());
        Self::with_base_url(http, &base, cache)
    }

    /// Cliente com outro endereço da API (testes).
    pub fn with_base_url(
        http: HttpClient,
        base: &str,
        cache: Option<MetadataCache>,
    ) -> Result<Self> {
        let mut base = warden_http::parse_url(base)?;
        if !base.path().ends_with('/') {
            let path = format!("{}/", base.path());
            base.set_path(&path);
        }
        Ok(Self {
            http,
            base,
            cache,
            requests: Arc::new(AtomicU64::new(0)),
            renewals: Arc::default(),
            stale_wait: STALE_WAIT,
        })
    }

    /// Troca o [`STALE_WAIT`] (testes: o resultado não pode depender da pressa da máquina).
    #[must_use]
    pub fn with_stale_wait(mut self, wait: Duration) -> Self {
        self.stale_wait = wait;
        self
    }

    /// Endereço da API em uso.
    #[must_use]
    pub fn base_url(&self) -> &Url {
        &self.base
    }

    /// O cache em uso.
    #[must_use]
    pub fn cache(&self) -> Option<&MetadataCache> {
        self.cache.as_ref()
    }

    /// Requisições mandadas por este cliente e seus clones (sem contar novas tentativas).
    #[must_use]
    pub fn request_count(&self) -> u64 {
        self.requests.load(Ordering::Relaxed)
    }

    /// Se o Modrinth deixou de responder há menos de um minuto a um pedido em lote (de projetos
    /// ou de versões) e não respondeu a mais nada depois. Quem só mostra o que está guardado
    /// pergunta antes de pedir, para não pagar outra rodada de tentativas (ADR-0130). Sem cache,
    /// é sempre falso.
    #[must_use]
    pub fn failed_recently(&self) -> bool {
        self.cache
            .as_ref()
            .is_some_and(|cache| self.renewals.failed_recently(cache.now()))
    }

    /// Anota a falha, se for de rede.
    fn note_failure(&self, error: &Error) {
        if let Some(cache) = self.cache.as_ref().filter(|_| error.is_offline()) {
            self.renewals.failed(cache.now());
        }
    }

    fn endpoint(&self, path: &str, params: &[(&str, String)]) -> Result<Url> {
        let mut url = self
            .base
            .join(path)
            .map_err(|e| Error::Internal(format!("endereço {path:?}: {e}")))?;
        if !params.is_empty() {
            let mut query = url.query_pairs_mut();
            for (name, value) in params {
                query.append_pair(name, value);
            }
        }
        Ok(url)
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        url: Url,
        cancel: Option<&CancellationToken>,
    ) -> Result<(T, serde_json::Value)> {
        let mut request = self.http.get(url);
        if let Some(cancel) = cancel {
            request = request.cancel(cancel);
        }
        self.requests.fetch_add(1, Ordering::Relaxed);
        let raw: serde_json::Value = request.json().await?;
        self.renewals.answered();
        Ok((decode(raw.clone())?, raw))
    }

    async fn post_json<T: DeserializeOwned, B: serde::Serialize + ?Sized>(
        &self,
        url: Url,
        body: &B,
        cancel: Option<&CancellationToken>,
    ) -> Result<(T, serde_json::Value)> {
        let mut request = self.http.post_json(url, body)?.idempotent(true);
        if let Some(cancel) = cancel {
            request = request.cancel(cancel);
        }
        self.requests.fetch_add(1, Ordering::Relaxed);
        let raw: serde_json::Value = request.json().await?;
        self.renewals.answered();
        Ok((decode(raw.clone())?, raw))
    }

    /// Busca (`GET /search`). Não usa o cache persistente.
    pub async fn search(
        &self,
        query: &SearchQuery,
        cancel: Option<&CancellationToken>,
    ) -> Result<SearchResults> {
        lock_watch::waiting(Wait::Network, "modrinth.search");
        let url = self.endpoint("search", &query.to_params())?;
        Ok(self.get_json(url, cancel).await?.0)
    }

    /// Projeto pelo ID ou slug (`GET /project/{id}`), com cache de 24 h. Sem rede, devolve o
    /// que houver no cache, mesmo vencido. Erro: [`Error::ProjectNotFound`].
    pub async fn project(
        &self,
        id_or_slug: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Project> {
        lock_watch::waiting(Wait::Network, "modrinth.project");
        let cached = self.cached_project(id_or_slug).await;
        if let Some(cached) = cached.as_ref().filter(|cached| cached.fresh) {
            return Ok(cached.value.clone());
        }
        let url = self.endpoint(&format!("project/{}", encode_segment(id_or_slug)), &[])?;
        match self.get_json::<Project>(url, cancel).await {
            Ok((project, raw)) => {
                self.store_projects(vec![(project.clone(), raw.to_string())])
                    .await;
                Ok(project)
            }
            Err(Error::Http(warden_http::Error::NotFound { .. })) => Err(Error::ProjectNotFound {
                id: id_or_slug.to_owned(),
            }),
            Err(error) => offline_fallback(error, cached),
        }
    }

    /// Projetos pelos IDs ou slugs (`GET /projects?ids=`), em lotes, com cache de 24 h. A API
    /// omite os que não existem: o resultado pode ter menos itens que o pedido (compare pelos
    /// IDs).
    ///
    /// Os vencidos são renovados numa tarefa à parte, e quem pediu espera por ela no máximo
    /// [`STALE_WAIT`]: se o Modrinth demora ou não responde, vem o que está no cache, e a
    /// renovação segue para a próxima leitura (ADR-0130). Um ID sem cópia no cache depende da
    /// rede, e a falha dela é erro.
    pub async fn projects(
        &self,
        ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<Project>> {
        if !ids.is_empty() {
            lock_watch::waiting(Wait::Network, "modrinth.projects");
        }
        let ids = unique(ids);
        let mut found: HashMap<String, Project> = HashMap::new();
        let mut stale: HashMap<String, Project> = HashMap::new();
        let mut stale_ids: Vec<String> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        // O cache numa ida só (A-04): a lista de Mods pede centenas de projetos de uma vez.
        let mut cached = self.cached_projects(&ids).await;
        for id in &ids {
            match cached.remove(id) {
                Some(cached) if cached.fresh => {
                    found.insert(id.clone(), cached.value);
                }
                Some(cached) => {
                    stale.insert(id.clone(), cached.value);
                    stale_ids.push(id.clone());
                }
                None => missing.push(id.clone()),
            }
        }
        if let Some(cache) = &self.cache {
            let now = cache.now();
            self.renewals.retain_known(&mut stale_ids, now);
            self.renewals.retain_known(&mut missing, now);
        }
        // Começa antes da busca dos que faltam: as duas correm juntas.
        let renewal = self.start_renewal(&stale_ids);
        for batch in missing.chunks(ID_BATCH) {
            found.extend(self.fetch_projects(batch, cancel).await?);
        }
        if !stale_ids.is_empty() {
            let waiting = self.wait_renewal(renewal, &stale_ids);
            match cancel {
                Some(cancel) => cancel
                    .run_until_cancelled(waiting)
                    .await
                    .ok_or(Error::Http(warden_http::Error::Cancelled))??,
                None => waiting.await?,
            }
            for (id, cached) in self.cached_projects(&stale_ids).await {
                stale.insert(id, cached.value);
            }
            // Um vencido que a API acabou de omitir não existe mais.
            if let Some(cache) = &self.cache {
                self.renewals.retain_known(&mut stale_ids, cache.now());
            }
            found.extend(
                stale_ids
                    .into_iter()
                    .filter_map(|id| stale.remove_entry(&id)),
            );
        }
        Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
    }

    /// Como [`Self::projects`], mas sempre pela rede, sem a cópia de 24 h nem a vencida: quem
    /// pergunta precisa saber se a API respondeu agora (manutenção dos mods, ADR-0042). Os IDs
    /// que a API omitiu ficam fora do mapa.
    pub async fn projects_now(&self, ids: &[String]) -> Result<HashMap<String, Project>> {
        if !ids.is_empty() {
            lock_watch::waiting(Wait::Network, "modrinth.projects");
        }
        let mut found = HashMap::new();
        for batch in unique(ids).chunks(PROJECTS_NOW_BATCH) {
            found.extend(self.fetch_projects(batch, None).await?);
        }
        Ok(found)
    }

    /// Pede um lote de projetos e guarda a resposta: cada ID pedido com o seu projeto, sem os
    /// que a API omitiu.
    async fn fetch_projects(
        &self,
        batch: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<(String, Project)>> {
        let url = self.endpoint("projects", &[("ids", json_list(batch))])?;
        let (projects, raw) = self
            .get_json::<Vec<Project>>(url, cancel)
            .await
            .inspect_err(|error| self.note_failure(error))?;
        let rows = projects.iter().cloned().zip(raw_items(&raw)).collect();
        self.store_projects(rows).await;
        let mut found = Vec::with_capacity(batch.len());
        let mut omitted = Vec::new();
        for id in batch {
            match projects
                .iter()
                .find(|project| *id == project.id || id.eq_ignore_ascii_case(&project.slug))
            {
                Some(project) => found.push((id.clone(), project.clone())),
                None => omitted.push(id.clone()),
            }
        }
        if let Some(cache) = &self.cache {
            self.renewals.omit(omitted, cache.now());
        }
        Ok(found)
    }

    /// Começa a renovar, em segundo plano, os projetos vencidos que ainda não estão sendo
    /// renovados. A tarefa não usa o cancelamento de quem pediu: a resposta serve a todos.
    fn start_renewal(&self, stale: &[String]) -> Option<JoinHandle<Result<()>>> {
        let cache = self.cache.as_ref()?;
        let now = Instant::now();
        let deadline = now.checked_add(self.stale_wait).unwrap_or(now);
        let claim = self.renewals.claim(stale, cache.now(), deadline)?;
        let client = self.clone();
        Some(tokio::spawn(async move {
            for batch in claim.ids().chunks(ID_BATCH) {
                // Sem rede, os lotes seguintes falhariam do mesmo jeito, cada um com a sua
                // rodada de tentativas: ficam para a próxima leitura.
                if let Err(error) = client.fetch_projects(batch, None).await {
                    tracing::warn!(%error, "projetos do Modrinth não renovados; vale o cache");
                    return Err(error);
                }
            }
            Ok(())
        }))
    }

    /// Espera a renovação desses IDs, a começada aqui e as de outros pedidos, até o prazo. Falta
    /// de rede não é erro (vale o cache); outra falha, se chegar a tempo, é.
    async fn wait_renewal(
        &self,
        started: Option<JoinHandle<Result<()>>>,
        stale: &[String],
    ) -> Result<()> {
        if let Some(started) = started {
            // Passado o prazo, a tarefa continua: soltar o `JoinHandle` não a derruba.
            match timeout(self.stale_wait, started).await {
                Ok(Ok(Err(error))) if !error.is_offline() => return Err(error),
                Ok(Err(error)) => {
                    return Err(Error::Internal(format!("renovação dos projetos: {error}")));
                }
                Ok(Ok(_)) | Err(_) => {}
            }
        }
        self.renewals.wait(stale).await;
        Ok(())
    }

    /// Versões de um projeto (`GET /project/{id}/version`), filtradas no servidor. As versões
    /// recebidas vão para o cache (marcadas sem notas quando `include_changelog` é falso).
    pub async fn project_versions(
        &self,
        id_or_slug: &str,
        filter: &VersionFilter,
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<Version>> {
        lock_watch::waiting(Wait::Network, "modrinth.project_versions");
        let url = self.endpoint(
            &format!("project/{}/version", encode_segment(id_or_slug)),
            &filter.to_params(),
        )?;
        match self.get_json::<Vec<Version>>(url, cancel).await {
            Ok((versions, raw)) => {
                self.store_versions(&versions, &raw, filter.include_changelog)
                    .await;
                Ok(versions)
            }
            Err(Error::Http(warden_http::Error::NotFound { .. })) => Err(Error::ProjectNotFound {
                id: id_or_slug.to_owned(),
            }),
            Err(error) => Err(error),
        }
    }

    /// Versão pelo ID (`GET /version/{id}`), com as notas. Versões não vencem no cache. Erro:
    /// [`Error::VersionNotFound`].
    pub async fn version(&self, id: &str, cancel: Option<&CancellationToken>) -> Result<Version> {
        lock_watch::waiting(Wait::Network, "modrinth.version");
        if let Some(cache) = &self.cache
            && let Some(version) = cache_read(cache.versions(&[id.to_owned()], true).await)
                .and_then(|mut versions| versions.pop())
        {
            return Ok(version);
        }
        let url = self.endpoint(&format!("version/{}", encode_segment(id)), &[])?;
        match self.get_json::<Version>(url, cancel).await {
            Ok((version, raw)) => {
                self.store_versions(
                    std::slice::from_ref(&version),
                    &serde_json::json!([raw]),
                    true,
                )
                .await;
                Ok(version)
            }
            Err(Error::Http(warden_http::Error::NotFound { .. })) => {
                Err(Error::VersionNotFound { id: id.to_owned() })
            }
            Err(error) => Err(error),
        }
    }

    /// Versões pelos IDs (`GET /versions?ids=`), em lotes, com cache. A API omite as que não
    /// existem.
    pub async fn versions(
        &self,
        ids: &[String],
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<Version>> {
        if !ids.is_empty() {
            lock_watch::waiting(Wait::Network, "modrinth.versions");
        }
        let ids = unique(ids);
        let mut found: HashMap<String, Version> = HashMap::new();
        if let Some(cache) = &self.cache
            && let Some(cached) = cache_read(cache.versions(&ids, true).await)
        {
            found.extend(
                cached
                    .into_iter()
                    .map(|version| (version.id.clone(), version)),
            );
        }
        let missing: Vec<String> = ids
            .iter()
            .filter(|id| !found.contains_key(*id))
            .cloned()
            .collect();
        for batch in missing.chunks(ID_BATCH) {
            let url = self.endpoint("versions", &[("ids", json_list(batch))])?;
            let (versions, raw) = self
                .get_json::<Vec<Version>>(url, cancel)
                .await
                .inspect_err(|error| self.note_failure(error))?;
            self.store_versions(&versions, &raw, true).await;
            found.extend(
                versions
                    .into_iter()
                    .map(|version| (version.id.clone(), version)),
            );
        }
        Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
    }

    /// Identifica arquivos pelo hash (`POST /version_files`): hash → versão. Hashes que o
    /// Modrinth não conhece ficam de fora do mapa.
    pub async fn version_files(
        &self,
        hashes: &[String],
        algorithm: HashAlgorithm,
        cancel: Option<&CancellationToken>,
    ) -> Result<HashMap<String, Version>> {
        if !hashes.is_empty() {
            lock_watch::waiting(Wait::Network, "modrinth.version_files");
        }
        let hashes = unique_lowercase(hashes);
        let mut result = HashMap::new();
        for batch in hashes.chunks(HASH_BATCH) {
            let url = self.endpoint("version_files", &[])?;
            let body = HashesBody {
                hashes: batch,
                algorithm,
            };
            let (map, raw) = self
                .post_json::<HashMap<String, Version>, _>(url, &body, cancel)
                .await?;
            self.store_version_map(&map, &raw).await;
            result.extend(map);
        }
        Ok(result)
    }

    /// Versão mais nova compatível para cada arquivo (`POST /version_files/update`): hash →
    /// versão. Uma requisição para até [`HASH_BATCH`] hashes (base de CA-T10-01). Hashes sem
    /// versão compatível ficam de fora do mapa.
    pub async fn version_files_update(
        &self,
        hashes: &[String],
        algorithm: HashAlgorithm,
        filter: &UpdateFilter,
        cancel: Option<&CancellationToken>,
    ) -> Result<HashMap<String, Version>> {
        if !hashes.is_empty() {
            lock_watch::waiting(Wait::Network, "modrinth.version_files_update");
        }
        let hashes = unique_lowercase(hashes);
        let mut result = HashMap::new();
        for batch in hashes.chunks(HASH_BATCH) {
            let url = self.endpoint("version_files/update", &[])?;
            let body = UpdateBody {
                hashes: batch,
                algorithm,
                loaders: &filter.loaders,
                game_versions: &filter.game_versions,
                version_types: filter.version_types.iter().map(|t| t.as_str()).collect(),
            };
            let (map, raw) = self
                .post_json::<HashMap<String, Version>, _>(url, &body, cancel)
                .await?;
            self.store_version_map(&map, &raw).await;
            result.extend(map);
        }
        Ok(result)
    }

    /// Loaders (`GET /tag/loader`), com cache de 24 h.
    pub async fn loaders(&self, cancel: Option<&CancellationToken>) -> Result<Vec<LoaderTag>> {
        lock_watch::waiting(Wait::Network, "modrinth.loader");
        self.tag("loader", cancel).await
    }

    /// Versões do Minecraft (`GET /tag/game_version`), com cache de 24 h.
    pub async fn game_versions(
        &self,
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<GameVersionTag>> {
        lock_watch::waiting(Wait::Network, "modrinth.game_version");
        self.tag("game_version", cancel).await
    }

    /// Categorias (`GET /tag/category`), com cache de 24 h.
    pub async fn categories(&self, cancel: Option<&CancellationToken>) -> Result<Vec<CategoryTag>> {
        lock_watch::waiting(Wait::Network, "modrinth.category");
        self.tag("category", cancel).await
    }

    async fn tag<T: DeserializeOwned>(
        &self,
        kind: &str,
        cancel: Option<&CancellationToken>,
    ) -> Result<Vec<T>> {
        let cached = match &self.cache {
            Some(cache) => cache_read(cache.tag(kind).await).flatten(),
            None => None,
        };
        let parsed = cached.and_then(|cached| {
            serde_json::from_str::<Vec<T>>(&cached.value)
                .ok()
                .map(|value| Cached {
                    value,
                    fetched_at: cached.fetched_at,
                    fresh: cached.fresh,
                })
        });
        let stale = match parsed {
            Some(cached) if cached.fresh => return Ok(cached.value),
            other => other,
        };
        let url = self.endpoint(&format!("tag/{kind}"), &[])?;
        match self.get_json::<Vec<T>>(url, cancel).await {
            Ok((value, raw)) => {
                if let Some(cache) = &self.cache {
                    cache_write(cache.put_tag(kind, raw.to_string()).await);
                }
                Ok(value)
            }
            Err(error) => offline_fallback(error, stale),
        }
    }

    async fn cached_project(&self, id_or_slug: &str) -> Option<Cached<Project>> {
        let cache = self.cache.as_ref()?;
        cache_read(cache.project(id_or_slug).await).flatten()
    }

    async fn cached_projects(&self, ids: &[String]) -> HashMap<String, Cached<Project>> {
        match &self.cache {
            Some(cache) => cache_read(cache.projects_by_key(ids).await)
                .unwrap_or_default()
                .into_iter()
                .collect(),
            None => HashMap::new(),
        }
    }

    async fn store_projects(&self, rows: Vec<(Project, String)>) {
        if let Some(cache) = &self.cache {
            cache_write(cache.put_projects(rows).await);
        }
    }

    async fn store_versions(&self, versions: &[Version], raw: &serde_json::Value, complete: bool) {
        if let Some(cache) = &self.cache {
            let rows = versions.iter().cloned().zip(raw_items(raw)).collect();
            cache_write(cache.put_versions(rows, complete).await);
        }
    }

    async fn store_version_map(&self, map: &HashMap<String, Version>, raw: &serde_json::Value) {
        let Some(cache) = &self.cache else {
            return;
        };
        let Some(object) = raw.as_object() else {
            return;
        };
        let rows: Vec<(Version, String)> = map
            .iter()
            .filter_map(|(hash, version)| Some((version.clone(), object.get(hash)?.to_string())))
            .collect();
        // `version_files` traz as notas da versão.
        cache_write(cache.put_versions(rows, true).await);
    }
}

/// Endereço da API vindo do ambiente, só em build de debug.
fn base_url_from_env() -> Option<String> {
    #[cfg(debug_assertions)]
    {
        std::env::var(BASE_URL_ENV)
            .ok()
            .filter(|value| !value.trim().is_empty())
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

fn decode<T: DeserializeOwned>(raw: serde_json::Value) -> Result<T> {
    serde_json::from_value(raw).map_err(|e| Error::InvalidResponse(e.to_string()))
}

/// O JSON cru de cada item de uma lista.
fn raw_items(raw: &serde_json::Value) -> Vec<String> {
    raw.as_array()
        .map(|items| items.iter().map(serde_json::Value::to_string).collect())
        .unwrap_or_default()
}

/// Sem rede: o valor do cache, se houver; senão, o erro.
fn offline_fallback<T>(error: Error, cached: Option<Cached<T>>) -> Result<T> {
    match cached {
        Some(cached) if error.is_offline() => {
            tracing::warn!(%error, buscado_em = cached.fetched_at, "Modrinth indisponível; usando o cache");
            Ok(cached.value)
        }
        _ => Err(error),
    }
}

/// Falha do cache não impede a consulta: fica registrada e a API responde.
fn cache_read<T>(result: Result<T>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::warn!(%error, "falha ao ler o cache do Modrinth");
            None
        }
    }
}

fn cache_write(result: Result<()>) {
    if let Err(error) = result {
        tracing::warn!(%error, "falha ao gravar o cache do Modrinth");
    }
}

/// Sem repetidos, na ordem.
fn unique(items: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    items
        .iter()
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty() && seen.insert(item.clone()))
        .collect()
}

/// Hashes em minúsculas, sem repetidos (a API devolve as chaves em minúsculas).
fn unique_lowercase(items: &[String]) -> Vec<String> {
    let lowered: Vec<String> = items.iter().map(|item| item.to_ascii_lowercase()).collect();
    unique(&lowered)
}

/// Um trecho de caminho da URL (IDs e slugs são alfanuméricos, mas não confiamos nisso).
fn encode_segment(segment: &str) -> String {
    let segment = segment.trim();
    if segment.chars().all(|c| c == '.') {
        // `.` e `..` mudariam de pasta na URL.
        return segment.replace('.', "%2E");
    }
    url::form_urlencoded::byte_serialize(segment.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repetidos_e_maiusculas() {
        let items = vec![
            "AA".to_owned(),
            " aa ".to_owned(),
            "AA".to_owned(),
            String::new(),
        ];
        assert_eq!(unique(&items), vec!["AA", "aa"]);
        assert_eq!(unique_lowercase(&items), vec!["aa"]);
    }

    #[test]
    fn segmento_codificado() {
        assert_eq!(encode_segment("sodium"), "sodium");
        assert_eq!(encode_segment("a/b c"), "a%2Fb%20c");
        assert_eq!(encode_segment("../x"), "..%2Fx");
        assert_eq!(encode_segment(".."), "%2E%2E");
    }
}
