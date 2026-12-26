//! Importar modpack (P1-19; SPEC T24; ARCHITECTURE §12.2).
//!
//! - `import_detect`: o formato de uma pasta escolhida em "Abrir ou importar…" (pasta packwiz
//!   segue para Abrir pack; instâncias, para Importar modpack).
//! - `import_choose_file`: o diálogo nativo de "Abrir ou importar…" → "Escolher arquivo…"
//!   (`.mrpack` ou `.zip`).
//! - `import_analyze`: lê a origem e devolve o resumo da revisão. O plano fica guardado aqui,
//!   por um `token`; nada é gravado no destino (o zip da CurseForge usa uma cópia de staging
//!   no cache, apagada ao esquecer o plano). A chave da CurseForge nunca passa pela interface.
//! - `import_apply`: grava o pack novo pela rotina do T03, registra e cria o perfil do teste
//!   com a memória e os argumentos do modpack (L-08).
//! - `import_discard`: esquece o plano (Cancelar, sair da página). Sair no meio da leitura a
//!   cancela, pelo ID que chega no canal de `import_analyze`: leitura cancelada não deixa plano.
//! - `import_review` / `import_review_done`: os itens que a importação marcou para revisar, no
//!   bloco "N itens para revisar" de Problemas (SPEC T24), e o "Já revisei", que esconde o
//!   bloco. A marca fica em `packs.json` (dado deste computador, como os ajustes do teste) e
//!   não conta como alteração não salva do pack.
#![allow(clippy::needless_pass_by_value)] // argumentos pertencem ao contrato do Tauri

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt as _;
use warden_core::{OperationId, PackId};
use warden_import::{
    CurseforgeTools, ImportFormat, ImportPending, ImportPlan, ImportProfile, ImportRequest,
    ImportServices, ImportSummary, Stores,
};
use warden_secrets::SecretKind;

use crate::commands::add_curseforge::link_packwiz;
use crate::commands::inventory::{self, pack_root};
use crate::commands::packs::{create_defaults, new_pack_destination};
use crate::error::AppError;
use crate::events::OperationEvent;
use crate::operations::OperationKind;
use crate::settings::TestMemory;
use crate::state::AppState;
use crate::test_profiles::{self, ProfileFields};

/// "Ler o modpack".
const ANALYZE: OperationKind = OperationKind::new("import.analyze");
/// "Importar modpack".
const APPLY: OperationKind = OperationKind::new("import.apply");

/// Os E2E não alcançam o diálogo nativo: em build de debug, com esta variável, o app lê o
/// arquivo escolhido do arquivo apontado por ela (o mesmo mecanismo de `pack_choose_folder`).
#[cfg(debug_assertions)]
const E2E_PICK_FOLDER_ENV: &str = "WARDEN_E2E_PICK_FOLDER";

/// Quanto tempo um plano vale sem uso.
const PLAN_TTL: Duration = Duration::from_hours(1);

/// Nome do perfil do teste criado com a memória e os argumentos do modpack.
pub(crate) const PROFILE_NAME: &str = "Do modpack importado";

/// Campo de `PackRecord.extra` (em `packs.json`): a pessoa já revisou os itens da importação.
pub(crate) const REVIEWED_KEY: &str = "importReviewed";

struct Stored {
    plan: Arc<ImportPlan>,
    used: Instant,
}

static PLANS: LazyLock<Mutex<HashMap<String, Stored>>> = LazyLock::new(Mutex::default);

fn plans() -> std::sync::MutexGuard<'static, HashMap<String, Stored>> {
    PLANS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Guarda o plano e devolve o token; descarta os vencidos.
fn remember(plan: ImportPlan) -> String {
    let token = OperationId::new().to_string();
    let mut map = plans();
    let expired: Vec<Stored> = map
        .extract_if(|_, stored| stored.used.elapsed() > PLAN_TTL)
        .map(|(_, stored)| stored)
        .collect();
    map.insert(
        token.clone(),
        Stored {
            plan: Arc::new(plan),
            used: Instant::now(),
        },
    );
    // Soltar um plano pode apagar a cópia de staging dele: fora da trava do mapa.
    drop(map);
    drop(expired);
    token
}

