//! Comandos do domínio `scripts` (ARCHITECTURE §10.2; SPEC T26; C-07): o editor de scripts
//! KubeJS e CraftTweaker dentro de Configs.
//!
//! - `scripts_info`: as ferramentas do pack ("KubeJS 6") e os trechos prontos da versão;
//! - `scripts_ids`: os IDs de itens, blocos, tags e receitas dos jars do pack (cache por hash) e,
//!   com o jogo aberto e o KubeJS 7, os do servidor web do KubeJS;
//! - `scripts_problems`: os erros e avisos do último teste (logs da instância e, com o servidor
//!   local aberto, os da pasta dele) ou, com o jogo aberto e o KubeJS 7, ao vivo;
//! - `scripts_reload_route` e `scripts_reload`: o caminho de "Recarregar no jogo" e a recarga;
//! - `scripts_copy_to_instance`: com o jogo aberto, copia para a instância de teste o script
//!   que acabou de ser salvo no pack, sem apagar uma mudança feita direto na instância; com o
//!   servidor local aberto, também para a pasta dele;
//! - `scripts_open_vscode`: abre a pasta do jogo da instância de teste no VS Code.
//!
//! Os jars vêm do cache de downloads (pelo hash do metafile, sem abrir o jogo), da pasta da
//! instância de teste ou do próprio pack (arquivos locais); o jar do Minecraft, da pasta
//! `shared/versions/` do launcher, quando o jogo já foi instalado por um teste.
//!
//! O token do servidor web do KubeJS 7 é lido e usado só na `warden-scripts`: nenhum comando
//! daqui o devolve, e os erros levam só a rota e o status.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use tauri::State;
use tokio::time::Instant;
use warden_core::{AppPaths, PackId};
use warden_http::ExpectedHash;
use warden_instance::{DownloadCache, InstanceDirs, Manifest};
use warden_jarmeta::{Limits, read_jar_file};
use warden_packwiz::{HashFormat, PackRead, read_pack};
use warden_scripts::detect::{DetectedMod, KubejsScriptType, ScriptEnv, ScriptFile, detect};
use warden_scripts::ids::{IdCache, ScriptIds, ScriptJar, build_ids};
use warden_scripts::problems::{ScriptProblem, ScriptProblems, read_problems};
use warden_scripts::reload::{
    ReloadContext, ReloadOutcome, ReloadRoute, ServerConsole, execute, plan_reload,
};
use warden_scripts::snippets::{Snippet, snippets_for};
use warden_scripts::sync::{InstanceCopy, copy_to_instance};
use warden_scripts::web::{KubejsWeb, read_web_server_config};
use warden_scripts::{vscode, web};

use crate::commands::inventory::pack_root;
use crate::commands::server::ServerPhase;
use crate::error::{AppError, AppErrorCode};
use crate::events::GamePhase;
use crate::operations::OperationKind;
use crate::server_session::{ServerSessions, server_dirs};
use crate::state::AppState;
use crate::test_session::{ConsoleOrigin, TestSessions};

/// Copiar um script salvo no pack para a instância de teste.
pub(crate) const SCRIPTS_COPY: OperationKind = OperationKind::new("scripts.copyToInstance");

/// As ferramentas de scripts do pack e os trechos prontos de cada uma.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScriptsInfo {
    /// KubeJS e CraftTweaker encontrados.
    pub(crate) env: ScriptEnv,
    /// Trechos prontos do KubeJS da versão detectada.
    pub(crate) kubejs_snippets: Vec<Snippet>,
    /// Trechos prontos do CraftTweaker da versão detectada.
    pub(crate) crafttweaker_snippets: Vec<Snippet>,
    /// Se a instância de teste já existe (para "Abrir no VS Code").
    pub(crate) instance_ready: bool,
}

fn domain(error: warden_scripts::Error) -> AppError {
    AppError::from_domain(&error)
}

fn join_error(error: tauri::Error) -> AppError {
    AppError::internal(error.to_string())
}

/// Pasta do jogo da instância de teste.
fn game_dir(paths: &AppPaths, pack_id: PackId) -> PathBuf {
    InstanceDirs::for_pack(paths, pack_id).game_dir
}

/// Um jar do pack para os scripts.
#[derive(Debug, Clone)]
struct PackJarFile {
    /// Nome do item ("KubeJS"), ou do arquivo para os locais.
    name: String,
    /// Nome do arquivo.
    file_name: String,
    /// Onde está.
    path: PathBuf,
    /// SHA-256, quando veio do cache de downloads.
    sha256: Option<String>,
}

