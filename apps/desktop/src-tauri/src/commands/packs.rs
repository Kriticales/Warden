//! Contrato IPC para Meus packs, criação e importação.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt as _;
use tauri_plugin_opener::OpenerExt as _;
use warden_catalog::{MinecraftVersionKind, Refresh};
use warden_core::{CancellationToken, PackId};
use warden_java::{JavaChoiceRequest, LoaderKind, PackJavaInput};
use warden_packwiz_cli::Packwiz;
use warden_project::ProjectErrorCode;
use warden_project::create::{CreatePack, CreatedPack};
use warden_project::hygiene::{HygieneFinding, system_trash};
use warden_project::open::{ImportPreview, ImportedPack};
use warden_project::registry::{ListRecovery, PackRow, Registry};

use crate::commands::java::JavaPackSource;
use crate::error::AppError;
use crate::state::AppState;
use crate::test_profiles::java_choices;

/// Em build de debug, o E2E troca o diálogo nativo de pasta (que o `WebDriver` não alcança) pelo
/// caminho escrito no arquivo apontado por esta variável (lido a cada escolha; arquivo vazio =
/// o usuário desistiu).
#[cfg(debug_assertions)]
const E2E_PICK_FOLDER_ENV: &str = "WARDEN_E2E_PICK_FOLDER";

fn domain(error: warden_project::Error) -> AppError {
    AppError::from_domain(&error)
}

fn packwiz(state: &AppState) -> Result<Packwiz, AppError> {
    let binary = Packwiz::locate_binary().map_err(|e| AppError::from_domain(&e))?;
    Ok(Packwiz::new(
        binary,
        state.paths.packwiz_cache_dir(),
        state.paths.packwiz_config_file(),
    ))
}

fn registered_path(state: &AppState, id: PackId) -> Result<PathBuf, AppError> {
    state
        .packs
        .get(id)
        .map(|record| record.path)
        .map_err(domain)
}

/// Lista de packs registrados, inclusive pastas perdidas e manifestos inválidos (montada fora
/// da thread da interface).
#[tauri::command]
#[specta::specta]
pub(crate) async fn packs_list(app: AppHandle) -> Vec<PackRow> {
    // Um comando síncrono do Tauri roda na thread da interface, e montar 50 linhas lê o
    // `pack.toml` e o git de cada pack (A-04; SPEC §8). Recebe o `AppHandle`, e não o `State`,
    // para manter o contrato: só um comando assíncrono que não empresta argumentos pode
    // devolver a lista sem `Result`.
    let packs = Arc::clone(&app.state::<AppState>().packs);
    tauri::async_runtime::spawn_blocking(move || packs.list())
        .await
        .unwrap_or_else(|error| {
            tracing::error!(%error, "a lista de packs não foi montada");
            Vec::new()
        })
}

/// O que aconteceu com o arquivo da lista ao abrir o app (`null`: lido por inteiro), para o aviso
/// de Meus packs.
#[tauri::command]
#[specta::specta]
pub(crate) fn packs_list_recovery(state: State<'_, AppState>) -> Option<ListRecovery> {
    state.packs.recovery().cloned()
}

/// Dados de um pack da lista (só a linha dele, fora da thread da interface).
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_get(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<PackRow, AppError> {
    let packs = Arc::clone(&state.packs);
    tauri::async_runtime::spawn_blocking(move || packs.row(pack_id))
        .await
        .map_err(|error| AppError::internal(error.to_string()))?
        .map_err(|_| AppError::new(ProjectErrorCode::PackNotFound))
}

/// O que o assistente Criar pack mostra antes de o usuário digitar (SPEC T03, etapa 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreateDefaults {
    /// Autor padrão: o nome do jogador configurado.
    pub(crate) author: String,
    /// Pasta onde os packs novos são criados.
    pub(crate) packs_dir: PathBuf,
}

