//! Adaptador do motor `portablemc` 5.0.5 (S1; ADR-0057).
//!
//! - A API do portablemc é síncrona e cria um runtime tokio próprio: a instalação roda numa
//!   thread dedicada, e o progresso volta por um canal.
//! - O único ponto de cancelamento do motor é antes do lote de downloads
//!   (`DownloadResources`). Cancelar responde na hora; a thread termina o lote em segundo
//!   plano, segurando a trava de instalação para a próxima esperar. Se o Warden fechar nesse
//!   meio-tempo, o arquivo pela metade fica com o nome `.part` (ADR-0140).
//! - A trava sempre volta: o motor desiste de um servidor calado e de um processor do Forge que
//!   não termina (ADR-0110).
//! - Versão exata do loader sempre (`LoaderVersion::Name`, `forge::Version::Name`): sem ela o
//!   motor consulta o meta do loader a cada abertura (S-R5-3 §13).
//! - Correções automáticas do motor que mexem em autenticação ou rede ficam desligadas
//!   (`fix_broken_authlib`, proxy legado): ARCHITECTURE §7.2 proíbe contorno de autenticação.
//! - O jogador e a pasta de jogo usados na instalação são provisórios; a linha de comando
//!   troca pelos de verdade ([`crate::command`]).

use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Arc, Mutex, PoisonError};

use portablemc::download::EntryErrorKind;
use portablemc::{base, fabric, forge, moj};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use warden_core::{CancellationToken, Progress, ProgressSink, error_chain};
use zip::result::ZipError;

use super::logging;
use super::{EngineDirs, LauncherEngine, stages};
use crate::decode::{decode_line, trim_line_end};
use crate::error::{Error, Result};
use crate::range::is_release_time;
use crate::spec::{GameSpec, InstalledGame, JavaRuntime, LoaderSpec};

/// Jogador provisório da instalação (trocado na linha de comando).
const INSTALL_PLAYER: &str = "WardenPlayer";

/// Nome do launcher passado ao jogo (`${launcher_name}`).
const LAUNCHER_NAME: &str = "warden";

/// Quem descobre a coordenada Maven do Forge (`1.7.10-10.13.4.1614-1.7.10`) a partir da
/// versão do `pack.toml` (`10.13.4.1614`). Só é consultado quando o Forge ainda não está
/// instalado.
#[async_trait::async_trait]
pub trait ForgeArtifactResolver: Send + Sync {
    /// A versão Maven (sem o grupo), ou `None` se o Forge não tem essa versão.
    async fn forge_artifact(
        &self,
        minecraft: &str,
        version: &str,
        cancel: &CancellationToken,
    ) -> Result<Option<String>>;
}

/// O catálogo da P1-05 como fonte das coordenadas do Forge.
#[derive(Debug, Clone)]
pub struct CatalogForgeResolver {
    catalog: Arc<warden_catalog::Catalog>,
}

impl CatalogForgeResolver {
    /// Usa o catálogo dado.
    #[must_use]
    pub fn new(catalog: Arc<warden_catalog::Catalog>) -> Self {
        Self { catalog }
    }
}

#[async_trait::async_trait]
impl ForgeArtifactResolver for CatalogForgeResolver {
    async fn forge_artifact(
        &self,
        minecraft: &str,
        version: &str,
        cancel: &CancellationToken,
    ) -> Result<Option<String>> {
        let versions = self
            .catalog
            .loader_versions(
                warden_catalog::Loader::Forge,
                minecraft,
                warden_catalog::Refresh::IfStale,
                Some(cancel),
            )
            .await
            .map_err(|error| Error::DownloadFailed {
                engine: error_chain(&error),
                missing: Vec::new(),
            })?;
        Ok(versions.get(version).map(|item| {
            item.maven
                .rsplit(':')
                .next()
                .unwrap_or(&item.maven)
                .to_owned()
        }))
    }
}

/// O motor portablemc.
pub struct PortableMcEngine {
    dirs: EngineDirs,
    forge_resolver: Option<Arc<dyn ForgeArtifactResolver>>,
    /// Uma instalação por vez no armazenamento compartilhado (inclusive a que continua em
    /// segundo plano depois de um cancelamento).
    install_lock: Arc<Mutex<()>>,
}

impl std::fmt::Debug for PortableMcEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortableMcEngine")
            .field("dirs", &self.dirs)
            .field("forge_resolver", &self.forge_resolver.is_some())
            .finish_non_exhaustive()
    }
}

impl PortableMcEngine {
    /// Motor com as pastas dadas. Sem `forge_resolver`, o Forge ainda não instalado é pedido
    /// como `<minecraft>-<versão>`.
    #[must_use]
    pub fn new(dirs: EngineDirs, forge_resolver: Option<Arc<dyn ForgeArtifactResolver>>) -> Self {
        Self {
            dirs,
            forge_resolver,
            install_lock: Arc::default(),
        }
    }

    /// As pastas.
    #[must_use]
    pub fn dirs(&self) -> &EngineDirs {
        &self.dirs
    }

    /// O nome que o portablemc espera para o Forge/NeoForge, sem rede quando já instalado.
    async fn loader_name(&self, spec: &GameSpec, cancel: &CancellationToken) -> Result<String> {
        let minecraft = spec.minecraft.as_str();
        match &spec.loader {
            LoaderSpec::NeoForge { version } => neoforge_name(minecraft, version),
            LoaderSpec::Forge { version } => {
                let candidates = forge_candidates(minecraft, version);
                if let Some(installed) = candidates.iter().find(|name| {
                    let id = format!("forge-{name}");
                    self.dirs
                        .versions
                        .join(&id)
                        .join(format!("{id}.json"))
                        .is_file()
                }) {
                    return Ok(installed.clone());
                }
                let Some(resolver) = &self.forge_resolver else {
                    return Ok(candidates[0].clone());
                };
                match resolver.forge_artifact(minecraft, version, cancel).await {
                    Ok(Some(name)) => Ok(name),
                    Ok(None) => Err(Error::LoaderVersionNotFound {
                        loader: "Forge".into(),
                        version: version.clone(),
                        minecraft: minecraft.to_owned(),
                        engine: "o Maven do Forge não lista esta versão".into(),
                    }),
                    Err(Error::Cancelled) => Err(Error::Cancelled),
                    Err(error) => {
                        // Sem catálogo (sem rede e sem cache), tenta o formato comum; o
                        // motor diz se não existir.
                        tracing::warn!(
                            error = %error_chain(&error),
                            "catálogo do Forge indisponível; tentando o nome padrão"
                        );
                        Ok(candidates[0].clone())
                    }
                }
            }
            _ => Ok(String::new()),
        }
    }
}

/// Nomes possíveis do Forge no Maven: `<mc>-<versão>` e `<mc>-<versão>-<mc>` (1.7.10 e
/// parte da 1.8 a 1.12.2). Aceita também a versão já completa.
pub(crate) fn forge_candidates(minecraft: &str, version: &str) -> Vec<String> {
    if version.starts_with(&format!("{minecraft}-")) {
        return vec![version.to_owned()];
    }
    vec![
        format!("{minecraft}-{version}"),
        format!("{minecraft}-{version}-{minecraft}"),
    ]
}

/// O nome do NeoForge no Maven e a conferência da versão do Minecraft que ele implica.
pub(crate) fn neoforge_name(minecraft: &str, version: &str) -> Result<String> {
    let mismatch = |implied: &str| Error::LoaderVersionNotFound {
        loader: "NeoForge".into(),
        version: version.to_owned(),
        minecraft: minecraft.to_owned(),
        engine: format!("o NeoForge {version} é do Minecraft {implied}"),
    };
    if minecraft == "1.20.1" {
        // O fork da 1.20.1 usa o artefato `net.neoforged:forge:1.20.1-<versão>`; a
        // 47.1.82 foi publicada sem o prefixo.
        if version.starts_with("1.20.1-") || version == "47.1.82" {
            return Ok(version.to_owned());
        }
        if version.starts_with("47.") {
            return Ok(format!("1.20.1-{version}"));
        }
        return Err(mismatch("posterior à 1.20.1"));
    }
    let numbers: Vec<u32> = version
        .split(['.', '-'])
        .take(3)
        .map_while(|part| part.parse().ok())
        .collect();
    let implied = match numbers.as_slice() {
        [major, minor, 0, ..] if *major >= 26 => format!("{major}.{minor}"),
        [major, minor, patch, ..] if *major >= 26 => format!("{major}.{minor}.{patch}"),
        [major, 0, ..] => format!("1.{major}"),
        [major, minor, ..] => format!("1.{major}.{minor}"),
        _ => return Err(mismatch("desconhecido")),
    };
    if implied == minecraft {
        Ok(version.to_owned())
    } else {
        Err(mismatch(&implied))
    }
}