/// Os jars de `mods/` do pack que existem neste computador.
fn pack_jars(paths: &AppPaths, root: &Path, pack: &PackRead, pack_id: PackId) -> Vec<PackJarFile> {
    let cache = DownloadCache::open(&paths.downloads_cache_dir()).ok();
    let game = game_dir(paths, pack_id);
    let index_dir = Path::new(&pack.pack.value.index.file)
        .parent()
        .map_or_else(|| root.to_path_buf(), |parent| root.join(parent));
    let mut jars = Vec::new();
    for (path, metafile) in pack.valid_metafiles() {
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        if !is_mods_jar(folder, &metafile.filename) {
            continue;
        }
        let from_cache = HashFormat::parse(&metafile.download.hash_format)
            .ok()
            .and_then(|format| {
                let expected = ExpectedHash::new(format, metafile.download.hash.clone());
                cache.as_ref()?.find(&expected).ok().flatten()
            });
        let found = if let Some(cached) = from_cache {
            Some((cached.path.clone(), Some(cached.hashes.sha256.clone())))
        } else {
            let relative = format!("{folder}/{}", metafile.filename);
            warden_core::resolve_inside(&game, &relative)
                .ok()
                .filter(|path| path.is_file())
                .map(|path| (path, None))
        };
        if let Some((path, sha256)) = found {
            jars.push(PackJarFile {
                name: metafile.name.clone(),
                file_name: metafile.filename.clone(),
                path,
                sha256,
            });
        }
    }
    if let Ok(index) = &pack.index {
        for entry in &index.value.files {
            if entry.metafile {
                continue;
            }
            let (folder, name) = entry.file.rsplit_once('/').unwrap_or(("", &entry.file));
            if !is_mods_jar(folder, name) {
                continue;
            }
            if let Ok(path) = warden_core::resolve_inside(&index_dir, &entry.file)
                && path.is_file()
            {
                jars.push(PackJarFile {
                    name: name.to_owned(),
                    file_name: name.to_owned(),
                    path,
                    sha256: None,
                });
            }
        }
    }
    jars
}

fn is_mods_jar(folder: &str, file_name: &str) -> bool {
    folder.eq_ignore_ascii_case("mods")
        && Path::new(file_name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("jar"))
}

/// O jar do Minecraft instalado pelo launcher, se já existe.
fn minecraft_jar(paths: &AppPaths, pack: &PackRead) -> Option<PathBuf> {
    let version = pack.pack.value.minecraft_version()?;
    if version.is_empty() || version.contains(['/', '\\']) || version.contains("..") {
        return None;
    }
    let path = warden_launcher::EngineDirs::for_app(paths)
        .versions
        .join(version)
        .join(format!("{version}.jar"));
    path.is_file().then_some(path)
}

/// Os nomes dos jars de `mods/` que o pack declara e que ainda não estão neste computador (o
/// pack nunca foi testado): para eles, a ferramenta vem só do nome do arquivo.
fn missing_mod_jars(pack: &PackRead, found: &[PackJarFile]) -> Vec<String> {
    pack.valid_metafiles()
        .filter(|(path, metafile)| {
            let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
            is_mods_jar(folder, &metafile.filename)
                && !found.iter().any(|jar| jar.file_name == metafile.filename)
        })
        .map(|(_, metafile)| metafile.filename.clone())
        .collect()
}

/// As ferramentas do pack. Só os jars com cara de KubeJS ou CraftTweaker são abertos (o nome
/// do item ou do arquivo diz); o resto do pack nem é lido. Os jars que ainda não foram baixados
/// (`missing`) entram só pelo nome do arquivo.
fn detect_tools(jars: &[PackJarFile], missing: &[String]) -> ScriptEnv {
    let mut mods: Vec<DetectedMod> = missing
        .iter()
        .map(|file_name| DetectedMod {
            id: None,
            version: None,
            file_name: file_name.clone(),
        })
        .collect();
    for jar in jars {
        let name = format!("{} {}", jar.name, jar.file_name).to_ascii_lowercase();
        if !name.contains("kubejs") && !name.contains("crafttweaker") {
            continue;
        }
        // Um jar lido entra com o id de cada mod que declara: o `detect` reconhece o KubeJS e
        // o CraftTweaker pelo id e deixa de fora os addons (`kubejs_create`, `probejs`…). Só um
        // jar que não pôde ser lido cai no nome do arquivo.
        match read_jar_file(&jar.path, &Limits::default()) {
            Ok(meta) if !meta.mods.is_empty() => {
                mods.extend(meta.mods.into_iter().map(|module| DetectedMod {
                    id: Some(module.id),
                    version: module.version,
                    file_name: jar.file_name.clone(),
                }));
            }
            _ => mods.push(DetectedMod {
                id: None,
                version: None,
                file_name: jar.file_name.clone(),
            }),
        }
    }
    detect(&mods)
}

/// O pack lido: os jars que estão neste computador e as ferramentas detectadas neles.
struct PackEnv {
    pack: PackRead,
    jars: Vec<PackJarFile>,
    env: ScriptEnv,
}

/// Lê o pack e detecta as ferramentas (bloqueante: rodar fora do laço assíncrono).
fn read_env(paths: &AppPaths, root: &Path, pack_id: PackId) -> Result<PackEnv, AppError> {
    let pack = read_pack(root).map_err(|error| AppError::from_domain(&error))?;
    let jars = pack_jars(paths, root, &pack, pack_id);
    let env = detect_tools(&jars, &missing_mod_jars(&pack, &jars));
    Ok(PackEnv { pack, jars, env })
}

/// O teste deste pack está aberto: com o jogo ou "Só o servidor".
fn test_running(state: &AppState, pack_id: PackId) -> bool {
    state
        .tests
        .current()
        .is_some_and(|game| game.pack_id == pack_id && game.state == GamePhase::Running)
}

/// O teste aberto deste pack é "Só o servidor", sem o jogo.
fn only_server(state: &AppState, pack_id: PackId) -> bool {
    test_running(state, pack_id)
        && !state.tests.has_game()
        && state
            .servers
            .current()
            .is_some_and(|server| server.pack_id == pack_id)
}

/// O jogo do teste deste pack está aberto.
fn game_running(state: &AppState, pack_id: PackId) -> bool {
    test_running(state, pack_id) && !only_server(state, pack_id)
}

