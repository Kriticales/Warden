//! O serviço de Java do app: escolher, instalar, atualizar, listar e remover
//! (ARCHITECTURE §7.3; ROADMAP L-01).
//!
//! - [`JavaRuntimes::choose`]: a política com os Javas instalados ([`crate::policy`]).
//! - [`JavaRuntimes::ensure`]: devolve o Java que atende ao requisito, instalando se faltar:
//!   Temurin pelo Adoptium; se o Adoptium (ou o servidor dos pacotes dele) estiver fora do ar
//!   ou não publicar aquele Java, o runtime da Mojang.
//! - [`JavaRuntimes::check_updates`]: para cada Java instalado, procura a atualização mais
//!   nova do mesmo major (respeitando o teto, como o "8 ≤ u312"), instala e marca o antigo
//!   como substituído; o antigo é removido quando nenhum jogo o usa
//!   ([`JavaRuntimes::remove_superseded_unused`]).
//! - [`JavaRuntimes::check_updates_in_background`]: a mesma procura, feita pelo app sem ninguém
//!   pedir: não remove nada e cede a vez a quem precisa instalar (ADR-0121).
//! - [`JavaRuntimes::lease`]: o jogo segura o Java enquanto roda; um Java segurado não é
//!   removido.
//! - [`JavaRuntimes::overview`]: a tabela de Configurações → Teste → Java (cada Java, os packs
//!   que o usam e por quê; CA-T21-04).
//!
//! Uma instalação por vez (trava interna): duas preparações de teste pedindo o mesmo Java não
//! baixam duas vezes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use warden_core::{CancellationToken, NoProgress, PackId, ProgressSink};
use warden_http::{DownloadRequest, HttpClient};
use warden_packwiz::HashFormat;

use crate::adoptium::{AdoptiumBuild, AdoptiumClient};
use crate::archive;
use crate::compat::CompatibilityTable;
use crate::error::{Error, JavaSource, Result};
use crate::mojang::{MojangComponent, MojangRuntimeClient};
use crate::policy::{self, JavaChoice, JavaChoiceReason, JavaChoiceRequest, JavaRequirement};
use crate::probe::{JavaProbe, ValidationCache};
use crate::runtime::{InstalledRuntime, Platform, RuntimeId, RuntimeSource};
use crate::store::{RuntimeStore, now_ms, remove_dir_with_retry};

/// Etapas do progresso de uma instalação (chaves do catálogo da interface).
pub mod stages {
    /// Consultando a fonte.
    pub const RESOLVE: &str = "java.resolve";
    /// Baixando.
    pub const DOWNLOAD: &str = "java.download";
    /// Extraindo o pacote.
    pub const EXTRACT: &str = "java.extract";
    /// Conferindo o Java (executando-o).
    pub const VALIDATE: &str = "java.validate";
}

/// Quanto esperar pela consulta ao Adoptium quando já há um Java instalado que serve: sem
/// internet, o teste segue logo com ele (CA-T13-05).
const RESERVE_LOOKUP_LIMIT: Duration = Duration::from_secs(5);

/// Configuração do serviço.
#[derive(Debug, Clone)]
pub struct JavaRuntimesConfig {
    /// `shared/runtimes/`.
    pub runtimes_dir: PathBuf,
    /// Pasta dos pacotes baixados (`cache/tmp/java/`); cada pacote é apagado depois de
    /// instalado. Um `.part` de download interrompido fica para ser retomado.
    pub downloads_dir: PathBuf,
    /// Plataforma.
    pub platform: Platform,
}

impl JavaRuntimesConfig {
    /// Configuração com as pastas do app.
    pub fn for_app(paths: &warden_core::AppPaths) -> Result<Self> {
        Ok(Self {
            runtimes_dir: paths.runtimes_dir(),
            downloads_dir: paths.tmp_dir().join("java"),
            platform: Platform::current()?,
        })
    }
}

/// Um pack, para a tabela de uso. Um pack com perfis de teste em Javas diferentes entra uma vez
/// por escolha, com o mesmo `pack_id`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PackJavaInput {
    /// Identificador do pack.
    pub pack_id: PackId,
    /// Nome do pack.
    pub name: String,
    /// O pedido de escolha do Java do pack (versão, loader, escolha do usuário).
    pub request: JavaChoiceRequest,
}

/// Um pack na tabela de Java, com o Java que ele usa e por quê.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PackJavaUse {
    /// Identificador do pack.
    pub pack_id: PackId,
    /// Nome do pack.
    pub name: String,
    /// Versão do Minecraft do pack.
    pub minecraft: String,
    /// A escolha (major, motivo e o Java instalado, se houver).
    pub choice: JavaChoice,
}