/// Autor e pasta padrão do assistente Criar pack.
#[tauri::command]
#[specta::specta]
pub(crate) fn pack_create_defaults(state: State<'_, AppState>) -> CreateDefaults {
    create_defaults(&state)
}

pub(crate) fn create_defaults(state: &AppState) -> CreateDefaults {
    let settings = state.settings.get();
    CreateDefaults {
        author: settings.player_name.clone(),
        packs_dir: settings
            .packs_dir
            .clone()
            .unwrap_or_else(|| state.paths.default_packs_dir().to_path_buf()),
    }
}

/// Etapa "Nome e pasta": confere o nome e devolve a pasta final, recusando pasta com arquivos
/// ou de um pack que já está na lista, antes de qualquer escrita (CA-T03-04). `destination`
/// vazio = `<pasta dos packs>/<nome>`.
#[tauri::command]
#[specta::specta]
pub(crate) fn pack_create_check(
    state: State<'_, AppState>,
    name: String,
    destination: Option<PathBuf>,
) -> Result<PathBuf, AppError> {
    new_pack_destination(&state, &name, destination.as_deref())
}

/// A pasta final de um pack novo (criado ou importado): `destination`, ou
/// `<pasta dos packs>/<nome>`. Recusa a de um pack que já está na lista.
pub(crate) fn new_pack_destination(
    state: &AppState,
    name: &str,
    destination: Option<&Path>,
) -> Result<PathBuf, AppError> {
    let packs_dir = create_defaults(state).packs_dir;
    let path = warden_project::create::resolve_destination(name, destination, &packs_dir)
        .map_err(domain)?;
    state.packs.ensure_path_free(&path).map_err(domain)?;
    Ok(path)
}

/// Cria um pack vazio com versões confirmadas pelo catálogo e ponto inicial no histórico.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_create(
    state: State<'_, AppState>,
    mut request: CreatePack,
) -> Result<CreatedPack, AppError> {
    let settings = state.settings.get();
    if request.author.trim().is_empty() {
        request.author = settings.player_name.clone();
    }
    let default_dir = settings
        .packs_dir
        .as_deref()
        .unwrap_or(state.paths.default_packs_dir());
    let path = warden_project::create::validate(&request, default_dir).map_err(domain)?;
    state.packs.ensure_path_free(&path).map_err(domain)?;
    let minecraft = state
        .catalog
        .minecraft_versions(Refresh::IfStale, None)
        .await
        .map_err(|e| AppError::from_domain(&e))?;
    if !minecraft
        .versions
        .iter()
        .any(|v| v.id == request.minecraft && v.kind == MinecraftVersionKind::Release)
    {
        return Err(AppError::new(ProjectErrorCode::InvalidInput).with_param("field", "minecraft"));
    }
    if let (Some(loader), Some(version)) = (request.loader, request.loader_version.as_deref()) {
        let listed = state
            .catalog
            .loader_versions(loader, &request.minecraft, Refresh::IfStale, None)
            .await
            .map_err(|e| AppError::from_domain(&e))?;
        if listed.get(version).is_none() {
            return Err(AppError::new(ProjectErrorCode::InvalidLoaderVersion)
                .with_param("version", version));
        }
    }
    let cli = packwiz(&state)?;
    write_new_pack(&state, &request, default_dir, &cli).await
}

/// A gravação do pack novo, depois das consultas ao catálogo. Fechar o Warden espera por ela
/// (ADR-0122).
async fn write_new_pack(
    state: &AppState,
    request: &CreatePack,
    default_dir: &Path,
    cli: &Packwiz,
) -> Result<CreatedPack, AppError> {
    let _writing = state.quit.hold_writing();
    warden_project::create::create(
        request,
        default_dir,
        &state.packs,
        cli,
        &CancellationToken::new(),
    )
    .await
    .map_err(domain)
}