/// A pasta do servidor local do "Testar como servidor" deste pack, com ele aberto.
fn open_server_dir(state: &AppState, pack_id: PackId) -> Option<PathBuf> {
    let dir = server_dirs(&state.paths, pack_id).game_dir;
    state.servers.phase_in(pack_id, &dir).map(|_| dir)
}

/// De quanto em quanto tempo a resposta do servidor é procurada no console.
const RESPONSE_POLL: Duration = Duration::from_millis(100);
/// Quanto a primeira linha pode demorar: o KubeJS só responde depois de rodar os scripts.
const RESPONSE_START: Duration = Duration::from_secs(10);
/// Depois da primeira linha, o silêncio que termina a resposta.
const RESPONSE_QUIET: Duration = Duration::from_millis(500);
/// Quanto a resposta é lida depois da primeira linha, mesmo com o servidor ainda escrevendo.
const RESPONSE_LIMIT: Duration = Duration::from_secs(2);

/// O console do servidor local aberto pelo teste: manda o comando pelo stdin e lê a resposta
/// nas linhas do servidor que chegam ao console do teste. O servidor não diz qual linha
/// responde a qual comando: outras, escritas ao mesmo tempo, podem vir junto.
struct TestServerConsole {
    servers: Arc<ServerSessions>,
    tests: Arc<TestSessions>,
    pack_id: PackId,
}

#[async_trait]
impl ServerConsole for TestServerConsole {
    async fn send(&self, command: &str) -> Result<Vec<String>, String> {
        let mut next = self.tests.console_position(self.pack_id);
        self.servers
            .send_command(self.pack_id, command)
            .await
            .map_err(|error| error.code.to_string())?;
        let sent = Instant::now();
        let mut response = Vec::new();
        let mut first = None;
        let mut last = sent;
        loop {
            tokio::time::sleep(RESPONSE_POLL).await;
            let open = self.servers.current().is_some();
            let before = response.len();
            for line in self.tests.console_since(self.pack_id, next) {
                next = line.seq + 1;
                if line.origin == ConsoleOrigin::Server {
                    response.push(line.text);
                }
            }
            if response.len() > before {
                last = Instant::now();
            }
            let done = match first {
                None if response.is_empty() => sent.elapsed() >= RESPONSE_START,
                None => {
                    first = Some(last);
                    false
                }
                Some(first) => {
                    last.elapsed() >= RESPONSE_QUIET || first.elapsed() >= RESPONSE_LIMIT
                }
            };
            if done || !open {
                return Ok(response);
            }
        }
    }
}

/// O console (stdin) do servidor local do teste deste pack, quando ele já aceita comandos.
fn server_console(state: &AppState, pack_id: PackId) -> Option<Arc<dyn ServerConsole>> {
    let dir = server_dirs(&state.paths, pack_id).game_dir;
    if state.servers.phase_in(pack_id, &dir) != Some(ServerPhase::Ready) {
        return None;
    }
    Some(Arc::new(TestServerConsole {
        servers: Arc::clone(&state.servers),
        tests: Arc::clone(&state.tests),
        pack_id,
    }))
}

/// O servidor carrega o script (os de cliente do KubeJS, só o jogo).
fn runs_on_server(path: &str) -> bool {
    ScriptFile::classify(path)
        .is_some_and(|file| file != ScriptFile::Kubejs(KubejsScriptType::Client))
}

/// O log do KubeJS com os scripts de servidor.
const KUBEJS_SERVER_LOG: &str = "logs/kubejs/server.log";

/// Junta os erros do jogo e os do servidor do mesmo teste: um erro que os dois registraram
/// aparece uma vez, e o log dos scripts de servidor é o do servidor (o do jogo é de outro
/// teste).
fn with_server_problems(mut game: ScriptProblems, server: ScriptProblems) -> ScriptProblems {
    let from_server = |file: Option<&str>| file == Some(KUBEJS_SERVER_LOG);
    game.problems
        .retain(|problem| !from_server(problem.log_file.as_deref()));
    game.logs.retain(|log| !from_server(Some(&log.file)));
    let same = |a: &ScriptProblem, b: &ScriptProblem| {
        (a.level, &a.file, a.line, &a.message) == (b.level, &b.file, b.line, &b.message)
    };
    for problem in server.problems {
        if !game.problems.iter().any(|known| same(known, &problem)) {
            game.problems.push(problem);
        }
    }
    for log in server.logs {
        match game.logs.iter_mut().find(|known| known.file == log.file) {
            Some(known) => known.modified_ms = known.modified_ms.max(log.modified_ms),
            None => game.logs.push(log),
        }
    }
    game
}

/// O cliente do servidor web do KubeJS da instância, se ela tem a configuração.
fn kubejs_web(game: &Path) -> Option<KubejsWeb> {
    let config = read_web_server_config(game)?;
    KubejsWeb::new(config, env!("CARGO_PKG_VERSION")).ok()
}

/// KubeJS 7 ou mais novo.
fn has_kubejs_web(env: &ScriptEnv) -> bool {
    env.kubejs
        .as_ref()
        .and_then(|tool| tool.major)
        .is_some_and(|major| major >= 7)
}