/// Mensagem do progresso que a thread do motor manda.
enum EngineMessage {
    Stage(&'static str),
    Progress(Progress),
}

/// Ponte entre os eventos do portablemc e o Warden.
struct Bridge {
    sender: mpsc::UnboundedSender<EngineMessage>,
    cancel: CancellationToken,
    cancelled_here: bool,
    hierarchy: Vec<String>,
    /// Pasta das bibliotecas, onde [`remove_broken_libraries`] procura.
    libraries_dir: PathBuf,
}

impl Bridge {
    fn send(&self, message: EngineMessage) {
        // A outra ponta pode já ter ido embora (cancelamento); o progresso some.
        let _ = self.sender.send(message);
    }

    fn base(&mut self, event: base::Event<'_>) {
        use base::Event as E;
        match event {
            E::LoadHierarchy { .. } => self.send(EngineMessage::Stage(stages::VERSION)),
            E::LoadedHierarchy { hierarchy } => {
                self.hierarchy = hierarchy.iter().map(|v| v.name().to_owned()).collect();
                self.send(EngineMessage::Stage(stages::VERIFY));
            }
            E::FilterLibraries { libraries } => {
                forget_legacy_forge_download(&self.libraries_dir, libraries);
            }
            E::LoadedLibraries { libraries } => {
                remove_broken_libraries(&self.libraries_dir, libraries);
            }
            E::DownloadResources { cancel } => {
                if self.cancel.is_cancelled() {
                    *cancel = true;
                    self.cancelled_here = true;
                }
                self.send(EngineMessage::Stage(stages::DOWNLOAD));
            }
            E::DownloadProgress {
                size, total_size, ..
            } => self.send(EngineMessage::Progress(Progress::bytes(
                u64::from(size),
                Some(u64::from(total_size)),
            ))),
            E::DownloadedResources => self.send(EngineMessage::Stage(stages::FINALIZE)),
            _ => {}
        }
    }

    fn mojang(&mut self, event: moj::Event<'_>) {
        if let moj::Event::Base(event) = event {
            self.base(event);
        }
    }
}

/// Apaga as bibliotecas já baixadas que não abrem como zip, entre as que não têm tamanho nem
/// SHA-1 (Fabric e Forge antigo): nelas o motor só confere se o arquivo existe. Até a
/// ADR-0140, um download interrompido podia deixar uma pela metade com o nome final. Roda
/// antes da conferência do motor, que baixa de novo a que faltar.
fn remove_broken_libraries(libraries_dir: &Path, libraries: &[base::LoadedLibrary]) {
    for library in libraries {
        // Um caminho próprio (`path`) só vem com `downloads`; aqui o caminho sai do nome.
        let (Some(download), None) = (&library.download, &library.path) else {
            continue;
        };
        if download.size.is_some() || !matches!(library.name.extension(), "jar" | "zip") {
            continue;
        }
        remove_if_broken(&libraries_dir.join(library.name.file()));
    }
}

/// Tira o endereço do jar principal do Forge antigo (o da 1.7.10) quando ele falta ou não abre
/// como zip. Esse jar sai de dentro do instalador, mas o motor anota nele um endereço que não o
/// serve: baixar falharia em toda tentativa. Sem endereço, o motor dá por falta dele
/// (`LibraryNotFound`) e reinstala o Forge (ADR-0140). Roda antes de
/// [`remove_broken_libraries`], que ignora biblioteca sem endereço.
fn forget_legacy_forge_download(libraries_dir: &Path, libraries: &mut [base::LoadedLibrary]) {
    for library in libraries {
        let (Some(download), None) = (&library.download, &library.path) else {
            continue;
        };
        let is_forge =
            library.name.group() == "net.minecraftforge" && library.name.artifact() == "forge";
        // O Forge novo traz o tamanho: o motor confere e baixa sozinho.
        if !is_forge || download.size.is_some() {
            continue;
        }
        let file = libraries_dir.join(library.name.file());
        remove_if_broken(&file);
        // Se o quebrado não pôde ser apagado, ele continua lá e nada muda.
        if !file.is_file() {
            library.download = None;
        }
    }
}

/// Apaga o jar que não abre como zip, para o motor recolocá-lo.
fn remove_if_broken(file: &Path) {
    if !is_broken_zip(file) {
        return;
    }
    match warden_core::remove_file_with_retry(file) {
        Ok(()) => tracing::warn!(
            file = %file.display(),
            "biblioteca incompleta apagada; o motor vai recolocá-la"
        ),
        Err(error) => tracing::warn!(
            file = %file.display(),
            %error,
            "biblioteca incompleta não pôde ser apagada"
        ),
    }
}

/// Se o arquivo existe, pode ser lido e não é um zip inteiro. O índice do zip fica no fim do
/// arquivo, então um pela metade não abre. Falha de leitura não prova nada: fica como está.
fn is_broken_zip(file: &Path) -> bool {
    let Ok(reader) = fs::File::open(file) else {
        return false;
    };
    match zip::ZipArchive::new(BufReader::new(reader)) {
        Err(ZipError::InvalidArchive(_)) => true,
        Err(ZipError::Io(error)) => error.kind() == io::ErrorKind::UnexpectedEof,
        _ => false,
    }
}

impl moj::Handler for Bridge {
    fn on_event(&mut self, event: moj::Event<'_>) {
        self.mojang(event);
    }
}

impl fabric::Handler for Bridge {
    fn on_event(&mut self, event: fabric::Event<'_>) {
        if let fabric::Event::Mojang(event) = event {
            self.mojang(event);
        }
    }
}

impl forge::Handler for Bridge {
    fn on_event(&mut self, event: forge::Event<'_>) {
        use forge::Event as E;
        match event {
            E::Mojang(event) => self.mojang(event),
            E::Installing { .. } | E::FetchInstaller { .. } | E::RunInstallerProcessor { .. } => {
                self.send(EngineMessage::Stage(stages::LOADER));
            }
            _ => {}
        }
    }
}

/// Tudo o que a thread do motor precisa (dono, para atravessar a thread).
struct Job {
    dirs: EngineDirs,
    spec: GameSpec,
    loader_name: String,
    java: PathBuf,
}

/// Configura o instalador Mojang que todos os outros usam por baixo.
fn configure(installer: &mut moj::Installer, job: &Job) {
    installer
        .base_mut()
        .set_versions_dir(&job.dirs.versions)
        .set_libraries_dir(&job.dirs.libraries)
        .set_assets_dir(&job.dirs.assets)
        .set_jvm_dir(&job.dirs.jvm)
        .set_bin_dir(&job.dirs.natives)
        .set_mc_dir(&job.dirs.placeholder_game_dir)
        .set_launcher_name(LAUNCHER_NAME)
        .set_launcher_version(env!("CARGO_PKG_VERSION"))
        .set_jvm_policy(base::JvmPolicy::Static(job.java.clone()));
    installer
        .set_auth_offline_username(INSTALL_PLAYER)
        .set_fix_broken_authlib(false)
        .set_fix_legacy_proxy(false)
        .set_fix_legacy_merge_sort(false)
        .set_fix_legacy_quick_play(false)
        .set_fix_legacy_resolution(false);
}

/// O resultado cru da thread.
struct RawInstall {
    game: base::Game,
    hierarchy: Vec<String>,
}

/// Erro da thread, ainda sem tradução (a cadeia do motor e a categoria).
#[derive(Debug)]
enum RawError {
    Cancelled,
    /// Um arquivo local que não pôde ser lido ou gravado.
    Disk {
        path: PathBuf,
        source: io::Error,
    },
    Engine(EngineFailure),
}

/// Categoria do erro do motor.
#[derive(Debug, PartialEq, Eq)]
enum FailureKind {
    VersionNotFound,
    LoaderVersionNotFound,
    LoaderInstall,
    /// Um passo do instalador do loader terminou com erro. A saída dele vai na cadeia, então o
    /// texto não serve para decidir se foi a rede: é [`ended_offline`] quem diz.
    LoaderProcessor {
        offline: bool,
    },
    Download,
    Jvm,
    Files,
    Other,
}

#[derive(Debug)]
struct EngineFailure {
    kind: FailureKind,
    chain: String,
    /// Os arquivos do lote de downloads que falharam.
    missing: Vec<PathBuf>,
}

/// O erro do motor na categoria dada, salvo quando a causa é o disco: aí é ela que vale, mesmo
/// que outros arquivos do lote tenham falhado pela rede.
fn failure(kind: FailureKind, error: &(dyn std::error::Error + 'static)) -> RawError {
    if let Some(disk) = find_disk_error(error) {
        return disk;
    }
    let mut chain = error_chain(error);
    let mut missing = Vec::new();
    if let Some(batch) = find_batch(error) {
        for (index, entry) in batch.iter_errors().enumerate() {
            if index < 5 {
                chain.push_str("\n- ");
                chain.push_str(&error_chain(entry));
            }
            missing.push(entry.file().to_path_buf());
        }
    }
    RawError::Engine(EngineFailure {
        kind,
        chain,
        missing,
    })
}

/// A falha de disco por baixo do erro do motor. Só olha o que o motor guardou direto como erro de
/// arquivo: o `reqwest` também leva um [`io::Error`] por dentro, mas o dele é da rede.
fn find_disk_error(error: &(dyn std::error::Error + 'static)) -> Option<RawError> {
    let mut current = Some(error);
    while let Some(item) = current {
        match item.downcast_ref::<base::Error>() {
            Some(base::Error::Internal { error, origin }) => {
                // Não conseguir abrir o Java não é problema dos arquivos do jogo.
                if origin.starts_with("spawn: ") {
                    return None;
                }
                return disk_error(error.as_ref(), origin_path(origin));
            }
            Some(base::Error::Download { batch }) => {
                return batch.iter_errors().find_map(|entry| match entry.kind() {
                    EntryErrorKind::Internal(error) => disk_error(error.as_ref(), entry.file()),
                    _ => None,
                });
            }
            _ => current = item.source(),
        }
    }
    None
}

/// O erro no arquivo dado, se for um erro de disco.
fn disk_error(
    error: &(dyn std::error::Error + Send + Sync + 'static),
    path: &Path,
) -> Option<RawError> {
    let error = match error.downcast_ref::<ZipError>() {
        Some(ZipError::Io(error)) => error,
        _ => error.downcast_ref::<io::Error>()?,
    };
    // `io::Error` não se copia: o código do sistema refaz o mesmo erro.
    is_disk(error).then(|| RawError::Disk {
        path: path.to_path_buf(),
        source: error.raw_os_error().map_or_else(
            || io::Error::new(error.kind(), error.to_string()),
            io::Error::from_raw_os_error,
        ),
    })
}

/// Se o erro é do disco: sem espaço, arquivo em uso, sem permissão, ou um arquivo no lugar de uma
/// pasta (e o contrário).
fn is_disk(error: &io::Error) -> bool {
    use io::ErrorKind as K;
    matches!(
        error.kind(),
        K::StorageFull
            | K::QuotaExceeded
            | K::ReadOnlyFilesystem
            | K::PermissionDenied
            | K::ResourceBusy
            | K::NotADirectory
            | K::IsADirectory
            | K::AlreadyExists
    )
    // Arquivo em uso (32 e 33) e disco cheio (39 e 112). No Linux os números são outros.
    || cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33 | 39 | 112))
}

/// O arquivo de que fala a origem de um erro do motor: o caminho sozinho ou depois do que ele
/// fazia (`create dir: <caminho>`, `extract: <nome>, from: <caminho>, to: <caminho>`).
fn origin_path(origin: &str) -> &Path {
    if Path::new(origin).is_absolute() {
        return Path::new(origin);
    }
    let path = [", to: ", ", from: ", ": "]
        .iter()
        .find_map(|mark| origin.split_once(mark))
        .map_or(origin, |(_, path)| path);
    Path::new(path)
}

/// O lote de downloads com erro, quando a falha é dele.
fn find_batch<'a>(
    error: &'a (dyn std::error::Error + 'static),
) -> Option<&'a portablemc::download::BatchResult> {
    let mut current = Some(error);
    while let Some(item) = current {
        if let Some(base::Error::Download { batch }) = item.downcast_ref::<base::Error>() {
            return Some(batch);
        }
        current = item.source();
    }
    None
}