/// Um pack cujo Java não pôde ser decidido (versão sem regra e sem o JSON da versão).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PackJavaUnresolved {
    /// Identificador do pack.
    pub pack_id: PackId,
    /// Nome do pack.
    pub name: String,
    /// Versão do Minecraft.
    pub minecraft: String,
}

/// Uma linha da tabela de Java de Configurações.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeRow {
    /// O Java.
    pub runtime: InstalledRuntime,
    /// Os packs que o usam, com o motivo.
    pub packs: Vec<PackJavaUse>,
    /// Se um jogo aberto está usando este Java.
    pub in_game: bool,
}

/// A tabela de Java de Configurações (CA-T21-04).
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct JavaOverview {
    /// Cada Java instalado.
    pub runtimes: Vec<RuntimeRow>,
    /// Packs cujo Java ainda não está instalado (será baixado no próximo teste).
    pub packs_to_download: Vec<PackJavaUse>,
    /// Packs sem decisão possível.
    pub unresolved: Vec<PackJavaUnresolved>,
    /// Pastas quebradas em `shared/runtimes/` (apagadas por "Remover Javas sem uso").
    pub broken_count: u32,
}

/// Uma atualização instalada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUpdate {
    /// O Java antigo.
    pub from: RuntimeId,
    /// O Java novo.
    pub to: InstalledRuntime,
    /// Se o antigo já foi removido (não estava em uso).
    pub old_removed: bool,
}

/// Resultado de "Procurar atualizações do Java".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReport {
    /// Atualizações instaladas.
    pub updated: Vec<RuntimeUpdate>,
    /// Javas que já estavam na versão mais nova.
    pub up_to_date: Vec<RuntimeId>,
    /// Javas que não puderam ser conferidos agora (fonte fora do ar).
    pub failed: Vec<RuntimeId>,
    /// Javas substituídos antes e removidos agora.
    pub removed: Vec<RuntimeId>,
}

/// Contagem de jogos usando cada Java.
#[derive(Debug, Default)]
struct Leases {
    counts: Mutex<HashMap<RuntimeId, usize>>,
}

impl Leases {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<RuntimeId, usize>> {
        self.counts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_leased(&self, id: &RuntimeId) -> bool {
        self.lock().get(id).copied().unwrap_or(0) > 0
    }
}

/// Um jogo usando um Java. Enquanto existir, o Java não é removido.
#[derive(Debug)]
pub struct RuntimeLease {
    id: RuntimeId,
    leases: Arc<Leases>,
}

impl RuntimeLease {
    /// O Java segurado.
    #[must_use]
    pub fn id(&self) -> &RuntimeId {
        &self.id
    }
}

impl Drop for RuntimeLease {
    fn drop(&mut self) {
        let mut counts = self.leases.lock();
        if let Some(count) = counts.get_mut(&self.id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                counts.remove(&self.id);
            }
        }
    }
}

/// De quem é a vez de instalar: quem pediu (um teste, o botão) passa na frente da atualização em
/// segundo plano.
#[derive(Debug, Default)]
struct InstallTurns {
    state: Mutex<TurnsState>,
}

#[derive(Debug, Default)]
struct TurnsState {
    /// Instalações pedidas, esperando a trava ou em andamento.
    requested: usize,
    /// O que interrompe a atualização em segundo plano, se houver uma.
    background: Option<CancellationToken>,
}

impl InstallTurns {
    fn lock(&self) -> std::sync::MutexGuard<'_, TurnsState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A vez de quem pediu: interrompe a atualização em segundo plano.
    fn request(&self) -> RequestedTurn<'_> {
        let mut state = self.lock();
        state.requested += 1;
        if let Some(background) = &state.background {
            background.cancel();
        }
        RequestedTurn(self)
    }

    /// A vez da atualização em segundo plano, se ninguém instala nem espera para instalar.
    fn background(&self, round: &CancellationToken) -> Option<BackgroundTurn<'_>> {
        let mut state = self.lock();
        if state.requested > 0 || state.background.is_some() {
            return None;
        }
        state.background = Some(round.clone());
        Some(BackgroundTurn(self))
    }
}

struct RequestedTurn<'a>(&'a InstallTurns);

impl Drop for RequestedTurn<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.requested = state.requested.saturating_sub(1);
    }
}

struct BackgroundTurn<'a>(&'a InstallTurns);

impl Drop for BackgroundTurn<'_> {
    fn drop(&mut self) {
        self.0.lock().background = None;
    }
}

/// A trava de instalação de quem pediu, com a vez dele.
struct InstallGuard<'a> {
    _lock: tokio::sync::MutexGuard<'a, ()>,
    _turn: RequestedTurn<'a>,
}