/// Verifica uma pasta packwiz sem escrever nela.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_import_preview(path: PathBuf) -> Result<ImportPreview, AppError> {
    // A pasta pode ser também uma instância, com mundos e bibliotecas: a varredura dela não pode
    // segurar a thread da interface.
    tauri::async_runtime::spawn_blocking(move || {
        ensure_directory(&path)?;
        warden_project::open::preview(&path).map_err(domain)
    })
    .await
    .map_err(|error| AppError::internal(error.to_string()))?
}

/// Abre e registra uma pasta packwiz. `add_controls` aceita os arquivos de controle padrão.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_import(
    state: State<'_, AppState>,
    path: PathBuf,
    add_controls: bool,
) -> Result<ImportedPack, AppError> {
    ensure_directory(&path)?;
    write_imported_pack(&state, &path, add_controls).await
}

/// A gravação da importação: na pasta da pessoa e no registro. Fechar o Warden espera por ela
/// (ADR-0122).
async fn write_imported_pack(
    state: &AppState,
    path: &Path,
    add_controls: bool,
) -> Result<ImportedPack, AppError> {
    let _writing = state.quit.hold_writing();
    warden_project::open::import(path, add_controls, &state.packs)
        .await
        .map_err(domain)
}

/// Localiza a nova pasta de um pack perdido sem trocar seu histórico local.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_relocate(
    state: State<'_, AppState>,
    pack_id: PackId,
    path: PathBuf,
) -> Result<(), AppError> {
    relocate_impl(&state, pack_id, path).await
}

async fn relocate_impl(state: &AppState, pack_id: PackId, path: PathBuf) -> Result<(), AppError> {
    ensure_directory(&path)?;
    warden_project::open::relocate(&state.packs, pack_id, &path)
        .await
        .map_err(domain)
}

/// Retira apenas do registro local.
#[tauri::command]
#[specta::specta]
pub(crate) fn pack_forget(state: State<'_, AppState>, pack_id: PackId) -> Result<(), AppError> {
    state.packs.forget(pack_id).map_err(domain)
}

/// Itens que não devem entrar no pack distribuído.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_hygiene_scan(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Vec<HygieneFinding>, AppError> {
    let root = registered_path(&state, pack_id)?;
    // O cabeçalho pede isto a cada pack aberto, e a varredura passa por todos os arquivos dele.
    tauri::async_runtime::spawn_blocking(move || warden_project::hygiene::scan(&root))
        .await
        .map_err(|error| AppError::internal(error.to_string()))?
        .map_err(domain)
}

/// Remove os itens escolhidos após criar ponto de segurança.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_hygiene_fix(
    state: State<'_, AppState>,
    pack_id: PackId,
    paths: Vec<String>,
) -> Result<Vec<String>, AppError> {
    let _lock = state.locks.write(pack_id).await;
    let root = registered_path(&state, pack_id)?;
    let author = warden_packwiz::read_pack(&root)
        .map_err(|e| AppError::from_domain(&e))?
        .pack
        .value
        .author;
    warden_project::hygiene::fix(
        &root,
        &paths,
        &author,
        &packwiz(&state)?,
        &CancellationToken::new(),
    )
    .await
    .map_err(domain)
}

/// Move um pack para a Lixeira depois de digitar o nome exato.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_trash(
    state: State<'_, AppState>,
    pack_id: PackId,
    confirmation: String,
) -> Result<(), AppError> {
    trash_impl(&state, pack_id, &confirmation, system_trash).await
}

/// Com a Lixeira de quem chama (nenhum teste usa a do sistema).
pub(crate) async fn trash_impl(
    state: &AppState,
    pack_id: PackId,
    confirmation: &str,
    send_to_trash: impl Fn(&Path) -> Result<(), String> + Send,
) -> Result<(), AppError> {
    // Uma publicação em curso ainda vai registrar a versão na pasta. Sempre antes da do pack.
    let _publishing = state.locks.publishing(pack_id).await;
    let _lock = state.locks.write(pack_id).await;
    warden_project::trash::trash_pack_with(&state.packs, pack_id, confirmation, send_to_trash)
        .map_err(domain)
}