fn base_kind(error: &base::Error) -> FailureKind {
    match error {
        base::Error::VersionNotFound { .. } => FailureKind::VersionNotFound,
        base::Error::Download { .. } => FailureKind::Download,
        base::Error::JvmNotFound { .. } => FailureKind::Jvm,
        base::Error::HierarchyLoop { .. }
        | base::Error::AssetsNotFound { .. }
        | base::Error::ClientNotFound { .. }
        | base::Error::LibraryNotFound { .. }
        | base::Error::MainClassNotFound { .. } => FailureKind::Files,
        _ => FailureKind::Other,
    }
}

fn mojang_kind(error: &moj::Error) -> FailureKind {
    match error {
        moj::Error::Base(error) => base_kind(error),
        _ => FailureKind::Other,
    }
}

fn is_cancel(error: &base::Error) -> bool {
    matches!(error, base::Error::DownloadResourcesCancelled { .. })
}

/// O erro da instalação do Forge ou do NeoForge.
fn forge_failure(error: &forge::Error) -> RawError {
    match error {
        forge::Error::Mojang(moj::Error::Base(base)) if is_cancel(base) => RawError::Cancelled,
        forge::Error::Mojang(inner) => failure(mojang_kind(inner), error),
        forge::Error::InstallerNotFound { .. } | forge::Error::LatestVersionNotFound { .. } => {
            failure(FailureKind::LoaderVersionNotFound, error)
        }
        forge::Error::InstallerProcessorFailed { name, output } => {
            RawError::Engine(EngineFailure {
                kind: FailureKind::LoaderProcessor {
                    offline: ended_offline(output),
                },
                chain: format!(
                    "{}\n{}",
                    error_chain(error),
                    processor_report(name.as_str(), output)
                ),
                missing: Vec::new(),
            })
        }
        _ => failure(FailureKind::LoaderInstall, error),
    }
}

/// Até quantos bytes do fim de cada saída do processor vão para os detalhes técnicos.
const PROCESSOR_OUTPUT_TAIL: usize = 4 * 1024;

/// O processor que falhou, o código de saída e o fim do que ele escreveu, sem a pasta do usuário
/// (vai para "Detalhes técnicos", que a pessoa pode copiar e mandar).
fn processor_report(name: &str, output: &Output) -> String {
    let code = output
        .status
        .code()
        .map_or_else(|| "nenhum".to_owned(), |code| code.to_string());
    let mut report = format!("processor: {name}\ncódigo de saída: {code}");
    for (title, bytes) in [("erros", &output.stderr), ("saída", &output.stdout)] {
        let text = tail_text(bytes, PROCESSOR_OUTPUT_TAIL);
        if !text.is_empty() {
            // Escrever numa `String` não falha.
            let _ = write!(report, "\n{title}:\n{text}");
        }
    }
    for home in ["USERPROFILE", "HOME"] {
        if let Some(home) = std::env::var_os(home) {
            let home = Path::new(&home).display().to_string();
            // Uma pasta curta demais (`/`, `C:\`) estragaria o texto.
            if home.len() > 3 {
                report = report.replace(&home, "<usuário>");
            }
        }
    }
    report
}