/// As ferramentas de scripts do pack e os trechos prontos da versão.
#[tauri::command]
#[specta::specta]
pub(crate) async fn scripts_info(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<ScriptsInfo, AppError> {
    let _lock = state.locks.read(pack_id).await;
    let root = pack_root(&state, pack_id)?;
    let paths = state.paths.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let PackEnv { env, .. } = read_env(&paths, &root, pack_id)?;
        Ok(ScriptsInfo {
            kubejs_snippets: env.kubejs.as_ref().map(snippets_for).unwrap_or_default(),
            crafttweaker_snippets: env
                .crafttweaker
                .as_ref()
                .map(snippets_for)
                .unwrap_or_default(),
            instance_ready: game_dir(&paths, pack_id).is_dir(),
            env,
        })
    })
    .await
    .map_err(join_error)?
}

/// Os IDs para o autocompletar. Com o jogo aberto e o KubeJS 7, acrescenta os do jogo.
#[tauri::command]
#[specta::specta]
pub(crate) async fn scripts_ids(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<ScriptIds, AppError> {
    ids_impl(&state, pack_id).await
}

pub(crate) async fn ids_impl(state: &AppState, pack_id: PackId) -> Result<ScriptIds, AppError> {
    let lock = state.locks.read(pack_id).await;
    let root = pack_root(state, pack_id)?;
    let paths = state.paths.clone();
    let (mut ids, env) = tauri::async_runtime::spawn_blocking(move || {
        let PackEnv {
            pack,
            jars: pack_jars,
            env,
        } = read_env(&paths, &root, pack_id)?;
        let mut jars = Vec::new();
        if let Some(path) = minecraft_jar(&paths, &pack) {
            jars.push(ScriptJar {
                source: "Minecraft".to_owned(),
                path,
                sha256: None,
            });
        }
        jars.extend(pack_jars.into_iter().map(|jar| ScriptJar {
            source: jar.name,
            path: jar.path,
            sha256: jar.sha256,
        }));
        let cache = IdCache::in_cache_dir(&paths.cache_dir());
        let build = build_ids(&jars, Some(&cache), &Limits::default());
        tracing::debug!(
            jars = build.stats.jars,
            do_cache = build.stats.cache_hits,
            abertos = build.stats.jars_opened,
            hashes = build.stats.hashes_computed,
            "IDs dos scripts"
        );
        Ok::<_, AppError>((build.ids, env))
    })
    .await
    .map_err(join_error)??;
    drop(lock);
    if has_kubejs_web(&env)
        && game_running(state, pack_id)
        && let Some(web) = kubejs_web(&game_dir(&state.paths, pack_id))
    {
        match web.ids().await {
            Ok(group) => ids.groups.push(group),
            Err(error) => tracing::debug!(%error, "IDs do jogo aberto indisponíveis"),
        }
    }
    Ok(ids)
}

/// Os erros e avisos dos scripts: ao vivo com o KubeJS 7 e o jogo aberto; senão, dos logs do
/// último teste.
#[tauri::command]
#[specta::specta]
pub(crate) async fn scripts_problems(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<ScriptProblems, AppError> {
    problems_impl(&state, pack_id).await
}

pub(crate) async fn problems_impl(
    state: &AppState,
    pack_id: PackId,
) -> Result<ScriptProblems, AppError> {
    let root = pack_root(state, pack_id)?;
    let paths = state.paths.clone();
    let server_dir = open_server_dir(state, pack_id);
    let without_game = only_server(state, pack_id);
    let (env, mut from_logs, server) = tauri::async_runtime::spawn_blocking(move || {
        let PackEnv { env, .. } = read_env(&paths, &root, pack_id)?;
        let server = server_dir.as_deref().map(read_problems);
        // Em "Só o servidor", os logs da instância são de um teste mais antigo.
        let from_logs = if without_game && server.is_some() {
            ScriptProblems::default()
        } else {
            read_problems(&game_dir(&paths, pack_id))
        };
        Ok::<_, AppError>((env, from_logs, server))
    })
    .await
    .map_err(join_error)??;
    if has_kubejs_web(&env)
        && game_running(state, pack_id)
        && let Some(web) = kubejs_web(&game_dir(&state.paths, pack_id))
    {
        match web.problems().await {
            Ok(live) => {
                // Os do KubeJS vêm ao vivo; os do CraftTweaker continuam do log.
                let mut problems = live;
                problems.extend(from_logs.problems.into_iter().filter(|problem| {
                    problem
                        .log_file
                        .as_deref()
                        .is_some_and(|file| !file.starts_with("logs/kubejs/"))
                }));
                from_logs.problems = problems;
                from_logs.live = true;
            }
            Err(error) => tracing::debug!(%error, "erros ao vivo indisponíveis; lendo os logs"),
        }
    }
    Ok(match server {
        Some(server) => with_server_problems(from_logs, server),
        None => from_logs,
    })
}

/// O caminho de recarga do script e o contexto usado.
async fn route_for(
    state: &AppState,
    pack_id: PackId,
    path: String,
) -> Result<(ReloadRoute, Option<Arc<dyn ServerConsole>>), AppError> {
    let root = pack_root(state, pack_id)?;
    let paths = state.paths.clone();
    let console = server_console(state, pack_id);
    let has_console = console.is_some();
    let running = game_running(state, pack_id);
    let route = tauri::async_runtime::spawn_blocking(move || {
        let PackEnv { env, .. } = read_env(&paths, &root, pack_id)?;
        let game = game_dir(&paths, pack_id);
        let context = ReloadContext {
            game_running: running,
            server_console: has_console,
            web_server: game.join(web::WEB_SERVER_FILE).is_file()
                && read_web_server_config(&game).is_some(),
        };
        Ok::<_, AppError>(plan_reload(&env, &path, context))
    })
    .await
    .map_err(join_error)??;
    Ok((route, console))
}

/// Como "Recarregar no jogo" funcionaria agora para o script `path` (relativo ao pack).
#[tauri::command]
#[specta::specta]
pub(crate) async fn scripts_reload_route(
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
) -> Result<ReloadRoute, AppError> {
    Ok(route_for(&state, pack_id, path).await?.0)
}

/// "Recarregar no jogo": pelo servidor web do KubeJS 7 ou pelo console do servidor local; nos
/// outros casos devolve o caminho (o comando para copiar) sem fazer nada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn scripts_reload(
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
) -> Result<ReloadOutcome, AppError> {
    reload_impl(&state, pack_id, path).await
}

pub(crate) async fn reload_impl(
    state: &AppState,
    pack_id: PackId,
    path: String,
) -> Result<ReloadOutcome, AppError> {
    let (route, console) = route_for(state, pack_id, path).await?;
    if matches!(route, ReloadRoute::ServerConsole { .. }) && game_running(state, pack_id) {
        instance_scripts_to_server(state, pack_id).await?;
    }
    let web = match &route {
        ReloadRoute::WebServer { .. } => kubejs_web(&game_dir(&state.paths, pack_id)),
        _ => None,
    };
    execute(route, web.as_ref(), console.as_deref())
        .await
        .map_err(domain)
}

/// As pastas com os scripts que o servidor carrega.
const SERVER_SCRIPT_FOLDERS: [&str; 3] =
    ["kubejs/server_scripts", "kubejs/startup_scripts", "scripts"];

/// Os scripts da pasta do jogo que o servidor carrega, relativos a ela (com `/`).
fn server_scripts(game: &Path) -> Result<BTreeSet<String>, AppError> {
    let mut found = BTreeSet::new();
    let mut folders: Vec<String> = SERVER_SCRIPT_FOLDERS.map(ToOwned::to_owned).into();
    while let Some(folder) = folders.pop() {
        // Uma leitura que falha não pode passar por pasta vazia: quem chama apaga pela diferença.
        let failed = |error: std::io::Error| script_io("ler", &folder, &error);
        let entries = match std::fs::read_dir(game.join(&folder)) {
            Ok(entries) => entries,
            // O pack não tem scripts desse tipo.
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(failed(error)),
        };
        for entry in entries {
            let entry = entry.map_err(failed)?;
            let kind = entry.file_type().map_err(failed)?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let path = format!("{folder}/{name}");
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && runs_on_server(&path) {
                found.insert(path);
            }
        }
    }
    Ok(found)
}

/// Falha de disco num script, só com o caminho relativo.
fn script_io(action: &str, relative: &str, error: &std::io::Error) -> AppError {
    AppError::internal(format!("{action} {relative}: {error}"))
}

/// Apaga o script `relative` da pasta do servidor. Já apagado não é erro.
fn remove_server_script(server: &Path, relative: &str) -> Result<(), AppError> {
    match warden_core::remove_file_with_retry(&server.join(relative)) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(script_io("apagar", relative, &error))
        }
        _ => Ok(()),
    }
}