/// Para que a pasta está sendo escolhida: decide o título do diálogo e onde ele abre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum FolderPurpose {
    /// Pasta de um pack novo (Criar pack).
    CreateDestination,
    /// Pasta packwiz existente (Abrir ou importar…).
    OpenPack,
    /// Nova pasta de um pack que sumiu (Localizar…).
    Relocate,
}

impl FolderPurpose {
    const fn title(self) -> &'static str {
        match self {
            Self::CreateDestination => "Escolha a pasta do pack novo",
            Self::OpenPack => {
                "Escolha a pasta do pack (a que tem o pack.toml) ou de uma instância do Prism, do MultiMC ou do app da CurseForge"
            }
            Self::Relocate => "Escolha a nova pasta do pack",
        }
    }
}

/// Abre o diálogo nativo de pasta (ARCHITECTURE §20: diálogos são do Rust). `null` = o usuário
/// desistiu. O caminho escolhido ainda passa pelas validações do comando que o usa.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pack_choose_folder(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    purpose: FolderPurpose,
) -> Result<Option<PathBuf>, AppError> {
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os(E2E_PICK_FOLDER_ENV).filter(|value| !value.is_empty()) {
        let picked = std::fs::read_to_string(&file).unwrap_or_default();
        let picked = picked.trim();
        return Ok((!picked.is_empty()).then(|| PathBuf::from(picked)));
    }
    let start = create_defaults(&state).packs_dir;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let mut dialog = app
        .dialog()
        .file()
        .set_title(purpose.title())
        .set_parent(&window);
    if let Some(start) = start.ancestors().find(|dir| dir.is_dir()) {
        dialog = dialog.set_directory(start);
    }
    dialog.pick_folder(move |picked| {
        // Quem esperava pode ter ido embora (janela fechada); não há o que fazer.
        let _ = sender.send(picked.and_then(|path| path.as_path().map(Path::to_path_buf)));
    });
    receiver
        .await
        .map_err(|error| AppError::internal(format!("diálogo de pasta interrompido: {error}")))
}

/// "Mostrar na pasta": abre o Explorador com a pasta do pack selecionada.
#[tauri::command]
#[specta::specta]
pub(crate) fn pack_reveal_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<(), AppError> {
    let path = registered_path(&state, pack_id)?;
    if !path.is_dir() {
        return Err(AppError::new(ProjectErrorCode::FolderMissing));
    }
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|error| AppError::internal(format!("mostrar a pasta do pack: {error}")))
}

/// Os packs registrados para a tabela de Java de Configurações (handoff da L-01), com um pedido
/// por Java escolhido nos perfis do teste ("Remover Javas sem uso" poupa todos eles). Lê só o
/// `pack.toml` de cada pack (sem o git, ao contrário de `packs_list`); pack com a pasta sumida
/// ou o manifesto ilegível fica de fora, porque não dá para saber o Minecraft dele.
pub(crate) struct RegistryJavaPacks(pub(crate) Arc<Registry>);

impl JavaPackSource for RegistryJavaPacks {
    fn packs(&self) -> Result<Vec<PackJavaInput>, AppError> {
        Ok(self
            .0
            .records()
            .into_iter()
            .filter_map(|record| {
                let manifest = warden_packwiz::read_manifest(&record.path).ok()?.value;
                let minecraft = manifest.minecraft_version()?.to_owned();
                let loaders = manifest.loaders();
                let (loader, version) = match loaders.first() {
                    Some((loader, version)) => (LoaderKind::from(*loader), Some(*version)),
                    None => (LoaderKind::Vanilla, None),
                };
                let automatic = JavaChoiceRequest::automatic(&minecraft, loader, version);
                let packs: Vec<_> = java_choices(&record)
                    .into_iter()
                    .map(|user_choice| PackJavaInput {
                        pack_id: record.id,
                        name: manifest.name.clone(),
                        request: JavaChoiceRequest {
                            user_choice,
                            ..automatic.clone()
                        },
                    })
                    .collect();
                Some(packs)
            })
            .flatten()
            .collect())
    }
}