/// O serviço de Java. Barato de clonar.
#[derive(Debug, Clone)]
pub struct JavaRuntimes {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    store: RuntimeStore,
    downloads_dir: PathBuf,
    http: HttpClient,
    adoptium: AdoptiumClient,
    mojang: MojangRuntimeClient,
    probe: Arc<dyn JavaProbe>,
    validations: ValidationCache,
    table: &'static CompatibilityTable,
    leases: Arc<Leases>,
    /// Majors cujo Java com teto já teve a troca tentada neste uso do app
    /// ([`JavaRuntimes::ensure`]).
    capped_tried: Mutex<HashSet<u32>>,
    install_lock: tokio::sync::Mutex<()>,
    turns: InstallTurns,
}

impl JavaRuntimes {
    /// Serviço com as fontes oficiais (ou as de `WARDEN_API_BASE_*`, em build de debug).
    pub fn new(
        config: JavaRuntimesConfig,
        http: HttpClient,
        probe: Arc<dyn JavaProbe>,
    ) -> Result<Self> {
        let adoptium = AdoptiumClient::new(http.clone())?;
        let mojang = MojangRuntimeClient::new(http.clone())?;
        Self::with_clients(config, http, adoptium, mojang, probe)
    }

    /// Serviço com clientes dados (testes).
    pub fn with_clients(
        config: JavaRuntimesConfig,
        http: HttpClient,
        adoptium: AdoptiumClient,
        mojang: MojangRuntimeClient,
        probe: Arc<dyn JavaProbe>,
    ) -> Result<Self> {
        Ok(Self {
            inner: Arc::new(Inner {
                store: RuntimeStore::new(config.runtimes_dir, config.platform),
                downloads_dir: config.downloads_dir,
                http,
                adoptium,
                mojang,
                probe,
                validations: ValidationCache::default(),
                table: CompatibilityTable::builtin()?,
                leases: Arc::default(),
                capped_tried: Mutex::default(),
                install_lock: tokio::sync::Mutex::new(()),
                turns: InstallTurns::default(),
            }),
        })
    }

    /// A pasta dos Javas.
    #[must_use]
    pub fn store(&self) -> &RuntimeStore {
        &self.inner.store
    }