/// Deixa na pasta do servidor os scripts como estão na instância do jogo: copia os dela e apaga
/// os que ela não tem (senão, um script renomeado rodaria duas vezes). Fica o que o pack põe só
/// no servidor (item com lado "Só servidor").
fn mirror_server_scripts(client: &InstanceDirs, server: &InstanceDirs) -> Result<(), AppError> {
    let manifest = |dirs: &InstanceDirs| {
        Manifest::load(&dirs.state_dir).map_err(|error| AppError::from_domain(&error))
    };
    let (in_client, in_server) = (manifest(client)?, manifest(server)?);
    let server_only =
        |path: &str| in_server.files.contains_key(path) && !in_client.files.contains_key(path);
    let wanted = server_scripts(&client.game_dir)?;
    // Apaga antes de copiar: no Windows, `a.js` e `A.js` são o mesmo arquivo.
    for path in server_scripts(&server.game_dir)?.difference(&wanted) {
        if !server_only(path) {
            remove_server_script(&server.game_dir, path)?;
        }
    }
    for path in &wanted {
        copy_to_instance(&client.game_dir, &server.game_dir, path, "", true).map_err(domain)?;
    }
    Ok(())
}

/// Apaga da pasta do servidor os scripts que não vieram do pack: os que só existiam na instância
/// e uma recarga levou para lá (`mirror_server_scripts`). Roda no começo do teste com servidor,
/// antes da cópia do pack: ela só tira o que está no manifesto, e devolve um script do pack que
/// saia aqui.
pub(crate) fn remove_leftover_server_scripts(server: &InstanceDirs) -> Result<(), AppError> {
    let manifest =
        Manifest::load(&server.state_dir).map_err(|error| AppError::from_domain(&error))?;
    for path in server_scripts(&server.game_dir)? {
        if !manifest.files.contains_key(&path) {
            remove_server_script(&server.game_dir, &path)?;
        }
    }
    Ok(())
}

/// Leva ao servidor local os scripts como estão na instância do jogo aberto: salvar com o jogo
/// aberto também grava direto nela (SPEC T26), o servidor lê os scripts da pasta dele e o
/// comando recarrega todos, não só o arquivo aberto.
async fn instance_scripts_to_server(state: &AppState, pack_id: PackId) -> Result<(), AppError> {
    if open_server_dir(state, pack_id).is_none() {
        return Ok(());
    }
    let client = InstanceDirs::for_pack(&state.paths, pack_id);
    let server = server_dirs(&state.paths, pack_id);
    tauri::async_runtime::spawn_blocking(move || mirror_server_scripts(&client, &server))
        .await
        .map_err(join_error)?
}