fn ensure_directory(path: &Path) -> Result<(), AppError> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(AppError::new(ProjectErrorCode::InvalidInput).with_param("field", "path"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use warden_java::RuntimeId;
    use warden_project::registry::PackRecord;

    use super::*;
    use crate::commands::pack_meta::{TEST_SETTINGS_KEY, TestSettings, write_test_settings};
    use crate::error::ErrorCode;
    use crate::state::tests::test_state;
    use crate::test_profiles::{ProfileFields, TEST_PROFILES_KEY, create_profile};

    fn write_pack(dir: &Path, name: &str, minecraft: &str, loader: Option<(&str, &str)>) {
        fs::create_dir_all(dir).unwrap();
        let mut pack = warden_packwiz::PackManifest::new(name, minecraft);
        if let Some((key, version)) = loader {
            pack.versions
                .get_or_insert_with(BTreeMap::new)
                .insert(key.into(), version.into());
        }
        fs::write(dir.join("pack.toml"), pack.to_toml_string()).unwrap();
        fs::write(
            dir.join("index.toml"),
            warden_packwiz::PackIndex::default().to_toml_string(),
        )
        .unwrap();
    }

    fn record(path: PathBuf, name: &str) -> PackRecord {
        PackRecord {
            id: PackId::new(),
            name: name.into(),
            path,
            last_test: None,
            extra: BTreeMap::new(),
        }
    }

    /// pa-32: o mesmo na importação, que grava na pasta da pessoa.
    #[cfg(unix)]
    #[test]
    fn importar_um_pack_segura_o_fechamento_ate_terminar() {
        use std::io::Write as _;
        use std::time::Duration;

        use crate::commands::quit::is_writing;

        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let folder = dir.path().join("vale");
        write_pack(&folder, "Vale", "1.20.1", None);
        // Com um `.git` já ali, a importação não cria o histórico, que varreria a pasta.
        fs::create_dir(folder.join(".git")).unwrap();
        // O `project.toml` é uma fila: a importação para ao lê-lo, até o teste escrever nela.
        fs::create_dir(folder.join(".warden")).unwrap();
        let queue = folder.join(".warden/project.toml");
        let made = std::process::Command::new("mkfifo").arg(&queue).status();
        assert!(made.unwrap().success());

        std::thread::scope(|scope| {
            let importing = scope.spawn(|| {
                tauri::async_runtime::block_on(write_imported_pack(&state, &folder, false))
            });
            // Abrir para escrita só volta quando a importação abre para ler.
            let (opened, open) = std::sync::mpsc::channel();
            let target = queue.clone();
            std::thread::spawn(move || {
                opened.send(fs::OpenOptions::new().write(true).open(target))
            });
            let mut pipe = open
                .recv_timeout(Duration::from_secs(60))
                .expect("a importação não leu o project.toml")
                .unwrap();
            let writing = is_writing(&state);
            writeln!(pipe, "id = \"{}\"", PackId::new()).unwrap();
            drop(pipe);
            importing.join().unwrap().unwrap();
            assert!(writing, "fechar agora cortaria a importação");
        });
        assert!(!is_writing(&state));
    }

    /// pa-32: fechar o Warden no meio da criação espera o pack ficar pronto.
    #[cfg(unix)]
    #[tokio::test]
    async fn criar_um_pack_segura_o_fechamento_ate_terminar() {
        use std::os::unix::fs::PermissionsExt as _;
        use std::time::Duration;

        use crate::commands::inventory::tests::{packwiz_binary, test_packwiz};
        use crate::commands::quit::is_writing;

        let Some(binary) = packwiz_binary() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        // Um packwiz que só segue quando o teste deixa.
        let (started, go) = (dir.path().join("comecou"), dir.path().join("pode"));
        let slow = dir.path().join("packwiz-lento.sh");
        let script = format!(
            "#!/bin/sh\ntouch '{}'\nwhile [ ! -e '{}' ]; do sleep 0.02; done\nexec '{}' \"$@\"\n",
            started.display(),
            go.display(),
            binary.display(),
        );
        fs::write(&slow, script).unwrap();
        fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
        let cli = test_packwiz(&state, slow);
        let request = CreatePack {
            name: "Vale".into(),
            author: "Jogador".into(),
            description: String::new(),
            destination: None,
            minecraft: "1.20.1".into(),
            loader: None,
            loader_version: None,
        };
        let default_dir = create_defaults(&state).packs_dir;

        let (created, ()) = tokio::join!(
            write_new_pack(&state, &request, &default_dir, &cli),
            async {
                tokio::time::timeout(Duration::from_secs(60), async {
                    while !started.exists() {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                })
                .await
                .expect("o packwiz não foi chamado");
                let writing = is_writing(&state);
                fs::write(&go, "").unwrap();
                assert!(writing, "fechar agora cortaria a criação");
            }
        );
        created.unwrap();
        assert!(!is_writing(&state));
    }

    #[test]
    fn padroes_do_assistente_vem_das_configuracoes() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let defaults = create_defaults(&state);
        assert_eq!(defaults.author, "Jogador");
        assert_eq!(defaults.packs_dir, state.paths.default_packs_dir());
        let json = serde_json::to_value(&defaults).unwrap();
        assert!(json["packsDir"].is_string());
    }

    #[test]
    fn conferencia_do_destino_nao_escreve_e_explica_o_problema() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let packs_dir = create_defaults(&state).packs_dir;
        let check = |name: &str, destination: Option<PathBuf>| {
            new_pack_destination(&state, name, destination.as_deref())
        };
        assert_eq!(
            check("Vale Sereno", None).unwrap(),
            packs_dir.join("vale-sereno")
        );
        assert!(!packs_dir.join("vale-sereno").exists());

        let empty = check("  ", None).unwrap_err();
        assert_eq!(
            empty.code,
            ErrorCode::Project(ProjectErrorCode::InvalidInput)
        );
        assert_eq!(empty.params["field"], "name");
        let symbols = check("!!!", None).unwrap_err();
        assert_eq!(symbols.params["field"], "name");

        let relative = check("Vale", Some(PathBuf::from("pasta/relativa"))).unwrap_err();
        assert_eq!(relative.params["field"], "path");

        let full = dir.path().join("cheia");
        fs::create_dir_all(&full).unwrap();
        fs::write(full.join("algo.txt"), b"x").unwrap();
        let not_empty = check("Vale", Some(full.clone())).unwrap_err();
        assert_eq!(
            not_empty.code,
            ErrorCode::Project(ProjectErrorCode::DestinationNotEmpty)
        );
        assert_eq!(not_empty.params["path"], full.display().to_string());
        // Uma pasta vazia serve.
        let empty_dir = dir.path().join("vazia");
        fs::create_dir_all(&empty_dir).unwrap();
        assert_eq!(check("Vale", Some(empty_dir.clone())).unwrap(), empty_dir);

        // A pasta de um pack da lista, apagada por fora, não serve: o problema aparece aqui, e
        // não no fim da criação ou da importação.
        let registered = packs_dir.join("vale");
        state
            .packs
            .insert(record(registered.clone(), "Vale Antigo"))
            .unwrap();
        let taken = check("Vale", None).unwrap_err();
        assert_eq!(
            taken.code,
            ErrorCode::Project(ProjectErrorCode::AlreadyRegistered)
        );
        assert_eq!(taken.params["name"], "Vale Antigo");
        assert_eq!(taken.params["path"], registered.display().to_string());
    }

    #[test]
    fn tabela_de_java_recebe_os_packs_registrados() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let forge = dir.path().join("forge");
        let vanilla = dir.path().join("vanilla");
        write_pack(&forge, "Cobre", "1.12.2", Some(("forge", "14.23.5.2860")));
        write_pack(&vanilla, "Puro", "1.21.1", None);
        let forge_record = record(forge, "Cobre");
        let forge_id = forge_record.id;
        state.packs.insert(forge_record).unwrap();
        state.packs.insert(record(vanilla, "Puro")).unwrap();
        // Pasta sumida: sem como saber o Minecraft, fica de fora.
        state
            .packs
            .insert(record(dir.path().join("sumiu"), "Sumiu"))
            .unwrap();

        // A fonte foi registrada ao abrir o estado (handoff da L-01).
        let packs = state.java_packs.packs().unwrap();
        assert_eq!(packs.len(), 2);
        let cobre = packs.iter().find(|pack| pack.pack_id == forge_id).unwrap();
        assert_eq!(cobre.name, "Cobre");
        assert_eq!(
            cobre.request,
            JavaChoiceRequest::automatic("1.12.2", LoaderKind::Forge, Some("14.23.5.2860"))
        );
        let puro = packs.iter().find(|pack| pack.name == "Puro").unwrap();
        assert_eq!(
            puro.request,
            JavaChoiceRequest::automatic("1.21.1", LoaderKind::Vanilla, None)
        );
    }

    #[test]
    fn tabela_de_java_recebe_o_java_escolhido_em_cada_perfil() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let register = |name: &str| {
            let path = dir.path().join(name);
            write_pack(&path, name, "1.20.1", Some(("forge", "47.4.10")));
            let record = record(path, name);
            let id = record.id;
            state.packs.insert(record).unwrap();
            id
        };
        let java17 = RuntimeId::parse("temurin-17-jdk-17.0.20.1+1-x64").unwrap();
        let java21 = RuntimeId::parse("temurin-21-jdk-21.0.12.1+1-x64").unwrap();
        let choose = |id: PackId, java: &RuntimeId| {
            let settings = TestSettings {
                java: Some(java.clone()),
                ..TestSettings::default()
            };
            write_test_settings(&state, id, settings).unwrap();
        };
        let add_profile = |id: PackId, name: &str, java: Option<&RuntimeId>| {
            let fields = ProfileFields {
                java: java.cloned(),
                ..ProfileFields::default()
            };
            create_profile(&state, id, name, fields).unwrap();
        };

        // O Java 21 só no Padrão, só num perfil que não é o ativo, e repetido em dois perfis.
        let in_default = register("padrao");
        choose(in_default, &java21);
        let in_profile = register("perfil");
        add_profile(in_profile, "Java novo", Some(&java21));
        let repeated = register("repetido");
        choose(repeated, &java21);
        add_profile(repeated, "Outra janela", Some(&java21));
        add_profile(repeated, "Java 17", Some(&java17));
        // Ajustes ilegíveis (editados à mão) valem como o padrão, sem tirar o pack da tabela.
        let unreadable = register("ilegivel");
        for key in [TEST_SETTINGS_KEY, TEST_PROFILES_KEY] {
            state
                .packs
                .set_extra(unreadable, key, Some(serde_json::json!("lixo")))
                .unwrap();
        }

        let packs = state.java_packs.packs().unwrap();
        let choices = |id: PackId| -> Vec<Option<RuntimeId>> {
            packs
                .iter()
                .filter(|pack| pack.pack_id == id)
                .map(|pack| {
                    assert_eq!(pack.request.minecraft, "1.20.1");
                    assert_eq!(pack.request.loader, LoaderKind::Forge);
                    pack.request.user_choice.clone()
                })
                .collect()
        };
        assert_eq!(choices(in_default), vec![Some(java21.clone())]);
        assert_eq!(choices(in_profile), vec![None, Some(java21.clone())]);
        assert_eq!(choices(repeated), vec![Some(java21), Some(java17)]);
        assert_eq!(choices(unreadable), vec![None]);
    }

    #[test]
    fn tabela_de_java_le_so_o_pack_toml() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let path = dir.path().join("pack");
        write_pack(&path, "Vale", "1.20.1", None);
        // Fora de UTF-8: quem lê o pack inteiro falha aqui.
        fs::write(path.join(".packwizignore"), [0xff, 0xfe, 0x00]).unwrap();
        assert!(warden_packwiz::read_pack(&path).is_err());
        state.packs.insert(record(path, "Vale")).unwrap();
        let packs = state.java_packs.packs().unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].name, "Vale");
    }

    #[tokio::test]
    async fn localizar_com_a_pasta_de_outro_pack_diz_o_motivo() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let pack = dir.path().join("pack");
        write_pack(&pack, "Vale", "1.20.1", None);
        let other = dir.path().join("outro");
        write_pack(&other, "Outro", "1.20.1", None);
        fs::create_dir_all(other.join(".warden")).unwrap();
        fs::write(
            other.join(".warden/project.toml"),
            warden_project::create::project_toml(PackId::new()),
        )
        .unwrap();
        let rec = record(pack, "Vale");
        let id = rec.id;
        state.packs.insert(rec).unwrap();
        let error = relocate_impl(&state, id, other).await.unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::Project(ProjectErrorCode::InvalidPack)
        );
        assert_eq!(error.params["reason"], "otherPack");
    }

    #[test]
    fn titulos_do_dialogo_de_pasta() {
        assert!(FolderPurpose::OpenPack.title().contains("pack.toml"));
        assert_ne!(
            FolderPurpose::CreateDestination.title(),
            FolderPurpose::Relocate.title()
        );
        let purpose: FolderPurpose = serde_json::from_str("\"createDestination\"").unwrap();
        assert_eq!(purpose, FolderPurpose::CreateDestination);
    }

    // CA-T02-02: um pack aberto só para leitura entrou na lista sem ganhar o `project.toml`.
    #[tokio::test]
    async fn localizar_aceita_a_pasta_sem_identificador_pelo_nome_do_pack() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        let moved = dir.path().join("movido");
        write_pack(&moved, "Vale", "1.20.1", None);
        let mut lost = record(dir.path().join("pack"), "Vale");
        lost.last_test = Some("ok".into());
        let id = lost.id;
        state.packs.insert(lost).unwrap();
        let other = dir.path().join("outro");
        write_pack(&other, "Outro", "1.20.1", None);
        let error = relocate_impl(&state, id, other).await.unwrap_err();
        assert_eq!(error.params["reason"], "otherPack");

        relocate_impl(&state, id, moved.clone()).await.unwrap();

        let found = state.packs.get(id).unwrap();
        assert_eq!(found.path, moved);
        assert_eq!(found.last_test.as_deref(), Some("ok"));
        assert_eq!(
            warden_project::open::project_id(&moved).unwrap(),
            Some(id)
        );
    }

    /// app-pack-6: um comando síncrono do Tauri roda na thread da interface, e estes leem a pasta
    /// inteira do pack.
    #[test]
    fn comandos_pesados_nao_rodam_na_thread_da_interface() {
        let packs = include_str!("packs.rs");
        let configs_form = include_str!("configs_form.rs");
        let configs_defaults = include_str!("configs_defaults.rs");
        let on_window_thread: Vec<&str> = [
            (packs, "pack_hygiene_scan"),
            (packs, "pack_import_preview"),
            (packs, "pack_relocate"),
            (configs_form, "config_form_apply"),
            (configs_defaults, "config_restore_default"),
        ]
        .into_iter()
        .filter(|(source, name)| !source.contains(&format!("\npub(crate) async fn {name}(")))
        .map(|(_, name)| name)
        .collect();
        assert!(on_window_thread.is_empty(), "{on_window_thread:?}");
    }
}