fn lookup(token: &str) -> Result<Arc<ImportPlan>, AppError> {
    let mut map = plans();
    let stored = map.get_mut(token).ok_or_else(|| {
        AppError::from_domain(&warden_import::Error::new(
            warden_import::ImportErrorCode::PlanExpired,
            "a revisão da importação expirou",
        ))
    })?;
    stored.used = Instant::now();
    Ok(Arc::clone(&stored.plan))
}

/// Tira o plano do mapa. A cópia de staging some quando o último uso terminar: a importação em
/// andamento segura o plano até o fim.
fn forget(token: &str) {
    // Numa linha própria: a trava do mapa já foi solta quando o plano é solto.
    let forgotten = plans().remove(token);
    drop(forgotten);
}

fn domain(error: &warden_import::Error) -> AppError {
    AppError::from_domain(error)
}

/// O resumo da revisão, com o token do plano.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportAnalysis {
    /// Identifica o plano em `import_apply` e `import_discard`.
    pub(crate) token: String,
    /// O que foi reconhecido e o que acontece com cada arquivo.
    pub(crate) summary: ImportSummary,
}

/// O que a pessoa confirmou na revisão.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportApply {
    /// Nome do pack novo.
    pub(crate) name: String,
    /// Pasta escolhida; `null` = `<pasta dos packs>/<slug do nome>`.
    pub(crate) destination: Option<PathBuf>,
    /// Itens de "não entram" marcados para entrar.
    pub(crate) include: Vec<String>,
    /// "Levar suas preferências para o pack?".
    pub(crate) take_preferences: bool,
}

/// O pack importado.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportResult {
    /// O pack novo.
    pub(crate) pack_id: PackId,
    /// Quantos itens ficaram para revisar (revisão e arquivos locais).
    pub(crate) review: u32,
    /// Se o perfil do teste com a memória do modpack foi criado (e ficou ativo).
    pub(crate) profile_created: bool,
}

/// O formato de uma pasta ou arquivo escolhido.
#[tauri::command]
#[specta::specta]
pub(crate) fn import_detect(path: PathBuf) -> Result<ImportFormat, AppError> {
    ensure_absolute(&path)?;
    warden_import::detect(&path).map_err(|error| domain(&error))
}

/// Abre o diálogo nativo de arquivo (`.mrpack` ou `.zip`). `null` = a pessoa desistiu.
#[tauri::command]
#[specta::specta]
pub(crate) async fn import_choose_file(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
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
        .set_title("Escolha o modpack (.mrpack ou zip da CurseForge ou do Prism)")
        .add_filter("Modpack (.mrpack, .zip)", &["mrpack", "zip"])
        .set_parent(&window);
    if let Some(start) = start.ancestors().find(|dir| dir.is_dir()) {
        dialog = dialog.set_directory(start);
    }
    dialog.pick_file(move |picked| {
        let _ = sender.send(picked.and_then(|path| path.as_path().map(Path::to_path_buf)));
    });
    receiver
        .await
        .map_err(|error| AppError::internal(format!("diálogo de arquivo interrompido: {error}")))
}

/// Lê o modpack e devolve a revisão. Nada é gravado no destino. Cancelável pelo ID que chega no
/// canal.
#[tauri::command]
#[specta::specta]
pub(crate) async fn import_analyze(
    state: State<'_, AppState>,
    path: PathBuf,
    on_event: Channel<OperationEvent>,
) -> Result<ImportAnalysis, AppError> {
    analyze_operation(&state, &path, move |event| {
        // A página pode ter fechado; a leitura para pelo cancelamento.
        let _ = on_event.send(event);
    })
    .await
}

async fn analyze_operation(
    state: &AppState,
    path: &Path,
    forward: impl Fn(OperationEvent) + Send + Sync + 'static,
) -> Result<ImportAnalysis, AppError> {
    ensure_absolute(path)?;
    let curseforge = inventory::curseforge(state)?;
    let key = state
        .secrets
        .get(SecretKind::Curseforge)
        .map_err(|error| AppError::from_domain(&error))?;
    let packwiz = link_packwiz(state)?;
    let staging = state.paths.cache_dir().join("staging");
    let operation = state
        .operations
        .start(ANALYZE, None, true)
        .with_events(forward);
    let token = operation.token().clone();
    let services = ImportServices {
        stores: Stores {
            modrinth: Some(&state.modrinth),
            curseforge: curseforge.has_key().then_some(&curseforge),
        },
        curseforge: CurseforgeTools {
            packwiz: &packwiz,
            key: key.as_ref(),
            staging_parent: &staging,
        },
    };
    let result = warden_import::analyze(path, &services, &token)
        .await
        .map(|plan| {
            let summary = plan.summary.clone();
            ImportAnalysis {
                token: remember(plan),
                summary,
            }
        })
        .map_err(|error| {
            if token.is_cancelled() {
                AppError::cancelled()
            } else {
                domain(&error)
            }
        });
    operation.finish(result)
}