/// O fim da saída, até `max` bytes, começando numa linha inteira.
fn tail_text(bytes: &[u8], max: usize) -> String {
    let start = bytes.len().saturating_sub(max);
    let mut lines = bytes[start..].split(|byte| *byte == b'\n');
    if start > 0 {
        // O corte caiu no meio desta.
        lines.next();
    }
    let lines: Vec<String> = lines.map(|line| decode_line(trim_line_end(line))).collect();
    lines.join("\n").trim_end().to_owned()
}

/// As exceções do Java que indicam falta de conexão.
const OFFLINE_EXCEPTIONS: [&str; 7] = [
    "java.net.UnknownHostException",
    "java.net.ConnectException",
    "java.net.NoRouteToHostException",
    "java.net.SocketException",
    "java.net.SocketTimeoutException",
    "java.net.http.HttpConnectTimeoutException",
    "java.net.http.HttpTimeoutException",
];

/// Se o processor terminou por falta de conexão. Só conta a última exceção que ele escreveu, com
/// as causas dela: uma queda anterior pode ter sido superada por outra tentativa.
fn ended_offline(output: &Output) -> bool {
    // O Java escreve nos erros a exceção que o encerra.
    [&output.stderr, &output.stdout]
        .into_iter()
        .find_map(|bytes| last_exception_is_offline(bytes))
        .unwrap_or(false)
}

/// `None` se não houver exceção nenhuma no texto.
fn last_exception_is_offline(bytes: &[u8]) -> Option<bool> {
    let mut found = None;
    for line in bytes.split(|byte| *byte == b'\n').rev() {
        let line = decode_line(line);
        let line = line.trim();
        let cause = line.strip_prefix("Caused by: ");
        let Some(name) = exception_name(cause.unwrap_or(line)) else {
            continue;
        };
        let offline = found.unwrap_or(false) || OFFLINE_EXCEPTIONS.contains(&name);
        found = Some(offline);
        // As causas vêm depois da exceção: a primeira linha sem "Caused by" é o começo dela.
        if cause.is_none() {
            break;
        }
    }
    found
}

/// O nome da exceção numa linha do Java (`Exception in thread "main" <nome>: <mensagem>`).
fn exception_name(line: &str) -> Option<&str> {
    let line = line
        .strip_prefix("Exception in thread \"main\" ")
        .unwrap_or(line);
    let name = line.split([':', ' ']).next()?;
    let is_exception =
        name.contains('.') && (name.ends_with("Exception") || name.ends_with("Error"));
    is_exception.then_some(name)
}

/// O nome da versão do loader em `versions/`, como o motor a chama. `None` no vanilla.
fn loader_version_id(job: &Job) -> Option<String> {
    let minecraft = job.spec.minecraft.as_str();
    let name = &job.loader_name;
    match &job.spec.loader {
        LoaderSpec::Vanilla => None,
        LoaderSpec::Fabric { version } => Some(format!("fabric-{minecraft}-{version}")),
        LoaderSpec::Quilt { version } => Some(format!("quilt-{minecraft}-{version}")),
        LoaderSpec::Forge { .. } => Some(format!("forge-{name}")),
        LoaderSpec::NeoForge { .. } => Some(format!("neoforge-{name}")),
    }
}

/// Apaga o JSON da versão que não é um JSON inteiro. O motor só pede de novo o que falta: um
/// cortado (de antes da ADR-0110) impediria esse loader de abrir para sempre. Falha de leitura
/// não prova nada: fica como está.
fn remove_broken_version_json(versions: &Path, id: &str) {
    let file = versions.join(id).join(format!("{id}.json"));
    let Ok(content) = fs::read(&file) else {
        return;
    };
    let Err(cause) = serde_json::from_slice::<serde::de::IgnoredAny>(&content) else {
        return;
    };
    match warden_core::remove_file_with_retry(&file) {
        Ok(()) => tracing::warn!(
            file = %file.display(),
            %cause,
            "JSON do loader estragado apagado; o motor vai pedi-lo de novo"
        ),
        Err(error) => tracing::warn!(
            file = %file.display(),
            %error,
            "JSON do loader estragado não pôde ser apagado"
        ),
    }
}

/// Deixa o armazenamento pronto para o motor. Só com a trava de instalação na mão.
fn prepare(job: &Job) -> std::result::Result<(), RawError> {
    // O motor canoniza estas pastas no fim e falha se alguma não existir (por exemplo
    // `libraries/` numa instalação sem nenhuma biblioteca a baixar).
    for dir in [
        &job.dirs.placeholder_game_dir,
        &job.dirs.versions,
        &job.dirs.libraries,
        &job.dirs.assets,
        &job.dirs.natives,
        &job.dirs.jvm,
    ] {
        fs::create_dir_all(dir).map_err(|source| RawError::Disk {
            path: dir.clone(),
            source,
        })?;
    }
    if let Some(id) = loader_version_id(job) {
        remove_broken_version_json(&job.dirs.versions, &id);
    }
    Ok(())
}

/// A instalação, dentro da thread do motor.
fn run_install(job: &Job, bridge: &mut Bridge) -> std::result::Result<base::Game, RawError> {
    prepare(job)?;
    let minecraft = job.spec.minecraft.as_str().to_owned();
    match &job.spec.loader {
        LoaderSpec::Vanilla => {
            let mut installer = moj::Installer::new(minecraft);
            configure(&mut installer, job);
            installer
                .install(&mut *bridge)
                .map_err(|error| match &error {
                    moj::Error::Base(base) if is_cancel(base) => RawError::Cancelled,
                    _ => failure(mojang_kind(&error), &error),
                })
        }
        LoaderSpec::Fabric { version } | LoaderSpec::Quilt { version } => {
            let loader = if matches!(job.spec.loader, LoaderSpec::Quilt { .. }) {
                fabric::Loader::Quilt
            } else {
                fabric::Loader::Fabric
            };
            let mut installer = fabric::Installer::new(
                loader,
                fabric::GameVersion::Name(minecraft),
                fabric::LoaderVersion::Name(version.clone()),
            );
            configure(installer.mojang_mut(), job);
            installer
                .install(&mut *bridge)
                .map_err(|error| match &error {
                    fabric::Error::Mojang(moj::Error::Base(base)) if is_cancel(base) => {
                        RawError::Cancelled
                    }
                    fabric::Error::Mojang(inner) => failure(mojang_kind(inner), &error),
                    fabric::Error::GameVersionNotFound { .. } => {
                        failure(FailureKind::VersionNotFound, &error)
                    }
                    fabric::Error::LoaderVersionNotFound { .. }
                    | fabric::Error::LatestVersionNotFound { .. } => {
                        failure(FailureKind::LoaderVersionNotFound, &error)
                    }
                    _ => failure(FailureKind::Other, &error),
                })
        }
        LoaderSpec::Forge { .. } | LoaderSpec::NeoForge { .. } => {
            let loader = if matches!(job.spec.loader, LoaderSpec::Forge { .. }) {
                forge::Loader::Forge
            } else {
                forge::Loader::NeoForge
            };
            let mut installer =
                forge::Installer::new(loader, forge::Version::Name(job.loader_name.clone()));
            configure(installer.mojang_mut(), job);
            installer
                .install(&mut *bridge)
                .map_err(|error| forge_failure(&error))
        }
    }
}