/// Depois de salvar o script `path` no pack com o jogo aberto, copia o texto para a instância
/// de teste (SPEC T26: "salvar grava na instância de teste"). `previous_hash` é o `hash` do
/// arquivo do pack antes de salvar: a instância só é substituída se ainda tinha esse texto, se
/// não tinha o arquivo ou com `overwrite` (a pessoa escolheu substituir). Uma mudança feita
/// direto na instância volta como [`InstanceCopy::InstanceChanged`], sem nada gravado.
///
/// Com o servidor local aberto, o texto vai também para a pasta dele, onde ninguém edita e o
/// arquivo sempre pode ser substituído (menos os scripts de cliente, que o servidor não carrega). Em
/// "Só o servidor", vai só para ela: a instância do jogo não faz parte do teste, e o próximo
/// teste com o jogo a atualiza. [`InstanceCopy::NoInstance`] diz que nada do teste recebe o
/// script.
#[tauri::command]
#[specta::specta]
pub(crate) async fn scripts_copy_to_instance(
    state: State<'_, AppState>,
    pack_id: PackId,
    path: String,
    previous_hash: String,
    overwrite: bool,
) -> Result<InstanceCopy, AppError> {
    copy_impl(&state, pack_id, path, previous_hash, overwrite).await
}

pub(crate) async fn copy_impl(
    state: &AppState,
    pack_id: PackId,
    path: String,
    previous_hash: String,
    overwrite: bool,
) -> Result<InstanceCopy, AppError> {
    let handle = state.operations.start(SCRIPTS_COPY, Some(pack_id), false);
    let result = async {
        let _lock = state.locks.write_for(pack_id, &handle).await;
        let root = pack_root(state, pack_id)?;
        let game = game_dir(&state.paths, pack_id);
        let server = open_server_dir(state, pack_id).filter(|_| runs_on_server(&path));
        let without_game = only_server(state, pack_id);
        tauri::async_runtime::spawn_blocking(move || {
            let in_game = if without_game {
                InstanceCopy::NoInstance
            } else {
                copy_to_instance(&root, &game, &path, &previous_hash, overwrite).map_err(domain)?
            };
            let Some(server) = server.filter(|_| in_game != InstanceCopy::InstanceChanged) else {
                return Ok(in_game);
            };
            let in_server =
                copy_to_instance(&root, &server, &path, &previous_hash, true).map_err(domain)?;
            Ok(if in_game == InstanceCopy::Copied {
                in_game
            } else {
                in_server
            })
        })
        .await
        .map_err(join_error)?
    }
    .await;
    handle.finish(result)
}