/// Grava o pack novo, registra e cria o perfil do teste do modpack.
#[tauri::command]
#[specta::specta]
pub(crate) async fn import_apply(
    state: State<'_, AppState>,
    token: String,
    request: ImportApply,
) -> Result<ImportResult, AppError> {
    let plan = lookup(&token)?;
    let destination =
        new_pack_destination(&state, &request.name, request.destination.as_deref())?;
    let packwiz = inventory::packwiz(&state)?;
    let operation = state.operations.start(APPLY, None, true);
    let cancel = operation.token().clone();
    let result = warden_import::apply(
        &plan,
        &ImportRequest {
            name: request.name.trim().to_owned(),
            destination,
            include: request.include,
            take_preferences: request.take_preferences,
            scratch: state.paths.cache_dir().join("staging"),
        },
        &state.packs,
        &packwiz,
        &operation,
        &cancel,
    )
    .await
    .map_err(|error| {
        if cancel.is_cancelled() {
            AppError::cancelled()
        } else {
            domain(&error)
        }
    });
    let result = result.map(|created| {
        let profile_created = plan
            .summary
            .profile
            .as_ref()
            .is_some_and(|profile| create_profile(&state, created.id, profile));
        forget(&token);
        ImportResult {
            pack_id: created.id,
            review: u32::try_from(plan.review_count()).unwrap_or(u32::MAX),
            profile_created,
        }
    });
    operation.finish(result)
}

/// Esquece o plano (e apaga a cópia de staging do zip da CurseForge, quando ninguém a lê mais).
#[tauri::command]
#[specta::specta]
pub(crate) async fn import_discard(token: String) {
    // Numa linha própria, como em [`forget`]: a trava do mapa não fica presa na remoção.
    let forgotten = plans().remove(&token);
    release(forgotten).await;
}

/// Solta `value` fora da thread de quem pediu: apagar a cópia de staging de um modpack grande
/// demora.
async fn release<T: Send + 'static>(value: T) {
    if let Err(error) = tauri::async_runtime::spawn_blocking(move || drop(value)).await {
        tracing::warn!(%error, "descarte do plano da importação interrompido");
    }
}

/// Os itens que a importação marcou para revisar (`null`: pack não importado, nada a revisar
/// ou já revisado).
#[tauri::command]
#[specta::specta]
pub(crate) async fn import_review(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<Option<ImportPending>, AppError> {
    let _lock = state.locks.read(pack_id).await;
    review_impl(&state, pack_id)
}

fn review_impl(state: &AppState, pack_id: PackId) -> Result<Option<ImportPending>, AppError> {
    let record = state
        .packs
        .get(pack_id)
        .map_err(|error| AppError::from_domain(&error))?;
    if record.extra.get(REVIEWED_KEY) == Some(&serde_json::Value::Bool(true)) {
        return Ok(None);
    }
    let root = pack_root(state, pack_id)?;
    warden_import::pending_review(&root).map_err(|error| domain(&error))
}

/// "Já revisei": esconde o bloco dos itens para revisar deste pack, neste computador.
#[tauri::command]
#[specta::specta]
pub(crate) async fn import_review_done(
    state: State<'_, AppState>,
    pack_id: PackId,
) -> Result<(), AppError> {
    let _lock = state.locks.write(pack_id).await;
    state
        .packs
        .set_extra(pack_id, REVIEWED_KEY, Some(serde_json::Value::Bool(true)))
        .map_err(|error| AppError::from_domain(&error))
}

/// Perfil do teste com a memória e os argumentos do modpack, ativo. Falha não desfaz a
/// importação: fica no registro e a tela diz que o perfil não foi criado.
pub(crate) fn create_profile(state: &AppState, pack_id: PackId, profile: &ImportProfile) -> bool {
    let fields = ProfileFields {
        memory: profile
            .memory_mb
            .map_or(TestMemory::Auto, |mb| TestMemory::Fixed { mb }),
        jvm_args: profile.jvm_args.clone(),
        ..ProfileFields::default()
    };
    let created = test_profiles::create_profile(state, pack_id, PROFILE_NAME, fields)
        .and_then(|created| test_profiles::select_profile(state, pack_id, &created.id));
    match created {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(code = ?error.code, "perfil do modpack importado não criado");
            false
        }
    }
}