/// Texto de erro que indica falta de conexão (o motor não expõe o tipo do `reqwest`).
fn looks_like_network(chain: &str) -> bool {
    let lower = chain.to_ascii_lowercase();
    [
        "error sending request",
        "tcp connect error",
        "dns error",
        "connection refused",
        "connection reset",
        "timed out",
        "os error 10060",
        "os error 10061",
        "os error 11001",
        "os error 111",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Traduz o erro da thread.
fn translate(error: RawError, spec: &GameSpec, java: &Path) -> Error {
    let EngineFailure {
        kind,
        chain,
        missing,
    } = match error {
        RawError::Cancelled => return Error::Cancelled,
        RawError::Disk { path, source } => {
            return Error::io("ler ou gravar o arquivo do jogo", path, source);
        }
        RawError::Engine(failure) => failure,
    };
    let loader = spec.loader.label().to_owned();
    let minecraft = spec.minecraft.as_str().to_owned();
    match kind {
        FailureKind::VersionNotFound => Error::MinecraftVersionNotFound {
            minecraft,
            engine: chain,
        },
        FailureKind::LoaderVersionNotFound => Error::LoaderVersionNotFound {
            loader,
            version: spec.loader.version().unwrap_or_default().to_owned(),
            minecraft,
            engine: chain,
        },
        FailureKind::Jvm => Error::JavaUnusable {
            path: java.to_path_buf(),
            message: chain,
        },
        FailureKind::LoaderProcessor { offline: true } => Error::NetworkUnavailable {
            engine: chain,
            missing,
        },
        FailureKind::LoaderProcessor { offline: false } => Error::LoaderInstallFailed {
            loader,
            engine: chain,
        },
        _ if looks_like_network(&chain) => Error::NetworkUnavailable {
            engine: chain,
            missing,
        },
        FailureKind::Download => Error::DownloadFailed {
            engine: chain,
            missing,
        },
        FailureKind::LoaderInstall => Error::LoaderInstallFailed {
            loader,
            engine: chain,
        },
        FailureKind::Files => Error::GameFilesInvalid { message: chain },
        FailureKind::Other => Error::Internal { message: chain },
    }
}

/// Lê o JSON de uma versão instalada.
fn read_version_json(versions: &Path, id: &str) -> Result<Value> {
    let path = versions.join(id).join(format!("{id}.json"));
    let bytes = fs::read(&path).map_err(|error| Error::io("ler o JSON da versão", &path, error))?;
    serde_json::from_slice(&bytes).map_err(|error| Error::GameFilesInvalid {
        message: format!("{}: {error}", path.display()),
    })
}

/// Monta o [`InstalledGame`] a partir do que o motor devolveu.
pub(crate) fn finish(
    spec: &GameSpec,
    dirs: &EngineDirs,
    game: base::Game,
    hierarchy: Vec<String>,
) -> Result<InstalledGame> {
    let base::Game {
        main_class,
        mut jvm_args,
        game_args,
        ..
    } = game;
    let jsons = hierarchy
        .iter()
        .map(|id| read_version_json(&dirs.versions, id))
        .collect::<Result<Vec<_>>>()?;
    let release_time = jsons
        .iter()
        .rev()
        .find_map(|json| json.get("releaseTime").and_then(Value::as_str))
        .filter(|time| is_release_time(time))
        .ok_or_else(|| Error::GameFilesInvalid {
            message: format!("{spec}: nenhuma versão da hierarquia tem releaseTime"),
        })?
        .to_owned();
    let decision = logging::decide(
        &spec.loader,
        spec.minecraft.as_str(),
        &release_time,
        &jvm_args,
    );
    if decision.strip_engine_arg {
        logging::strip_config_args(&mut jvm_args);
    }
    let game_dir_placeholder = game_args
        .iter()
        .position(|arg| arg == "--gameDir")
        .and_then(|index| game_args.get(index + 1))
        .cloned()
        .unwrap_or_else(|| dirs.placeholder_game_dir.display().to_string());
    Ok(InstalledGame {
        spec: spec.clone(),
        version_id: hierarchy.first().cloned().unwrap_or_default(),
        hierarchy,
        release_time,
        main_class,
        jvm_args,
        game_args,
        game_dir_placeholder,
        logging: decision.config,
    })
}

#[async_trait::async_trait]
impl LauncherEngine for PortableMcEngine {
    async fn install(
        &self,
        spec: &GameSpec,
        java: &JavaRuntime,
        progress: &dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Result<InstalledGame> {
        spec.loader.validate()?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        progress.stage(stages::VERSION, stages::VERSION);
        let loader_name = self.loader_name(spec, cancel).await?;
        let job = Job {
            dirs: self.dirs.clone(),
            spec: spec.clone(),
            loader_name,
            java: java.java.clone(),
        };
        let (sender, mut messages) = mpsc::unbounded_channel();
        let (done, result) = oneshot::channel();
        let lock = Arc::clone(&self.install_lock);
        let thread_cancel = cancel.clone();
        std::thread::Builder::new()
            .name("warden-launcher-install".into())
            .spawn(move || {
                let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
                // Cancelado enquanto esperava a vez: não há o que instalar.
                if thread_cancel.is_cancelled() {
                    let _ = done.send((Err(RawError::Cancelled), job));
                    return;
                }
                let mut bridge = Bridge {
                    sender,
                    cancel: thread_cancel,
                    cancelled_here: false,
                    hierarchy: Vec::new(),
                    libraries_dir: job.dirs.libraries.clone(),
                };
                let outcome = run_install(&job, &mut bridge).map(|game| RawInstall {
                    game,
                    hierarchy: std::mem::take(&mut bridge.hierarchy),
                });
                let outcome = match outcome {
                    Err(_) if bridge.cancelled_here => Err(RawError::Cancelled),
                    other => other,
                };
                let _ = done.send((outcome, job));
            })
            .map_err(|error| Error::internal(format!("thread do motor: {error}")))?;

        let mut result = result;
        let (outcome, job) = loop {
            tokio::select! {
                message = messages.recv() => match message {
                    Some(EngineMessage::Stage(stage)) => progress.stage(stage, stage),
                    Some(EngineMessage::Progress(value)) => progress.progress(value),
                    None => {}
                },
                finished = &mut result => {
                    break finished
                        .map_err(|_| Error::internal("a thread do motor terminou sem resposta"))?;
                }
                () = cancel.cancelled() => return Err(Error::Cancelled),
            }
        };
        while let Ok(message) = messages.try_recv() {
            match message {
                EngineMessage::Stage(stage) => progress.stage(stage, stage),
                EngineMessage::Progress(value) => progress.progress(value),
            }
        }
        let raw = outcome.map_err(|error| translate(error, spec, &job.java))?;
        finish(spec, &self.dirs, raw.game, raw.hierarchy)
    }
}

#[cfg(test)]
mod tests {
    use warden_core::{CoreErrorCode, DomainCode, DomainError as _};

    use super::*;

    #[test]
    fn nomes_do_forge() {
        assert_eq!(
            forge_candidates("1.7.10", "10.13.4.1614"),
            vec![
                "1.7.10-10.13.4.1614".to_owned(),
                "1.7.10-10.13.4.1614-1.7.10".to_owned()
            ]
        );
        assert_eq!(
            forge_candidates("1.20.1", "1.20.1-47.4.10"),
            vec!["1.20.1-47.4.10".to_owned()]
        );
    }

    #[test]
    fn nomes_do_neoforge_e_conferencia_da_versao_do_jogo() {
        assert_eq!(
            neoforge_name("1.20.1", "47.1.106").unwrap(),
            "1.20.1-47.1.106"
        );
        assert_eq!(
            neoforge_name("1.20.1", "1.20.1-47.1.106").unwrap(),
            "1.20.1-47.1.106"
        );
        assert_eq!(neoforge_name("1.21.1", "21.1.252").unwrap(), "21.1.252");
        assert_eq!(neoforge_name("1.21", "21.0.167").unwrap(), "21.0.167");
        assert_eq!(neoforge_name("26.2", "26.2.0.88").unwrap(), "26.2.0.88");
        assert_eq!(
            neoforge_name("26.1.2", "26.1.2.15-beta").unwrap(),
            "26.1.2.15-beta"
        );
        for (minecraft, version) in [
            ("1.21.1", "21.4.10"),
            ("1.20.1", "21.1.252"),
            ("26.3", "26.2.0.88"),
            ("1.21.1", "abc"),
        ] {
            let error = neoforge_name(minecraft, version).unwrap_err();
            assert!(
                matches!(error, Error::LoaderVersionNotFound { .. }),
                "{minecraft} {version}"
            );
        }
    }

    #[test]
    fn erros_de_rede_reconhecidos_pelo_texto() {
        assert!(looks_like_network(
            "error sending request for url (https://meta.fabricmc.net/v2/x)\ncausa: tcp connect error"
        ));
        assert!(looks_like_network(
            "A connection attempt failed (os error 10060)"
        ));
        // O texto do `reqwest` quando o servidor se cala (ADR-0110).
        assert!(looks_like_network(
            "internal: error decoding response body\ncausa: operation timed out"
        ));
        assert!(!looks_like_network("installer processor execution failed"));
        // Um processor que não terminou não é falta de internet.
        let stuck = forge::Error::InstallerProcessorStuck {
            name: "net.minecraftforge:binarypatcher:1.1.1".parse().unwrap(),
            limit: std::time::Duration::from_mins(10),
        };
        assert!(!looks_like_network(&error_chain(&stuck)));
    }

    #[test]
    fn traducao_dos_erros_do_motor() {
        let spec = GameSpec::new(
            "1.20.1",
            LoaderSpec::Forge {
                version: "47.9.9".into(),
            },
        )
        .unwrap();
        let java = Path::new("java");
        let engine = |kind, chain: &str| {
            RawError::Engine(EngineFailure {
                kind,
                chain: chain.into(),
                missing: Vec::new(),
            })
        };
        assert!(matches!(
            translate(
                engine(FailureKind::LoaderVersionNotFound, "installer not found"),
                &spec,
                java
            ),
            Error::LoaderVersionNotFound { .. }
        ));
        assert!(matches!(
            translate(
                engine(FailureKind::Download, "download: 2 errors"),
                &spec,
                java
            ),
            Error::DownloadFailed { .. }
        ));
        assert!(matches!(
            translate(
                engine(FailureKind::Download, "tcp connect error"),
                &spec,
                java
            ),
            Error::NetworkUnavailable { .. }
        ));
        // Sem conexão, os arquivos que faltaram seguem até a mensagem.
        let offline = translate(
            RawError::Engine(EngineFailure {
                kind: FailureKind::Download,
                chain: "download: 1 errors over 1 entries\ncausa: tcp connect error".into(),
                missing: vec![PathBuf::from("libraries/net/sf/jopt-simple-5.0.4.jar")],
            }),
            &spec,
            java,
        );
        assert_eq!(
            offline.missing_files(),
            [PathBuf::from("libraries/net/sf/jopt-simple-5.0.4.jar")]
        );
        assert!(matches!(offline, Error::NetworkUnavailable { .. }));
        assert!(matches!(
            translate(
                engine(FailureKind::LoaderInstall, "processor failed"),
                &spec,
                java
            ),
            Error::LoaderInstallFailed { .. }
        ));
        assert!(matches!(
            translate(engine(FailureKind::Jvm, "jvm not found"), &spec, java),
            Error::JavaUnusable { .. }
        ));
        assert!(matches!(
            translate(RawError::Cancelled, &spec, java),
            Error::Cancelled
        ));
    }

    /// Uma biblioteca que o motor baixa, sem caminho próprio nem SHA-1.
    fn library(name: &str, size: Option<u32>) -> base::LoadedLibrary {
        base::LoadedLibrary {
            name: name.parse().unwrap(),
            path: None,
            download: Some(base::LibraryDownload {
                url: "https://exemplo.invalid/biblioteca.jar".into(),
                size,
                sha1: None,
            }),
            natives: false,
        }
    }

    /// Um jar inteiro.
    fn whole_jar() -> Vec<u8> {
        use std::io::Write as _;

        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(
            "warden/Classe.class",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(&b"classe ".repeat(500)).unwrap();
        zip.finish().unwrap().into_inner()
    }

    /// A ponte de uma instalação, sem ninguém ouvindo o progresso.
    fn bridge(libraries_dir: &Path) -> Bridge {
        let (sender, _messages) = mpsc::unbounded_channel();
        Bridge {
            sender,
            cancel: CancellationToken::new(),
            cancelled_here: false,
            hierarchy: Vec::new(),
            libraries_dir: libraries_dir.to_path_buf(),
        }
    }

    #[test]
    fn biblioteca_truncada_sem_tamanho_e_apagada_antes_de_instalar() {
        let whole = whole_jar();
        let cut = &whole[..whole.len() / 2];

        // (biblioteca, conteúdo no disco, se deve continuar lá)
        let mut local = library("warden:local:1", None);
        local.download = None;
        let cases = [
            (library("warden:cortada:1", None), cut, false),
            (library("warden:vazia:1", None), &[][..], false),
            (library("warden:inteira:1", None), &whole[..], true),
            // Com tamanho, o motor confere sozinho; sem endereço, não há de onde baixar de novo.
            (library("warden:com-tamanho:1", Some(9)), cut, true),
            (local, cut, true),
            // Só o que o Java abre como zip entra na conferência.
            (library("warden:texto:1@txt", None), b"texto", true),
        ];
        let dir = tempfile::tempdir().unwrap();
        for (library, content, _) in &cases {
            let file = dir.path().join(library.name.file());
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        // Uma que ainda não foi baixada não atrapalha.
        let mut libraries: Vec<_> = cases.iter().map(|(library, ..)| library.clone()).collect();
        libraries.push(library("warden:ausente:1", None));

        bridge(dir.path()).base(base::Event::LoadedLibraries {
            libraries: &libraries,
        });

        for (library, _, kept) in &cases {
            assert_eq!(
                dir.path().join(library.name.file()).is_file(),
                *kept,
                "{}",
                library.name
            );
        }
    }

    /// A biblioteca principal do Forge antigo.
    const LEGACY_FORGE: &str = "net.minecraftforge:forge:1.7.10-10.13.4.1614-1.7.10";

    #[test]
    fn jar_principal_do_forge_antigo_quebrado_ou_ausente_fica_sem_endereco() {
        let whole = whole_jar();
        let cut = &whole[..whole.len() / 2];
        let mut own_path = library(LEGACY_FORGE, None);
        own_path.path = Some("outro/forge.jar".into());
        // (biblioteca, conteúdo no disco, se continua no disco, se continua com endereço)
        let cases = [
            (library(LEGACY_FORGE, None), Some(cut), false, false),
            (library(LEGACY_FORGE, None), None, false, false),
            (library(LEGACY_FORGE, None), Some(&whole[..]), true, true),
            // O Forge novo traz o tamanho, e o motor confere sozinho.
            (library(LEGACY_FORGE, Some(9)), Some(cut), true, true),
            (own_path, Some(cut), true, true),
            // As outras têm de onde baixar (ver `remove_broken_libraries`).
            (library("warden:cortada:1", None), Some(cut), true, true),
            (library("warden:ausente:1", None), None, false, true),
        ];
        for (index, (library, content, on_disk, downloadable)) in cases.into_iter().enumerate() {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join(library.name.file());
            if let Some(content) = content {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(&file, content).unwrap();
            }
            let mut libraries = vec![library];
            bridge(dir.path()).base(base::Event::FilterLibraries {
                libraries: &mut libraries,
            });
            assert_eq!(libraries.len(), 1, "caso {index}");
            assert_eq!(file.is_file(), on_disk, "caso {index}: arquivo");
            assert_eq!(
                libraries[0].download.is_some(),
                downloadable,
                "caso {index}: endereço"
            );
        }
    }

    /// O motor só reinstala o Forge quando a própria instalação devolve `LibraryNotFound` da
    /// biblioteca principal; uma falha de download encerra ali.
    #[test]
    fn motor_da_por_falta_do_jar_do_forge_antigo_quebrado_em_vez_de_baixar() {
        struct Adapter(Bridge);
        impl base::Handler for Adapter {
            fn on_event(&mut self, event: base::Event<'_>) {
                self.0.base(event);
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let version = dir.path().join("versions/forge-teste");
        fs::create_dir_all(&version).unwrap();
        // O endereço recusa a conexão: baixar daqui sempre falha, como no repositório de verdade.
        let metadata = serde_json::json!({
            "id": "forge-teste",
            "mainClass": "warden.Falsa",
            "libraries": [{ "name": LEGACY_FORGE, "url": "http://127.0.0.1:1/" }],
        });
        fs::write(version.join("forge-teste.json"), metadata.to_string()).unwrap();
        fs::write(version.join("forge-teste.jar"), b"").unwrap();
        let libraries = dir.path().join("libraries");
        let jar = libraries.join(library(LEGACY_FORGE, None).name.file());
        fs::create_dir_all(jar.parent().unwrap()).unwrap();
        let whole = whole_jar();
        fs::write(&jar, &whole[..whole.len() / 2]).unwrap();

        let mut installer = base::Installer::new("forge-teste");
        installer
            .set_main_dir(dir.path())
            .set_jvm_policy(base::JvmPolicy::Static(dir.path().join("java-ausente")));
        let error = installer.install(Adapter(bridge(&libraries))).unwrap_err();
        assert!(
            matches!(&error, base::Error::LibraryNotFound { name } if name.as_str() == LEGACY_FORGE),
            "{error:?}"
        );
    }

    #[test]
    fn ficha_cortada_do_loader_e_apagada_para_o_motor_pedir_de_novo() {
        let whole = br#"{"id":"x","libraries":[]}"#;
        let fabric = LoaderSpec::Fabric {
            version: "0.19.5".into(),
        };
        let forge = LoaderSpec::Forge {
            version: "47.4.10".into(),
        };
        let neoforge = LoaderSpec::NeoForge {
            version: "47.1.106".into(),
        };
        let quilt = LoaderSpec::Quilt {
            version: "0.29.0".into(),
        };
        // (loader, nome para o motor, versão no disco, conteúdo, se deve continuar lá)
        let cases = [
            (&fabric, "", "fabric-1.20.1-0.19.5", &whole[..10], false),
            (&fabric, "", "fabric-1.20.1-0.19.5", &[][..], false),
            // O que uma queda de energia deixa: o tamanho certo, com o conteúdo zerado.
            (&fabric, "", "fabric-1.20.1-0.19.5", &[0; 26][..], false),
            (&fabric, "", "fabric-1.20.1-0.19.5", &whole[..], true),
            (&quilt, "", "quilt-1.20.1-0.29.0", &whole[..10], false),
            (
                &forge,
                "1.20.1-47.4.10",
                "forge-1.20.1-47.4.10",
                &whole[..10],
                false,
            ),
            (
                &neoforge,
                "1.20.1-47.1.106",
                "neoforge-1.20.1-47.1.106",
                &whole[..10],
                false,
            ),
            // Só a versão pedida: a do Minecraft o motor confere sozinho, e outra não é deste teste.
            (&fabric, "", "1.20.1", &whole[..10], true),
            (&fabric, "", "fabric-1.20.1-0.19.4", &whole[..10], true),
            (&LoaderSpec::Vanilla, "", "1.20.1", &whole[..10], true),
        ];
        for (index, (loader, loader_name, id, content, kept)) in cases.into_iter().enumerate() {
            let dir = tempfile::tempdir().unwrap();
            let job = Job {
                dirs: EngineDirs::under(dir.path()),
                spec: GameSpec::new("1.20.1", loader.clone()).unwrap(),
                loader_name: loader_name.into(),
                java: "java".into(),
            };
            let file = dir.path().join(format!("versions/{id}/{id}.json"));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, content).unwrap();
            prepare(&job).unwrap();
            assert_eq!(file.is_file(), kept, "caso {index}: {id}");
            // Sem ficha nenhuma, nada a fazer.
            fs::remove_dir_all(file.parent().unwrap()).unwrap();
            prepare(&job).unwrap();
        }
    }

    #[test]
    fn pedido_cancelado_na_fila_nao_instala_quando_a_vez_dele_chega() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("shared");
        let engine = PortableMcEngine::new(EngineDirs::under(&shared), None);
        let spec = GameSpec::new("1.20.1", LoaderSpec::Vanilla).unwrap();
        let java = JavaRuntime {
            java: dir.path().join("java-ausente"),
            launcher: dir.path().join("java-ausente"),
            major: 17,
        };
        let cancel = CancellationToken::new();
        let install_lock = Arc::clone(&engine.install_lock);
        // Outra instalação está com a vez.
        let busy = install_lock.lock().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut install =
                std::pin::pin!(engine.install(&spec, &java, &warden_core::NoProgress, &cancel));
            // A primeira volta cria a thread, que fica na fila.
            tokio::select! {
                biased;
                result = &mut install => panic!("terminou sem ter a vez: {result:?}"),
                () = std::future::ready(()) => {}
            }
            cancel.cancel();
            assert!(matches!(install.await, Err(Error::Cancelled)));
        });
        drop(busy);
        // A thread da fila solta a cópia dela da trava ao terminar; sobram a do motor e a daqui.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while Arc::strong_count(&install_lock) > 2 {
            assert!(
                std::time::Instant::now() < deadline,
                "a thread da fila não terminou"
            );
            std::thread::yield_now();
        }
        assert!(
            !shared.exists(),
            "o pedido cancelado mexeu no armazenamento"
        );
    }

    #[derive(Default)]
    struct CountingResolver {
        calls: std::sync::atomic::AtomicUsize,
    }

    #[async_trait::async_trait]
    impl ForgeArtifactResolver for CountingResolver {
        async fn forge_artifact(
            &self,
            minecraft: &str,
            version: &str,
            _cancel: &CancellationToken,
        ) -> Result<Option<String>> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Some(format!("{minecraft}-{version}-{minecraft}")))
        }
    }

    #[tokio::test]
    async fn forge_instalado_nao_consulta_o_catalogo() {
        let dir = tempfile::tempdir().unwrap();
        let resolver = Arc::new(CountingResolver::default());
        let engine = PortableMcEngine::new(
            EngineDirs::under(dir.path()),
            Some(Arc::clone(&resolver) as Arc<dyn ForgeArtifactResolver>),
        );
        let spec = GameSpec::new(
            "1.7.10",
            LoaderSpec::Forge {
                version: "10.13.4.1614".into(),
            },
        )
        .unwrap();
        let cancel = CancellationToken::new();
        // Não instalado: pergunta ao catálogo.
        assert_eq!(
            engine.loader_name(&spec, &cancel).await.unwrap(),
            "1.7.10-10.13.4.1614-1.7.10"
        );
        assert_eq!(resolver.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Instalado: acha a pasta e não pergunta de novo.
        let id = "forge-1.7.10-10.13.4.1614-1.7.10";
        let version_dir = dir.path().join("versions").join(id);
        fs::create_dir_all(&version_dir).unwrap();
        fs::write(version_dir.join(format!("{id}.json")), "{}").unwrap();
        assert_eq!(
            engine.loader_name(&spec, &cancel).await.unwrap(),
            "1.7.10-10.13.4.1614-1.7.10"
        );
        assert_eq!(resolver.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    /// O que a tela recebe quando a instalação do Forge de teste falha assim.
    fn translated(error: RawError) -> Error {
        let forge = LoaderSpec::Forge {
            version: "47.4.10".into(),
        };
        let spec = GameSpec::new("1.20.1", forge).unwrap();
        translate(error, &spec, Path::new("java"))
    }

    /// Que é o erro comum de disco, no caminho dado, sem lista de arquivos por baixar.
    #[track_caller]
    fn assert_disk(error: &Error, path: &Path) {
        assert_eq!(
            error.code(),
            DomainCode::Core(CoreErrorCode::Io),
            "{error:?}"
        );
        assert_eq!(error.params()["path"], path.display().to_string());
        assert!(error.missing_files().is_empty());
    }

    /// Um erro interno do motor, como ele o monta.
    fn engine_error(
        error: impl std::error::Error + Send + Sync + 'static,
        origin: &str,
    ) -> RawError {
        let error = base::Error::Internal {
            error: Box::new(error),
            origin: origin.into(),
        };
        forge_failure(&forge::Error::from(error))
    }

    #[test]
    fn erro_de_disco_do_motor_vira_erro_de_disco_no_caminho_certo() {
        let file = std::env::temp_dir().join("jogo: teste").join("lib.dll");
        let shown = file.display();
        // Os textos com que o motor diz onde foi.
        for origin in [
            format!("{shown}"),
            format!("create dir: {shown}"),
            format!("extract: lib.dll, from: /x/nativas.jar, to: {shown}"),
            format!("extract: maven/lib.jar, from: {shown}"),
        ] {
            for kind in [
                io::ErrorKind::StorageFull,
                io::ErrorKind::PermissionDenied,
                io::ErrorKind::NotADirectory,
            ] {
                assert_disk(
                    &translated(engine_error(io::Error::from(kind), &origin)),
                    &file,
                );
            }
        }
        let zip = ZipError::Io(io::ErrorKind::PermissionDenied.into());
        assert_disk(&translated(engine_error(zip, &shown.to_string())), &file);
    }

    #[cfg(windows)]
    #[test]
    fn arquivo_em_uso_e_disco_cheio_do_windows_sao_erro_de_disco() {
        let file = std::env::temp_dir().join("lib.dll");
        for code in [32, 33, 39, 112] {
            let error = io::Error::from_raw_os_error(code);
            assert_disk(
                &translated(engine_error(error, &file.display().to_string())),
                &file,
            );
        }
    }

    #[test]
    fn erro_que_nao_e_de_disco_continua_como_era() {
        // O Java que não abre não é um arquivo que o Warden não conseguiu gravar.
        let java = engine_error(
            io::Error::from(io::ErrorKind::PermissionDenied),
            "spawn: /java/bin/java",
        );
        // O motor dá este erro aos arquivos que nem pediu a uma rede calada.
        let network = engine_error(io::Error::new(io::ErrorKind::TimedOut, "timed out"), "x");
        let broken = engine_error(ZipError::FileNotFound, "x");
        assert!(matches!(translated(java), Error::Internal { .. }));
        assert!(matches!(
            translated(network),
            Error::NetworkUnavailable { .. }
        ));
        assert!(matches!(translated(broken), Error::Internal { .. }));
    }

    #[test]
    fn pasta_do_armazenamento_que_nao_pode_ser_criada_e_erro_de_disco() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("shared");
        fs::write(&shared, "um arquivo no lugar da pasta").unwrap();
        let job = Job {
            dirs: EngineDirs::under(&shared),
            spec: GameSpec::new("1.20.1", LoaderSpec::Vanilla).unwrap(),
            loader_name: String::new(),
            java: "java".into(),
        };
        let error = translated(prepare(&job).unwrap_err());
        assert_disk(&error, &job.dirs.placeholder_game_dir);
    }

    /// Um servidor local que responde "biblioteca" a tudo.
    fn serve_library() -> String {
        use std::io::{BufRead as _, Write as _};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let head = BufReader::new(stream.try_clone().unwrap()).lines();
                for line in head.map_while(io::Result::ok) {
                    if line.is_empty() {
                        break;
                    }
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nbiblioteca",
                );
            }
        });
        url
    }

    /// Instala, com o motor de verdade, uma versão com as bibliotecas dadas (nome e endereço).
    fn install_libraries(dir: &Path, libraries: &[(&str, &str)]) -> Error {
        let version = dir.join("versions/teste");
        fs::create_dir_all(&version).unwrap();
        let libraries: Vec<_> = libraries
            .iter()
            .map(|(name, url)| serde_json::json!({ "name": name, "url": url }))
            .collect();
        let metadata = serde_json::json!({
            "id": "teste",
            "mainClass": "warden.Falsa",
            "libraries": libraries,
        });
        fs::write(version.join("teste.json"), metadata.to_string()).unwrap();
        fs::write(version.join("teste.jar"), b"").unwrap();
        let mut installer = base::Installer::new("teste");
        installer
            .set_main_dir(dir)
            .set_jvm_policy(base::JvmPolicy::Static(dir.join("java-ausente")));
        let error = installer.install(()).unwrap_err();
        translated(failure(base_kind(&error), &error))
    }

    #[test]
    fn arquivo_no_lugar_da_pasta_da_biblioteca_e_erro_de_disco() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("libraries")).unwrap();
        fs::write(dir.path().join("libraries/warden"), "um arquivo").unwrap();
        let error = install_libraries(dir.path(), &[("warden:baixada:1", &serve_library())]);
        assert_disk(
            &error,
            &dir.path()
                .join("libraries")
                .join(library("warden:baixada:1", None).name.file()),
        );
    }

    #[test]
    fn lote_com_falha_de_disco_e_de_rede_aponta_o_disco() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir
            .path()
            .join("libraries")
            .join(library("warden:baixada:1", None).name.file());
        // Uma pasta no lugar do arquivo que o motor grava.
        let mut part = file.clone().into_os_string();
        part.push(".part");
        fs::create_dir_all(part).unwrap();
        let error = install_libraries(
            dir.path(),
            &[
                ("warden:recusada:1", "http://127.0.0.1:1/"),
                ("warden:baixada:1", &serve_library()),
            ],
        );
        assert_disk(&error, &file);
    }

    /// Um processor do instalador que terminou com erro, com estas duas saídas.
    fn processor_failed(stdout: &str, stderr: &[u8]) -> Error {
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt as _;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt as _;

        // O código de saída 1.
        let status = std::process::ExitStatus::from_raw(if cfg!(windows) { 1 } else { 1 << 8 });
        translated(forge_failure(&forge::Error::InstallerProcessorFailed {
            name: "net.minecraftforge:installertools:1.4.1:fatjar"
                .parse()
                .unwrap(),
            output: Box::new(Output {
                status,
                stdout: stdout.into(),
                stderr: stderr.into(),
            }),
        }))
    }

    #[test]
    fn processor_sem_internet_e_falta_de_conexao() {
        for stderr in [
            "Exception in thread \"main\" java.net.UnknownHostException: piston-meta.mojang.com\n\
             \tat java.base/sun.nio.ch.NioSocketImpl.connect(NioSocketImpl.java:567)\n",
            "Exception in thread \"main\" java.lang.RuntimeException: falhou\r\n\
             \tat net.minecraftforge.installertools.ConsoleTool.main(ConsoleTool.java:51)\r\n\
             Caused by: java.net.SocketTimeoutException: Read timed out\r\n\
             \t... 12 more\r\n",
        ] {
            let error = processor_failed("Task: DOWNLOAD_MOJMAPS\n", stderr.as_bytes());
            assert!(
                matches!(error, Error::NetworkUnavailable { .. }),
                "{error:?}"
            );
            assert!(error.detail().unwrap().contains("DOWNLOAD_MOJMAPS"));
        }
    }

    #[test]
    fn processor_que_falha_por_outro_motivo_diz_qual_nos_detalhes() {
        // A queda de rede do começo foi superada: não é ela que encerrou o instalador.
        let stderr = b"java.net.ConnectException: Connection timed out\n\
            \tat java.net.Socket.connect(Socket.java:633)\n\
            tentando de novo: mem\xF3ria\n\
            Exception in thread \"main\" java.lang.OutOfMemoryError: Java heap space\n\
            \tat net.minecraftforge.binarypatcher.Patcher.process(Patcher.java:120)\n";
        let error = processor_failed("Patching client.jar\n", stderr);
        assert!(
            matches!(error, Error::LoaderInstallFailed { .. }),
            "{error:?}"
        );
        let detail = error.detail().unwrap();
        for expected in [
            "net.minecraftforge:installertools:1.4.1:fatjar",
            "código de saída: 1",
            "java.lang.OutOfMemoryError: Java heap space",
            "tentando de novo: memória",
            "Patching client.jar",
        ] {
            assert!(detail.contains(expected), "falta {expected:?} em {detail}");
        }
    }

    #[test]
    fn saida_do_processor_vai_cortada_e_sem_a_pasta_do_usuario() {
        let home = ["USERPROFILE", "HOME"]
            .into_iter()
            .find_map(std::env::var_os)
            .unwrap();
        let home = Path::new(&home).display().to_string();
        let mut stdout = "linha antiga\n".repeat(100_000);
        writeln!(stdout, "Output: {home}/shared/client.txt").unwrap();
        let detail = processor_failed(&stdout, b"").detail().unwrap();
        assert!(detail.len() < 5_000, "{} bytes", detail.len());
        assert!(
            detail.contains("Output: <usuário>/shared/client.txt"),
            "{detail}"
        );
        assert!(!detail.contains(&home), "{detail}");
        // O corte cai numa linha inteira.
        let mut old = detail.lines().filter(|line| line.ends_with("antiga"));
        assert!(old.all(|line| line == "linha antiga"), "{detail}");
    }
}