    /// A tabela de compatibilidade em uso.
    #[must_use]
    pub fn table(&self) -> &'static CompatibilityTable {
        self.inner.table
    }

    /// Javas instalados.
    pub fn installed(&self) -> Result<Vec<InstalledRuntime>> {
        Ok(self.inner.store.list()?.runtimes)
    }

    /// Apaga sobras de instalações e remoções interrompidas e os Javas substituídos sem uso.
    /// Chamado ao abrir o app.
    pub fn startup_cleanup(&self) -> Result<usize> {
        let leftovers = self.inner.store.cleanup_leftovers()?;
        let removed = self.remove_superseded_unused()?;
        Ok(leftovers + removed.len())
    }

    /// `java_choice`: a política com os Javas instalados.
    pub fn choose(&self, request: &JavaChoiceRequest) -> Result<JavaChoice> {
        policy::choose(request, self.inner.table, &self.installed()?)
    }

    /// Segura um Java enquanto um jogo o usa.
    #[must_use]
    pub fn lease(&self, id: &RuntimeId) -> RuntimeLease {
        *self.inner.leases.lock().entry(id.clone()).or_insert(0) += 1;
        RuntimeLease {
            id: id.clone(),
            leases: Arc::clone(&self.inner.leases),
        }
    }

    /// Se um jogo está usando o Java.
    #[must_use]
    pub fn is_in_game(&self, id: &RuntimeId) -> bool {
        self.inner.leases.is_leased(id)
    }

    /// Confere um Java executando-o (com cache por caminho e data).
    pub async fn validate(&self, runtime: &InstalledRuntime) -> Result<crate::probe::JavaInfo> {
        self.inner
            .validations
            .validate(self.inner.probe.as_ref(), &runtime.java)
            .await
    }

    /// A trava de instalação de quem pediu; a atualização em segundo plano cede a vez. Cancelar
    /// vale também durante a espera por outra instalação.
    async fn install_guard(&self, cancel: &CancellationToken) -> Result<InstallGuard<'_>> {
        let turn = self.inner.turns.request();
        Ok(InstallGuard {
            _lock: self.lock_install(cancel).await?,
            _turn: turn,
        })
    }

    async fn lock_install(
        &self,
        cancel: &CancellationToken,
    ) -> Result<tokio::sync::MutexGuard<'_, ()>> {
        cancel
            .run_until_cancelled(self.inner.install_lock.lock())
            .await
            .ok_or(Error::Cancelled)
    }

    /// O Java para a escolha: o já instalado, ou instala o que atende.
    pub async fn ensure_choice(
        &self,
        choice: &JavaChoice,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<InstalledRuntime> {
        let requirement = JavaRequirement {
            major: choice.major,
            max_update: choice.max_update,
        };
        if let Some(runtime) = &choice.runtime
            && (choice.reason == JavaChoiceReason::UserChoice
                || !self.is_reserve(&requirement, runtime))
        {
            return Ok(runtime.clone());
        }
        self.ensure(requirement, progress, cancel).await
    }

    /// O Java instalado mais novo que atende, ou instala um. Um Java instalado com teto (o
    /// "8 ≤ u312" do Forge 1.16.5 antigo) é só reserva para um pedido sem teto: uma vez por
    /// uso do app, tenta antes a atualização mais nova.
    pub async fn ensure(
        &self,
        requirement: JavaRequirement,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<InstalledRuntime> {
        let _guard = self.install_guard(cancel).await?;
        let installed = self.installed()?;
        match policy::pick_runtime(&requirement, &installed) {
            Some(reserve) if self.is_reserve(&requirement, reserve) => {
                self.replace_reserve(reserve, requirement, progress, cancel)
                    .await
            }
            Some(runtime) => Ok(runtime.clone()),
            None => self.install_newest(requirement, progress, cancel).await,
        }
    }

    /// Se o Java instalado tem teto, o pedido não, e a troca ainda não foi tentada neste uso.
    fn is_reserve(&self, requirement: &JavaRequirement, runtime: &InstalledRuntime) -> bool {
        requirement.max_update.is_none()
            && runtime.update_cap.is_some()
            && !self.capped_tried().contains(&requirement.major)
    }

    fn capped_tried(&self) -> std::sync::MutexGuard<'_, HashSet<u32>> {
        self.inner
            .capped_tried
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Instala o Temurin mais novo no lugar da reserva; se não der, a reserva serve. Só o
    /// cancelamento sobe como erro. Precisa da trava de instalação.
    async fn replace_reserve(
        &self,
        reserve: &InstalledRuntime,
        requirement: JavaRequirement,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<InstalledRuntime> {
        progress.stage(stages::RESOLVE, "java:etapa.resolve");
        let lookup = self.find_temurin(requirement, cancel);
        let result = match tokio::time::timeout(RESERVE_LOOKUP_LIMIT, lookup).await {
            Ok(Ok(build)) if build.version > reserve.version => {
                self.install_temurin(&build, requirement, progress, cancel)
                    .await
            }
            Ok(Ok(_)) => Ok(reserve.clone()),
            Ok(Err(error)) => Err(error),
            Err(_) => {
                tracing::warn!(id = %reserve.id, "Adoptium não respondeu a tempo; usando o Java instalado");
                Ok(reserve.clone())
            }
        };
        let runtime = match result {
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(error) => {
                tracing::warn!(%error, id = %reserve.id, "Java mais novo não instalado; usando o instalado");
                reserve.clone()
            }
            Ok(runtime) => runtime,
        };
        self.capped_tried().insert(requirement.major);
        Ok(runtime)
    }

    /// Instala a atualização mais nova que atende ao requisito: Temurin; se a fonte falhar,
    /// Mojang. Precisa da trava de instalação.
    async fn install_newest(
        &self,
        requirement: JavaRequirement,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<InstalledRuntime> {
        progress.stage(stages::RESOLVE, "java:etapa.resolve");
        // A consulta e o pacote vêm de servidores diferentes (API do Adoptium e GitHub
        // Releases): a falha de qualquer um dos dois leva à alternativa.
        let temurin = async {
            let build = self.find_temurin(requirement, cancel).await?;
            self.install_temurin(&build, requirement, progress, cancel)
                .await
        }
        .await;
        let error = match temurin {
            Err(error) if error.is_source_failure() => error,
            result => return result,
        };
        tracing::warn!(%error, major = requirement.major, "Adoptium falhou; tentando o runtime da Mojang");
        let mojang = async {
            let component = self.find_mojang(requirement, cancel).await?;
            self.install_mojang(&component, requirement, progress, cancel)
                .await
        }
        .await;
        match mojang {
            // Sem alternativa: o erro que vale é o do Adoptium (a fonte padrão).
            Err(mojang) if mojang.is_source_failure() => {
                tracing::warn!(error = %mojang, "runtime da Mojang também falhou");
                Err(error)
            }
            result => result,
        }
    }

    async fn find_temurin(
        &self,
        requirement: JavaRequirement,
        cancel: &CancellationToken,
    ) -> Result<AdoptiumBuild> {
        let platform = self.inner.store.platform();
        let found = match requirement.max_update {
            Some(cap) => {
                self.inner
                    .adoptium
                    .latest_up_to(requirement.major, cap, platform, Some(cancel))
                    .await?
            }
            None => {
                self.inner
                    .adoptium
                    .latest(requirement.major, platform, Some(cancel))
                    .await?
            }
        };
        found.ok_or_else(|| Error::NoBuild {
            source_name: JavaSource::Adoptium,
            major: requirement.major,
            max_update: requirement.max_update,
            platform: platform.label(),
        })
    }

    async fn find_mojang(
        &self,
        requirement: JavaRequirement,
        cancel: &CancellationToken,
    ) -> Result<MojangComponent> {
        let platform = self.inner.store.platform();
        let components = self.inner.mojang.components(platform, Some(cancel)).await?;
        MojangRuntimeClient::pick(&components, requirement.major, requirement.max_update)
            .cloned()
            .ok_or_else(|| Error::NoBuild {
                source_name: JavaSource::Mojang,
                major: requirement.major,
                max_update: requirement.max_update,
                platform: platform.label(),
            })
    }

    /// Baixa, confere o SHA-256, extrai em pasta temporária, valida e renomeia.
    async fn install_temurin(
        &self,
        build: &AdoptiumBuild,
        requirement: JavaRequirement,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<InstalledRuntime> {
        let platform = self.inner.store.platform();
        let id = RuntimeId::new(
            RuntimeSource::Temurin,
            &build.version,
            &build.release_name,
            platform,
        );
        if let Some(existing) = self.inner.store.get(&id)? {
            return Ok(existing);
        }
        progress.stage(stages::DOWNLOAD, "java:etapa.download");
        let archive = self.inner.downloads_dir.join(&build.package_name);
        let request = DownloadRequest::new(build.link.clone(), &archive)
            .expect_hash(HashFormat::Sha256, build.sha256.clone())
            .expect_size(build.size)
            .max_size(build.size);
        self.inner
            .http
            .download(&request, progress, Some(cancel))
            .await
            .map_err(Error::http(JavaSource::Adoptium))?;
        let result = self
            .install_from_archive(&archive, build, &id, requirement, progress, cancel)
            .await;
        // O pacote conferido não serve mais (instalado) ou está estragado (falhou ao extrair
        // ou validar); um download cancelado deixa só o `.part`, para retomar.
        if let Err(error) = std::fs::remove_file(&archive)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, path = %archive.display(), "pacote do Java não apagado");
        }
        result
    }

    async fn install_from_archive(
        &self,
        archive_path: &Path,
        build: &AdoptiumBuild,
        id: &RuntimeId,
        requirement: JavaRequirement,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<InstalledRuntime> {
        warden_core::fault::check("java.install.after_download")
            .map_err(|e| Error::io("extrair", archive_path, e))?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        progress.stage(stages::EXTRACT, "java:etapa.extract");
        let temp = self.inner.store.create_temp_dir()?;
        let result = async {
            let source = archive_path.to_owned();
            let target = temp.clone();
            let kind = build.kind;
            tokio::task::spawn_blocking(move || archive::extract(&source, kind, &target))
                .await
                .map_err(|error| Error::Internal(format!("extração interrompida: {error}")))??;
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let runtime = InstalledRuntime {
                source: RuntimeSource::Temurin,
                release_name: build.release_name.clone(),
                update_cap: requirement.max_update,
                mojang_component: None,
                archive_sha256: Some(build.sha256.clone()),
                ..self.blank_runtime(id, build.version)
            };
            self.validate_and_commit(&temp, runtime, requirement, progress)
                .await
        }
        .await;
        if result.is_err() {
            discard_temp(&temp);
        }
        result
    }

    /// Baixa os arquivos da Mojang numa pasta temporária, valida e renomeia.
    async fn install_mojang(
        &self,
        component: &MojangComponent,
        requirement: JavaRequirement,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<InstalledRuntime> {
        let platform = self.inner.store.platform();
        let id = RuntimeId::new(
            RuntimeSource::Mojang,
            &component.version,
            &component.version_name,
            platform,
        );
        if let Some(existing) = self.inner.store.get(&id)? {
            return Ok(existing);
        }
        let entries = self.inner.mojang.manifest(component, Some(cancel)).await?;
        progress.stage(stages::DOWNLOAD, "java:etapa.download");
        let temp = self.inner.store.create_temp_dir()?;
        let result = async {
            self.inner
                .mojang
                .download_all(&entries, &temp, progress, cancel)
                .await?;
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let runtime = InstalledRuntime {
                source: RuntimeSource::Mojang,
                release_name: component.version_name.clone(),
                update_cap: requirement.max_update,
                mojang_component: Some(component.name.clone()),
                archive_sha256: None,
                ..self.blank_runtime(&id, component.version)
            };
            self.validate_and_commit(&temp, runtime, requirement, progress)
                .await
        }
        .await;
        if result.is_err() {
            discard_temp(&temp);
        }
        result
    }

    fn blank_runtime(
        &self,
        id: &RuntimeId,
        version: crate::version::JavaVersion,
    ) -> InstalledRuntime {
        let platform = self.inner.store.platform();
        let home = self.inner.store.dir().join(id.as_str());
        InstalledRuntime {
            id: id.clone(),
            source: RuntimeSource::Temurin,
            version,
            vendor: String::new(),
            release_name: String::new(),
            arch: platform.arch_key().to_owned(),
            java: platform.java_in(&home),
            launcher: platform.javaw_in(&home),
            home,
            installed_at_ms: now_ms(),
            update_cap: None,
            mojang_component: None,
            archive_sha256: None,
            superseded_by: None,
        }
    }

    /// Executa o Java da pasta temporária, confere major, teto e 64 bits, e instala.
    async fn validate_and_commit(
        &self,
        temp: &Path,
        mut runtime: InstalledRuntime,
        requirement: JavaRequirement,
        progress: &dyn ProgressSink,
    ) -> Result<InstalledRuntime> {
        progress.stage(stages::VALIDATE, "java:etapa.validate");
        let platform = self.inner.store.platform();
        let java = platform.java_in(temp);
        if !java.is_file() {
            return Err(Error::Archive {
                path: temp.to_owned(),
                message: format!("sem o programa {}", relative_java(platform)),
            });
        }
        let info = self.inner.probe.probe(&java).await?;
        if info.version.major != requirement.major
            || requirement
                .max_update
                .is_some_and(|cap| info.version.security > cap)
        {
            return Err(Error::UnexpectedVersion {
                expected_major: requirement.major,
                max_update: requirement.max_update,
                found: info.version,
            });
        }
        runtime.vendor = info.vendor;
        // A versão que vale é a que o próprio Java informa.
        runtime.version = info.version;
        let store = self.inner.store.clone();
        let temp = temp.to_owned();
        tokio::task::spawn_blocking(move || store.commit(&temp, &runtime))
            .await
            .map_err(|error| Error::Internal(format!("instalação interrompida: {error}")))?
    }

    /// "Procurar atualizações do Java": para cada Java instalado e não substituído, instala a
    /// atualização mais nova do mesmo major (respeitando o teto; o Java da Mojang dá lugar ao
    /// Temurin) e marca o antigo como substituído; depois remove os substituídos que nenhum
    /// jogo está usando.
    pub async fn check_updates(
        &self,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<UpdateReport> {
        let _guard = self.install_guard(cancel).await?;
        let mut report = self.install_updates(progress, cancel).await?;
        let removed = self.remove_superseded_unused()?;
        for update in &mut report.updated {
            update.old_removed = removed.contains(&update.from);
        }
        report.removed = removed;
        Ok(report)
    }

    /// A procura de atualizações que o app faz sozinho: como [`Self::check_updates`], mas não
    /// remove nenhum Java, porque um teste pode ter acabado de escolher o antigo e ainda não o
    /// ter segurado ([`Self::lease`]); [`Self::startup_cleanup`] remove na próxima abertura.
    ///
    /// Quem precisa instalar um Java não espera por ela: a procura não começa se há uma
    /// instalação pedida e é interrompida se uma chega, com [`Error::Cancelled`] nos dois casos
    /// (o download recomeça de onde parou).
    pub async fn check_updates_in_background(
        &self,
        cancel: &CancellationToken,
    ) -> Result<UpdateReport> {
        let round = cancel.child_token();
        let _turn = self
            .inner
            .turns
            .background(&round)
            .ok_or(Error::Cancelled)?;
        let _lock = self.lock_install(&round).await?;
        self.install_updates(&NoProgress, &round).await
    }

    /// Instala as atualizações e marca os antigos, sem remover. Precisa da trava de instalação.
    async fn install_updates(
        &self,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<UpdateReport> {
        let mut report = UpdateReport::default();
        let installed = self.installed()?;
        let current: Vec<&InstalledRuntime> = installed
            .iter()
            .filter(|runtime| runtime.superseded_by.is_none())
            .collect();
        // Um canal = fonte + major + teto; só o Java mais novo de cada canal é conferido.
        let mut channels: Vec<&InstalledRuntime> = Vec::new();
        for runtime in current {
            let same = channels.iter_mut().find(|other| {
                other.source == runtime.source
                    && other.version.major == runtime.version.major
                    && other.update_cap == runtime.update_cap
            });
            match same {
                Some(other) if other.version < runtime.version => *other = runtime,
                Some(_) => {}
                None => channels.push(runtime),
            }
        }
        for runtime in channels {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let requirement = JavaRequirement {
                major: runtime.version.major,
                max_update: runtime.update_cap,
            };
            match self
                .update_one(runtime, requirement, progress, cancel)
                .await
            {
                Ok(Some(new)) => {
                    let mut old_ids: Vec<RuntimeId> = installed
                        .iter()
                        .filter(|other| {
                            other.source == runtime.source
                                && other.version.major == runtime.version.major
                                && other.update_cap == runtime.update_cap
                                && other.id != new.id
                                && other.superseded_by.is_none()
                        })
                        .map(|other| other.id.clone())
                        .collect();
                    old_ids.sort();
                    for old in old_ids {
                        self.mark_superseded(&old, &new.id)?;
                        report.updated.push(RuntimeUpdate {
                            from: old,
                            to: new.clone(),
                            old_removed: false,
                        });
                    }
                }
                Ok(None) => report.up_to_date.push(runtime.id.clone()),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(error) if error.is_source_failure() => {
                    tracing::warn!(%error, id = %runtime.id, "atualização do Java não conferida");
                    report.failed.push(runtime.id.clone());
                }
                Err(error) => return Err(error),
            }
        }
        Ok(report)
    }

    /// Instala a versão mais nova do canal, se for mais nova que `runtime`. O Java da Mojang só
    /// entra quando o Adoptium falha: o Temurin mais novo tem preferência sobre a atualização
    /// da própria Mojang.
    async fn update_one(
        &self,
        runtime: &InstalledRuntime,
        requirement: JavaRequirement,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<Option<InstalledRuntime>> {
        match runtime.source {
            RuntimeSource::Temurin => {
                self.newer_temurin(runtime, requirement, progress, cancel)
                    .await
            }
            RuntimeSource::Mojang => {
                let temurin = match self
                    .newer_temurin(runtime, requirement, progress, cancel)
                    .await
                {
                    Ok(Some(new)) => return Ok(Some(new)),
                    Err(error) if !error.is_source_failure() => return Err(error),
                    result => result,
                };
                let component = self.find_mojang(requirement, cancel).await?;
                if component.version <= runtime.version {
                    return match temurin {
                        // O Adoptium não publica este Java: a Mojang é a única fonte.
                        Err(Error::NoBuild { .. }) => Ok(None),
                        // Fora do ar, não dá para dizer que o Java está em dia.
                        result => result,
                    };
                }
                self.install_mojang(&component, requirement, progress, cancel)
                    .await
                    .map(Some)
            }
        }
    }

    /// Instala o Temurin mais novo que atende, se for mais novo que `runtime`.
    async fn newer_temurin(
        &self,
        runtime: &InstalledRuntime,
        requirement: JavaRequirement,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<Option<InstalledRuntime>> {
        let build = self.find_temurin(requirement, cancel).await?;
        if build.version <= runtime.version {
            return Ok(None);
        }
        self.install_temurin(&build, requirement, progress, cancel)
            .await
            .map(Some)
    }

    fn mark_superseded(&self, old: &RuntimeId, new: &RuntimeId) -> Result<()> {
        if let Some(mut runtime) = self.inner.store.get(old)? {
            runtime.superseded_by = Some(new.clone());
            RuntimeStore::write_metadata(&runtime)?;
        }
        Ok(())
    }

    /// Remove os Javas substituídos por uma atualização que nenhum jogo está usando. Devolve
    /// os removidos.
    pub fn remove_superseded_unused(&self) -> Result<Vec<RuntimeId>> {
        let mut removed = Vec::new();
        for runtime in self.installed()? {
            if runtime.superseded_by.is_some() && !self.is_in_game(&runtime.id) {
                self.inner.store.remove(&runtime.id)?;
                self.inner.validations.forget(&runtime.home);
                removed.push(runtime.id);
            }
        }
        Ok(removed)
    }

    /// `java_runtime_remove`: remove um Java, se nenhum jogo o estiver usando. Os packs que o
    /// usavam baixam de novo no próximo teste (ou usam outro do mesmo major).
    pub fn remove(&self, id: &RuntimeId) -> Result<()> {
        if self.is_in_game(id) {
            return Err(Error::RuntimeInUse { id: id.to_string() });
        }
        let runtime = self
            .inner
            .store
            .get(id)?
            .ok_or_else(|| Error::RuntimeNotFound { id: id.to_string() })?;
        self.inner.store.remove(id)?;
        self.inner.validations.forget(&runtime.home);
        Ok(())
    }

    /// "Remover Javas sem uso": remove os Javas que nenhum pack usa e nenhum jogo segura, e
    /// as pastas quebradas. Devolve os ids removidos.
    pub fn remove_unused(&self, packs: &[PackJavaInput]) -> Result<Vec<RuntimeId>> {
        let overview = self.overview(packs)?;
        let mut removed = Vec::new();
        for row in overview.runtimes {
            if row.packs.is_empty() && !row.in_game {
                self.inner.store.remove(&row.runtime.id)?;
                self.inner.validations.forget(&row.runtime.home);
                removed.push(row.runtime.id);
            }
        }
        for broken in self.inner.store.list()?.broken {
            self.inner.store.remove_broken(&broken)?;
        }
        Ok(removed)
    }

    /// A tabela de Java de Configurações: cada Java, os packs que o usam (com o motivo) e os
    /// packs cujo Java ainda será baixado. Um pack com várias escolhas aparece em cada Java que
    /// usa, uma vez só por Java (vale o motivo da primeira).
    pub fn overview(&self, packs: &[PackJavaInput]) -> Result<JavaOverview> {
        let listing = self.inner.store.list()?;
        let mut rows: Vec<RuntimeRow> = listing
            .runtimes
            .iter()
            .map(|runtime| RuntimeRow {
                runtime: runtime.clone(),
                packs: Vec::new(),
                in_game: self.is_in_game(&runtime.id),
            })
            .collect();
        let mut packs_to_download = Vec::new();
        let mut unresolved = Vec::new();
        for pack in packs {
            match policy::choose(&pack.request, self.inner.table, &listing.runtimes) {
                Ok(choice) => {
                    let use_ = PackJavaUse {
                        pack_id: pack.pack_id,
                        name: pack.name.clone(),
                        minecraft: pack.request.minecraft.clone(),
                        choice,
                    };
                    let row = use_.choice.runtime.as_ref().and_then(|runtime| {
                        rows.iter_mut().find(|row| row.runtime.id == runtime.id)
                    });
                    match row {
                        Some(row) => {
                            if !row.packs.iter().any(|other| other.pack_id == use_.pack_id) {
                                row.packs.push(use_);
                            }
                        }
                        // Sem Java instalado, toda escolha do pack cai no mesmo automático.
                        None => {
                            if !packs_to_download
                                .iter()
                                .any(|other: &PackJavaUse| other.pack_id == use_.pack_id)
                            {
                                packs_to_download.push(use_);
                            }
                        }
                    }
                }
                Err(Error::VersionRequirementUnknown { minecraft }) => {
                    if !unresolved
                        .iter()
                        .any(|other: &PackJavaUnresolved| other.pack_id == pack.pack_id)
                    {
                        unresolved.push(PackJavaUnresolved {
                            pack_id: pack.pack_id,
                            name: pack.name.clone(),
                            minecraft,
                        });
                    }
                }
                Err(error) => return Err(error),
            }
        }
        for row in &mut rows {
            row.packs.sort_by_key(|pack| pack.name.to_lowercase());
        }
        // Mais novo primeiro.
        rows.sort_by(|a, b| {
            b.runtime
                .version
                .cmp(&a.runtime.version)
                .then_with(|| a.runtime.id.cmp(&b.runtime.id))
        });
        Ok(JavaOverview {
            runtimes: rows,
            packs_to_download,
            unresolved,
            broken_count: u32::try_from(listing.broken.len()).unwrap_or(u32::MAX),
        })
    }

    /// Instala a atualização mais nova de um major (botão de teste e testes de rede).
    pub async fn install_latest(
        &self,
        requirement: JavaRequirement,
        cancel: &CancellationToken,
    ) -> Result<InstalledRuntime> {
        let _guard = self.install_guard(cancel).await?;
        self.install_newest(requirement, &NoProgress, cancel).await
    }
}

fn relative_java(platform: Platform) -> String {
    platform
        .java_in(Path::new(""))
        .to_string_lossy()
        .replace('\\', "/")
}

/// Apaga a pasta temporária de uma instalação que falhou. Se não der (antivírus), a limpeza da
/// próxima abertura apaga; o Java não aparece na lista porque a pasta começa com ponto.
fn discard_temp(temp: &Path) {
    if let Err(error) = remove_dir_with_retry(temp) {
        tracing::warn!(%error, path = %temp.display(), "pasta temporária do Java não apagada");
    }
}