fn ensure_absolute(path: &Path) -> Result<(), AppError> {
    if path.is_absolute() {
        Ok(())
    } else {
        Err(AppError::internal("caminho relativo na importação"))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::state::tests::test_state;

    fn fake_pack(state: &AppState, root: &Path) -> PackId {
        std::fs::create_dir_all(root).unwrap();
        let id = PackId::new();
        state
            .packs
            .insert(warden_project::registry::PackRecord {
                id,
                name: "Importado".into(),
                path: root.to_path_buf(),
                last_test: None,
                extra: std::collections::BTreeMap::new(),
            })
            .unwrap();
        id
    }

    #[test]
    fn perfil_do_modpack_fica_ativo_com_a_memoria_e_os_argumentos() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(temp.path());
        let pack = fake_pack(&state, &temp.path().join("pack"));
        assert!(create_profile(
            &state,
            pack,
            &ImportProfile {
                memory_mb: Some(6144),
                jvm_args: "-XX:+UseG1GC".into(),
            },
        ));
        let profiles = test_profiles::profiles_of(&state, pack).unwrap();
        let active = profiles.get(&profiles.active).unwrap();
        assert_eq!(active.name, PROFILE_NAME);
        assert_eq!(active.fields.memory, TestMemory::Fixed { mb: 6144 });
        assert_eq!(active.fields.jvm_args, "-XX:+UseG1GC");
    }

    #[test]
    fn memoria_fora_da_faixa_nao_quebra_a_importacao() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(temp.path());
        let pack = fake_pack(&state, &temp.path().join("pack"));
        assert!(!create_profile(
            &state,
            pack,
            &ImportProfile {
                memory_mb: Some(10_000_000),
                jvm_args: String::new(),
            },
        ));
    }

    #[test]
    fn itens_para_revisar_ate_a_pessoa_dizer_que_revisou() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(temp.path());
        let root = temp.path().join("pack");
        let pack = fake_pack(&state, &root);
        // Pack sem importação: nada.
        assert_eq!(review_impl(&state, pack).unwrap(), None);
        std::fs::create_dir_all(root.join(".warden")).unwrap();
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(root.join("mods/caseiro.jar"), b"x").unwrap();
        std::fs::write(
            root.join(".warden/project.toml"),
            "[import]\nfile = \"a.mrpack\"\n[[import.local-files]]\npath = \"mods/caseiro.jar\"\nsha256 = \"aa\"\n",
        )
        .unwrap();
        let pending = review_impl(&state, pack).unwrap().unwrap();
        assert_eq!(pending.items.len(), 1);
        state
            .packs
            .set_extra(pack, REVIEWED_KEY, Some(serde_json::Value::Bool(true)))
            .unwrap();
        assert_eq!(review_impl(&state, pack).unwrap(), None);
        // O pack em si não muda.
        assert!(
            std::fs::read_to_string(root.join(".warden/project.toml"))
                .unwrap()
                .contains("caseiro.jar")
        );
    }

    /// O plano de um zip da CurseForge, com a cópia de staging feita pelo packwiz real.
    async fn curseforge_plan(root: &Path, binary: PathBuf) -> ImportPlan {
        use std::io::Write as _;
        use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};

        let origin = root.join("modpack.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&origin).unwrap());
        for (name, text) in [
            (
                "manifest.json",
                r#"{"minecraft":{"version":"1.20.1","modLoaders":[{"id":"forge-47.3.0","primary":true}]},"manifestType":"minecraftModpack","manifestVersion":1,"name":"Vale","version":"1.0.0","author":"Autora","files":[],"overrides":"overrides"}"#,
            ),
            ("overrides/config/vale.toml", "a = 1\n"),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();

        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "data": [] })),
            )
            .mount(&server)
            .await;
        let base = format!("{}/v1", server.uri());
        let key = secrecy::SecretString::from("chave-de-teste".to_owned());
        let http = warden_http::HttpClient::new(warden_http::HttpConfig::for_version("1")).unwrap();
        let curseforge =
            warden_curseforge::CurseforgeClient::with_base_url(http, &base, Some(key.clone()))
                .unwrap();
        let state = test_state(root);
        let packwiz =
            crate::commands::inventory::tests::test_packwiz(&state, binary).with_curseforge_api(base);
        let services = ImportServices {
            stores: Stores {
                modrinth: None,
                curseforge: Some(&curseforge),
            },
            curseforge: CurseforgeTools {
                packwiz: &packwiz,
                key: Some(&key),
                staging_parent: &root.join("staging"),
            },
        };
        warden_import::analyze(&origin, &services, &warden_core::CancellationToken::new())
            .await
            .unwrap()
    }

    /// Sair da página durante a cópia dos arquivos esquece o plano, mas a importação em
    /// andamento ainda lê a cópia de staging: ela só sai com o último uso.
    #[tokio::test]
    async fn esquecer_o_plano_em_uso_nao_apaga_a_copia_de_staging() {
        let Some(binary) = crate::commands::inventory::tests::packwiz_binary() else {
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let token = remember(curseforge_plan(temp.path(), binary).await);
        let copies = || std::fs::read_dir(temp.path().join("staging")).unwrap().count();
        let in_use = lookup(&token).unwrap();
        forget(&token);
        assert!(lookup(&token).is_err());
        assert_eq!(copies(), 1, "a importação em andamento ainda lê a cópia");
        drop(in_use);
        assert_eq!(copies(), 0);
    }

    /// O "Cancelar" chega com a leitura já começada: não sobra plano que nenhuma tela conhece.
    #[tokio::test]
    async fn leitura_cancelada_pelo_id_do_canal_nao_guarda_plano() {
        let temp = tempfile::tempdir().unwrap();
        let state = test_state(temp.path());
        let instance = temp.path().join("Vale Cancelado");
        std::fs::create_dir_all(&instance).unwrap();
        std::fs::write(instance.join("instance.cfg"), "name=Vale Cancelado\n").unwrap();
        std::fs::write(
            instance.join("mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.20.1"}],"formatVersion":1}"#,
        )
        .unwrap();
        let operations = state.operations.clone();
        let result = analyze_operation(&state, &instance, move |event| {
            if let OperationEvent::Started { operation_id, .. } = event {
                operations.cancel(operation_id).unwrap();
            }
        })
        .await;
        assert!(result.unwrap_err().is_cancelled());
        assert_eq!(
            state.operations.list()[0].state,
            crate::operations::OperationState::Cancelled
        );
        assert!(
            !plans()
                .values()
                .any(|stored| stored.plan.summary.name == "Vale Cancelado")
        );
    }

    /// Desistir de um zip grande não pode ocupar a thread de quem chamou enquanto apaga.
    #[tokio::test]
    async fn descarte_apaga_fora_da_thread_que_pediu() {
        struct Probe(Arc<Mutex<Option<std::thread::ThreadId>>>);
        impl Drop for Probe {
            fn drop(&mut self) {
                *self.0.lock().unwrap() = Some(std::thread::current().id());
            }
        }
        let released_on = Arc::new(Mutex::new(None));
        release(Probe(Arc::clone(&released_on))).await;
        let released_on = released_on.lock().unwrap().expect("solto antes de voltar");
        assert_ne!(released_on, std::thread::current().id());
    }

    #[tokio::test]
    async fn desistir_esquece_o_plano_e_apaga_a_copia_de_staging() {
        let Some(binary) = crate::commands::inventory::tests::packwiz_binary() else {
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let token = remember(curseforge_plan(temp.path(), binary).await);
        let copies = || std::fs::read_dir(temp.path().join("staging")).unwrap().count();
        assert_eq!(copies(), 1);
        import_discard(token.clone()).await;
        assert!(lookup(&token).is_err());
        assert_eq!(copies(), 0);
    }

    #[test]
    fn plano_esquecido_ou_desconhecido_expira() {
        let error = lookup("nao-existe").unwrap_err();
        assert_eq!(
            serde_json::to_value(error.code).unwrap()["code"],
            "PLAN_EXPIRED"
        );
        assert!(import_detect(PathBuf::from("relativo")).is_err());
    }
}