/// Abre a pasta do jogo da instância de teste no VS Code.
/// Erros: `app.TEST_INSTANCE_MISSING`, `scripts.VS_CODE_NOT_FOUND`, `scripts.VS_CODE_FAILED`.
#[tauri::command]
#[specta::specta]
pub(crate) fn scripts_open_vscode(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<(), AppError> {
    state
        .packs
        .get(pack_id)
        .map_err(|error| AppError::from_domain(&error))?;
    let game = game_dir(&state.paths, pack_id);
    if !game.is_dir() {
        return Err(AppError::new(AppErrorCode::TestInstanceMissing));
    }
    let path_var = std::env::var_os("PATH");
    let code = vscode::find_vscode(path_var.as_deref(), &vscode::default_locations())
        .ok_or_else(|| domain(warden_scripts::Error::VsCodeNotFound))?;
    vscode::open_folder(&code, &game).map_err(domain)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::io::{Cursor, Write};

    use warden_scripts::detect::ScriptTool;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::state::tests::test_state;

    fn jar_bytes(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(text.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn kubejs_jar(version: &str) -> Vec<u8> {
        jar_bytes(&[(
            "META-INF/mods.toml",
            &format!(
                "modLoader=\"javafml\"\nloaderVersion=\"[47,)\"\nlicense=\"LGPL\"\n[[mods]]\nmodId=\"kubejs\"\nversion=\"{version}\"\ndisplayName=\"KubeJS\"\n"
            ),
        )])
    }

    /// Um pack Forge 1.20.1 com o KubeJS local em `mods/` e um mod de conteúdo.
    fn pack_with_local_jars(dir: &Path, kubejs_version: &str) -> (AppState, PackId, PathBuf) {
        let state = test_state(dir);
        let root = dir.join("pack");
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(
            root.join("pack.toml"),
            "name = \"Vale\"\npack-format = \"packwiz:1.1.0\"\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"\"\n[versions]\nminecraft = \"1.20.1\"\nforge = \"47.3.0\"\n",
        )
        .unwrap();
        fs::write(
            root.join("mods/kubejs-forge-2001.6.5-build.26.jar"),
            kubejs_jar(kubejs_version),
        )
        .unwrap();
        fs::write(
            root.join("mods/conteudo.jar"),
            jar_bytes(&[
                ("data/forge/tags/items/ingots/zinc.json", "{}"),
                ("assets/conteudo/models/item/engrenagem.json", "{}"),
            ]),
        )
        .unwrap();
        fs::write(
            root.join("index.toml"),
            "hash-format = \"sha256\"\n\n[[files]]\nfile = \"mods/kubejs-forge-2001.6.5-build.26.jar\"\nhash = \"\"\n\n[[files]]\nfile = \"mods/conteudo.jar\"\nhash = \"\"\n",
        )
        .unwrap();
        let record = warden_project::registry::PackRecord {
            id: PackId::new(),
            name: "Vale".into(),
            path: root.clone(),
            last_test: None,
            extra: BTreeMap::new(),
        };
        let id = record.id;
        state.packs.insert(record).unwrap();
        (state, id, root)
    }

    /// CA-T26-01 (domínio): KubeJS 6 num pack Forge 1.20.1, trechos da versão e o
    /// `minecraft:copper_ingot` vindo do jar do Minecraft instalado.
    #[test]
    fn detecta_o_kubejs_6_e_monta_os_ids_dos_jars() {
        let dir = tempfile::tempdir().unwrap();
        let (state, id, root) = pack_with_local_jars(dir.path(), "2001.6.5-build.26");
        let versions = warden_launcher::EngineDirs::for_app(&state.paths)
            .versions
            .join("1.20.1");
        fs::create_dir_all(&versions).unwrap();
        fs::write(
            versions.join("1.20.1.jar"),
            jar_bytes(&[
                ("assets/minecraft/models/item/copper_ingot.json", "{}"),
                ("assets/minecraft/models/item/copper_block.json", "{}"),
                ("assets/minecraft/blockstates/copper_ore.json", "{}"),
            ]),
        )
        .unwrap();

        let PackEnv { pack, jars, env } = read_env(&state.paths, &root, id).unwrap();
        let kubejs = env.kubejs.clone().unwrap();
        assert_eq!(kubejs.tool, ScriptTool::Kubejs);
        assert_eq!(kubejs.major, Some(6));
        assert!(env.crafttweaker.is_none());
        let snippets = snippets_for(&kubejs);
        assert!(snippets.iter().any(|s| s.body.starts_with("ServerEvents.recipes")));

        assert_eq!(jars.len(), 2);
        let mut script_jars = vec![ScriptJar {
            source: "Minecraft".into(),
            path: minecraft_jar(&state.paths, &pack).unwrap(),
            sha256: None,
        }];
        script_jars.extend(jars.into_iter().map(|jar| ScriptJar {
            source: jar.name,
            path: jar.path,
            sha256: jar.sha256,
        }));
        let cache = IdCache::in_cache_dir(&state.paths.cache_dir());
        let build = build_ids(&script_jars, Some(&cache), &Limits::default());
        let all: Vec<&str> = build
            .ids
            .groups
            .iter()
            .flat_map(|g| g.items.iter().map(String::as_str))
            .collect();
        let copper: Vec<&str> = all
            .iter()
            .copied()
            .filter(|id| id.starts_with("minecraft:copper_"))
            .collect();
        assert_eq!(copper, ["minecraft:copper_block", "minecraft:copper_ingot"]);
        assert!(all.contains(&"conteudo:engrenagem"));
        // Segunda vez: tudo do cache.
        let again = build_ids(&script_jars, Some(&cache), &Limits::default());
        assert_eq!(again.stats.jars_opened, 0);
    }

    #[test]
    fn rota_sem_jogo_e_com_o_jogo_aberto() {
        let dir = tempfile::tempdir().unwrap();
        let (state, id, _) = pack_with_local_jars(dir.path(), "2001.6.5-build.26");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (route, console) = runtime
            .block_on(route_for(&state, id, "kubejs/server_scripts/receitas.js".into()))
            .unwrap();
        assert_eq!(route, ReloadRoute::NoGame);
        assert!(console.is_none());
        let (route, _) = runtime
            .block_on(route_for(&state, id, "config/a.toml".into()))
            .unwrap();
        assert_eq!(route, ReloadRoute::NotAScript);
    }

    #[test]
    fn versao_do_kubejs_pelo_nome_do_arquivo_quando_o_descritor_nao_diz() {
        let dir = tempfile::tempdir().unwrap();
        let (state, id, root) = pack_with_local_jars(dir.path(), "${file.jarVersion}");
        let PackEnv { env, .. } = read_env(&state.paths, &root, id).unwrap();
        assert_eq!(env.kubejs.unwrap().major, Some(6));
    }

    fn addon_jar(mod_id: &str, version: &str) -> Vec<u8> {
        jar_bytes(&[(
            "META-INF/mods.toml",
            &format!(
                "modLoader=\"javafml\"\nloaderVersion=\"[47,)\"\nlicense=\"LGPL\"\n[[mods]]\nmodId=\"{mod_id}\"\nversion=\"{version}\"\n[[dependencies.{mod_id}]]\nmodId=\"kubejs\"\nmandatory=true\nversionRange=\"[2001.6,)\"\nordering=\"AFTER\"\nside=\"BOTH\"\n"
            ),
        )])
    }

    /// Defeito da 1ª revisão: KubeJS 6 com o KubeJS Create (e outros addons comuns) aparecia
    /// como "KubeJS 2", porque o packwiz lista `kubejs-create` antes de `kubejs`. O pack real,
    /// nas duas ordens do `index.toml`.
    #[test]
    fn kubejs_6_com_addons_nas_duas_ordens() {
        let addons = [
            (
                "kubejs-create-forge-2001.2.5-build.2.jar",
                "kubejs_create",
                "2001.2.5-build.2",
            ),
            (
                "kubejs-thermal-forge-2001.1.10-build.3.jar",
                "kubejs_thermal",
                "2001.1.10-build.3",
            ),
            ("probejs-6.0.1-forge.jar", "probejs", "6.0.1"),
            (
                "kubejsadditions-forge-4.3.3.jar",
                "kubejsadditions",
                "4.3.3",
            ),
        ];
        for reverse in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let (state, id, root) = pack_with_local_jars(dir.path(), "2001.6.5-build.26");
            let mut files = vec!["mods/kubejs-forge-2001.6.5-build.26.jar".to_owned()];
            for (file, mod_id, version) in addons {
                fs::write(root.join("mods").join(file), addon_jar(mod_id, version)).unwrap();
                files.push(format!("mods/{file}"));
            }
            files.sort();
            if reverse {
                files.reverse();
            }
            let mut index = String::new();
            for file in &files {
                index.push_str("\n[[files]]\nfile = \"");
                index.push_str(file);
                index.push_str("\"\nhash = \"\"\n");
            }
            fs::write(
                root.join("index.toml"),
                format!("hash-format = \"sha256\"\n{index}"),
            )
            .unwrap();
            let PackEnv { jars, env, .. } = read_env(&state.paths, &root, id).unwrap();
            assert_eq!(jars.len(), 5);
            let kubejs = env.kubejs.unwrap();
            assert_eq!(kubejs.major, Some(6), "ordem invertida: {reverse}");
            assert_eq!(kubejs.version.as_deref(), Some("2001.6.5-build.26"));
            assert!(env.crafttweaker.is_none());
        }
    }

    /// Pack que nunca foi testado: os jars ainda não estão neste computador, e o KubeJS vem do
    /// nome do arquivo no metafile (o do KubeJS Create não conta).
    #[test]
    fn kubejs_pelo_metafile_sem_o_jar_baixado() {
        let dir = tempfile::tempdir().unwrap();
        let (state, id, root) = pack_with_local_jars(dir.path(), "2001.6.5-build.26");
        fs::remove_file(root.join("mods/kubejs-forge-2001.6.5-build.26.jar")).unwrap();
        let mut index = String::from("hash-format = \"sha256\"\n");
        for (slug, file) in [
            ("kubejs-create", "kubejs-create-forge-2001.2.5-build.2.jar"),
            ("kubejs", "kubejs-forge-2001.6.5-build.26.jar"),
        ] {
            fs::write(
                root.join(format!("mods/{slug}.pw.toml")),
                format!(
                    "name = \"{slug}\"\nfilename = \"{file}\"\nside = \"both\"\n\n[download]\nurl = \"https://cdn.modrinth.com/{file}\"\nhash-format = \"sha256\"\nhash = \"{}\"\n",
                    "0".repeat(64)
                ),
            )
            .unwrap();
            index.push_str("\n[[files]]\nfile = \"mods/");
            index.push_str(slug);
            index.push_str(".pw.toml\"\nhash = \"\"\nmetafile = true\n");
        }
        fs::write(root.join("index.toml"), index).unwrap();
        let PackEnv { jars, env, .. } = read_env(&state.paths, &root, id).unwrap();
        assert!(jars.is_empty());
        let kubejs = env.kubejs.unwrap();
        assert_eq!(kubejs.major, Some(6));
        assert_eq!(kubejs.version.as_deref(), Some("2001.6.5-build.26"));
        assert!(env.crafttweaker.is_none());
    }

    #[test]
    fn vscode_sem_instancia() {
        let dir = tempfile::tempdir().unwrap();
        let (state, id, _) = pack_with_local_jars(dir.path(), "2001.6.5-build.26");
        assert!(!game_dir(&state.paths, id).is_dir());
        let missing = PackId::new();
        assert!(state.packs.get(missing).is_err());
    }

    /// Um manifesto com os caminhos dados.
    fn write_manifest(dirs: &InstanceDirs, paths: &[&str]) {
        let mut manifest = Manifest::default();
        for path in paths {
            manifest.files.insert(
                (*path).to_owned(),
                warden_instance::ManifestEntry {
                    sha256: String::new(),
                    size: 0,
                    modified_ns: 0,
                    index_path: (*path).to_owned(),
                    index_hash: String::new(),
                    expected: String::new(),
                    origin: warden_instance::EntryOrigin::Pack,
                    pack_source: None,
                },
            );
        }
        manifest.save_if_changed(&dirs.state_dir).unwrap();
    }

    #[test]
    fn o_espelho_dos_scripts_guarda_o_que_o_pack_poe_so_no_servidor() {
        let dir = tempfile::tempdir().unwrap();
        let [client, server] = ["minecraft", "server"].map(|name| InstanceDirs {
            game_dir: dir.path().join(name),
            state_dir: dir.path().join("state").join(name),
        });
        let [both, only_server, leftover, new] = [
            "kubejs/server_scripts/dos-dois.js",
            "kubejs/server_scripts/so-servidor.js",
            "kubejs/startup_scripts/sub/sobra.js",
            "scripts/novo.zs",
        ];
        for (dirs, path) in [
            (&client, new),
            (&server, both),
            (&server, only_server),
            (&server, leftover),
        ] {
            let file = dirs.game_dir.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, path).unwrap();
        }
        write_manifest(&client, &[both]);
        write_manifest(&server, &[both, only_server]);

        mirror_server_scripts(&client, &server).unwrap();
        let left: Vec<String> = server_scripts(&server.game_dir).unwrap().into_iter().collect();
        assert_eq!(left, [only_server, new]);
    }
}
