//! Conversas da IA com pack e ferramentas de leitura dela: casos do pacote `leituras-da-ia`.

use std::sync::Arc;

use serde_json::{Value, json};
use tempfile::TempDir;
use warden_ai::conversation::AiSymptom;
use warden_ai::tools::{AiPermissions, ToolOutput, ToolSource as _};
use warden_core::PackId;
use warden_launcher::outcome::Outcome;
use warden_launcher::session::{SESSION_SCHEMA, SessionDir, SessionRecord};
use warden_secrets::{SecretKind, SecretString};
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion};

use super::setup;
use crate::ai_tools::PackTools;
use crate::commands::ai::{
    AiPreview, AiPreviewRequest, AiSource, preview_impl, run_impl, start_impl,
};
use crate::commands::inventory::pack_root;
use crate::error::AppError;
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::templates::{Failure, no_network, uses_network};
use crate::state::AppState;

/// Os projetos dos mods: o primeiro pedido de completar a lista da IA.
const PROJECTS: (&str, &str) = ("GET", "/v2/projects");
/// As versões pelo ID: o segundo pedido da lista, e os nomes ao comparar versões do pack.
const VERSIONS: (&str, &str) = ("GET", "/v2/versions");
/// A página do mod.
const PROJECT: (&str, &str) = ("GET", "/v2/project/PROJ0000");
const ISSUES: (&str, &str) = ("GET", "/github/search/issues");
/// O provedor de IA.
const MODELS: (&str, &str) = ("GET", "/ia/v1beta/models");
const COUNT: (&str, &str) = (
    "POST",
    "/ia/v1beta/models/gemini-9.1-flash-lite:countTokens",
);
const GENERATE: (&str, &str) = (
    "POST",
    "/ia/v1beta/models/gemini-9.1-flash-lite:generateContent",
);
const CONFIG: &str = "config/jogo.toml";
const SESSION: &str = "2026-10-03_21-10-00";

fn answer(gate: &NetGate, (method, path): (&str, &str), body: &Value) {
    gate.answer(method, path, Answer::json(body));
}

/// Uma ferramenta, numa pergunta nova: nada lido antes.
async fn tool(
    state: Arc<AppState>,
    pack: PackId,
    name: &str,
    args: Value,
) -> Result<ToolOutput, String> {
    let root = pack_root(&state, pack).unwrap();
    PackTools::new(&state, pack, root, None)
        .call(name, &args)
        .await
}

/// O texto de todos os itens de uma ferramenta que não pode usar a rede.
async fn tool_without_network(
    gate: &NetGate,
    state: Arc<AppState>,
    pack: PackId,
    name: &'static str,
    args: Value,
) -> Result<String, Failure> {
    let output = no_network(gate, pack, tool(state, pack, name, args)).await?;
    let texts: Vec<String> = output
        .unwrap()
        .items
        .into_iter()
        .map(|item| item.text)
        .collect();
    Ok(texts.join("\n"))
}

/// Uma ferramenta que precisa da lista de mods, com os projetos presos no Modrinth.
async fn mod_list_case(name: &'static str, args: Value) -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let command = tool(Arc::clone(&state), pack, name, args);
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

pub(crate) async fn list_mods() -> Result<(), Failure> {
    mod_list_case("list_mods", json!({})).await
}

/// O segundo pedido da lista, comum a todas as ferramentas que a usam.
pub(crate) async fn list_mods_versions() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    answer(&gate, PROJECTS, &json!([]));
    let command = tool(Arc::clone(&state), pack, "list_mods", json!({}));
    uses_network(&state.locks, &gate, pack, VERSIONS, command).await
}

pub(crate) async fn get_mod_details() -> Result<(), Failure> {
    mod_list_case("get_mod_details", json!({ "mod_id": "mod-0" })).await
}

pub(crate) async fn get_mixin_report() -> Result<(), Failure> {
    mod_list_case("get_mixin_report", json!({ "mod_id": "mod-0" })).await
}

pub(crate) async fn get_dependents() -> Result<(), Failure> {
    mod_list_case("get_dependents", json!({ "mod_id": "mod-0" })).await
}

pub(crate) async fn why_in_pack() -> Result<(), Failure> {
    mod_list_case("why_in_pack", json!({ "mod_id": "mod-0" })).await
}

const ISSUE_SEARCH: &str = "NullPointerException";

pub(crate) async fn search_mod_issues() -> Result<(), Failure> {
    mod_list_case(
        "search_mod_issues",
        json!({ "mod_id": "mod-0", "query": ISSUE_SEARCH }),
    )
    .await
}

/// A busca com a lista de mods já respondida e o GitHub apontado para o portão.
async fn issues_case(route: (&str, &str), prepare: impl FnOnce(&NetGate)) -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    *state.ai.github.api.lock().unwrap() = Some(gate.url("/github"));
    answer(&gate, PROJECTS, &json!([]));
    answer(&gate, VERSIONS, &json!([]));
    prepare(&gate);
    let args = json!({ "mod_id": "mod-0", "query": ISSUE_SEARCH });
    let command = tool(Arc::clone(&state), pack, "search_mod_issues", args);
    uses_network(&state.locks, &gate, pack, route, command).await
}

pub(crate) async fn search_mod_issues_page() -> Result<(), Failure> {
    issues_case(PROJECT, |_| {}).await
}

pub(crate) async fn search_mod_issues_github() -> Result<(), Failure> {
    let mut project: Value = serde_json::from_str(include_str!(
        "../../../../../../crates/warden-modrinth/tests/fixtures/http/2026-10-04-project-sodium.json"
    ))
    .unwrap();
    project["id"] = json!("PROJ0000");
    project["slug"] = json!("mod-0");
    issues_case(ISSUES, |gate| answer(gate, PROJECT, &project)).await
}

/// Duas versões salvas do pack, com o mod em versões diferentes.
pub(crate) async fn diff_versions() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let root = pack_root(&state, pack).unwrap();
    let identity = Identity::for_pack("Autor", None);
    let when = Moment::now_utc();
    let repo = PackRepo::init(&root, InitialPoint::Created, &identity, when).unwrap();
    let file = root.join("mods/mod-0.pw.toml");
    let metafile = std::fs::read_to_string(&file).unwrap();
    for (version, installed) in [("1.0.0", "VERS0001"), ("1.1.0", "VERS0002")] {
        std::fs::write(&file, metafile.replace("VERS0000", installed)).unwrap();
        repo.save_version(&SaveVersion {
            version,
            tag_message: "",
            identity: &identity,
            when,
            mark_final: false,
        })
        .unwrap();
    }
    let args = json!({ "from": "1.0.0", "to": "1.1.0" });
    let command = tool(Arc::clone(&state), pack, "diff_versions", args);
    uses_network(&state.locks, &gate, pack, VERSIONS, command).await
}

/// A visão geral conta os itens pelo disco.
pub(crate) async fn get_pack_overview() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(2).await;
    let text = tool_without_network(&gate, state, pack, "get_pack_overview", json!({})).await?;
    assert!(text.contains("Itens: 2 mods"), "{text}");
    Ok(())
}

fn write_config(state: &AppState, pack: PackId) {
    let file = pack_root(state, pack).unwrap().join(CONFIG);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "limite = 128\n").unwrap();
}

pub(crate) async fn read_config() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    write_config(&state, pack);
    let args = json!({ "path": CONFIG });
    let text = tool_without_network(&gate, state, pack, "read_config", args).await?;
    assert_eq!(text, "limite = 128");
    Ok(())
}

pub(crate) async fn search_configs() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    write_config(&state, pack);
    let args = json!({ "query": "limite" });
    let text = tool_without_network(&gate, state, pack, "search_configs", args).await?;
    assert_eq!(text, "limite = 128");
    Ok(())
}

/// Um teste que travou, sem a análise guardada: a ferramenta lê o pack para analisar agora.
pub(crate) async fn get_session() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let dirs = warden_instance::InstanceDirs::for_pack(&state.paths, pack);
    std::fs::create_dir_all(&dirs.game_dir).unwrap();
    let dir = dirs.state_dir.join("sessions").join(SESSION);
    std::fs::create_dir_all(&dir).unwrap();
    let log = "[21:14:07] [main/ERROR]: java.lang.NoSuchMethodError: getPositionVec\n";
    std::fs::write(dir.join("output.log"), log).unwrap();
    let mut extra = serde_json::Map::new();
    extra.insert("startedAtMs".into(), json!(1_791_000_000_000_u64));
    let loader = warden_launcher::LoaderSpec::Fabric {
        version: "0.16.10".into(),
    };
    SessionDir::open(dir)
        .write_record(&SessionRecord {
            schema: SESSION_SCHEMA,
            started_at: "2026-10-03T21:10:00Z".into(),
            ended_at: "2026-10-03T21:14:07Z".into(),
            duration_ms: 247_000,
            outcome: Outcome::Crashed,
            exit_code: Some(-1),
            pack_version: None,
            game: warden_launcher::GameSpec::new("1.20.1", loader).unwrap(),
            java_major: 17,
            artifacts: warden_launcher::outcome::CrashArtifacts::default(),
            extra,
        })
        .unwrap();
    let args = json!({ "session_id": SESSION });
    let text = tool_without_network(&gate, state, pack, "get_session", args).await?;
    assert!(text.contains("Análise do Warden: causa"), "{text}");
    Ok(())
}

/// Um pack com a chave do Gemini e o provedor no portão, com os modelos respondidos.
async fn with_provider() -> (TempDir, NetGate, Arc<AppState>, PackId) {
    let (dir, gate, state, pack) = setup(1).await;
    *state.ai.base_url.lock().unwrap() = Some(gate.url("/ia"));
    let key = SecretString::from("chave-de-teste");
    state.secrets.set(SecretKind::Gemini, &key).unwrap();
    let models = json!({ "models": [{
        "name": "models/gemini-9.1-flash-lite",
        "supportedGenerationMethods": ["generateContent"]
    }] });
    answer(&gate, MODELS, &models);
    (dir, gate, state, pack)
}

async fn preview(state: Arc<AppState>, pack: PackId) -> Result<AiPreview, AppError> {
    let request = AiPreviewRequest {
        symptom: AiSymptom::Other,
        source: AiSource::PackOnly,
        note: None,
        mode: None,
    };
    preview_impl(&state, pack, request).await
}

pub(crate) async fn conversation_preview_models() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = with_provider().await;
    gate.hold(MODELS.0, MODELS.1);
    let command = preview(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, MODELS, command).await
}

/// A contagem de tokens, entre a visão geral e o retrato do pack.
pub(crate) async fn conversation_preview_tokens() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = with_provider().await;
    let command = preview(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, COUNT, command).await
}

/// A resposta a uma conversa nova, com esta rota presa. O modelo conclui sem consultar nada.
async fn run_case(held: (&str, &str)) -> Result<(), Failure> {
    let (_dir, gate, state, pack) = with_provider().await;
    answer(&gate, COUNT, &json!({ "totalTokens": 100 }));
    let ready = preview(Arc::clone(&state), pack).await.unwrap();
    let permissions = AiPermissions::default();
    let id = start_impl(&state, pack, &ready.preview_id, permissions).unwrap();
    let conclusion = json!({
        "resumo": "Sem dados para concluir nada agora.",
        "semConclusao": true, "propostas": [], "achados": []
    });
    let reply = json!({
        "candidates": [{ "finishReason": "STOP", "content": { "role": "model", "parts": [{
            "functionCall": { "name": "responder", "args": conclusion, "id": "call_0" },
            "thoughtSignature": "c2ln"
        }] } }],
        "usageMetadata": { "promptTokenCount": 100, "candidatesTokenCount": 10 }
    });
    answer(&gate, GENERATE, &reply);
    gate.hold(held.0, held.1);
    let command = {
        let state = Arc::clone(&state);
        async move { run_impl(&state, pack, &id, Arc::new(|_, _| {})).await }
    };
    uses_network(&state.locks, &gate, pack, held, command).await
}

pub(crate) async fn conversation_run_tokens() -> Result<(), Failure> {
    run_case(COUNT).await
}

pub(crate) async fn conversation_run_reply() -> Result<(), Failure> {
    run_case(GENERATE).await
}

/// A conferência dos mods citados na resposta usa a lista de mods.
pub(crate) async fn conversation_run_cited_mods() -> Result<(), Failure> {
    run_case(PROJECTS).await
}

mod tests {
    #[tokio::test]
    async fn conversation_preview_models() {
        super::conversation_preview_models().await.unwrap();
    }

    #[tokio::test]
    async fn conversation_preview_tokens() {
        super::conversation_preview_tokens().await.unwrap();
    }

    #[tokio::test]
    async fn conversation_run_tokens() {
        super::conversation_run_tokens().await.unwrap();
    }

    #[tokio::test]
    async fn conversation_run_reply() {
        super::conversation_run_reply().await.unwrap();
    }

    #[tokio::test]
    async fn conversation_run_cited_mods() {
        super::conversation_run_cited_mods().await.unwrap();
    }

    #[tokio::test]
    async fn diff_versions() {
        super::diff_versions().await.unwrap();
    }

    #[tokio::test]
    async fn get_dependents() {
        super::get_dependents().await.unwrap();
    }

    #[tokio::test]
    async fn get_mixin_report() {
        super::get_mixin_report().await.unwrap();
    }

    #[tokio::test]
    async fn get_mod_details() {
        super::get_mod_details().await.unwrap();
    }

    #[tokio::test]
    async fn get_pack_overview() {
        super::get_pack_overview().await.unwrap();
    }

    #[tokio::test]
    async fn get_session() {
        super::get_session().await.unwrap();
    }

    #[tokio::test]
    async fn list_mods() {
        super::list_mods().await.unwrap();
    }

    #[tokio::test]
    async fn list_mods_versions() {
        super::list_mods_versions().await.unwrap();
    }

    #[tokio::test]
    async fn read_config() {
        super::read_config().await.unwrap();
    }

    #[tokio::test]
    async fn search_configs() {
        super::search_configs().await.unwrap();
    }

    #[tokio::test]
    async fn search_mod_issues() {
        super::search_mod_issues().await.unwrap();
    }

    #[tokio::test]
    async fn search_mod_issues_page() {
        super::search_mod_issues_page().await.unwrap();
    }

    #[tokio::test]
    async fn search_mod_issues_github() {
        super::search_mod_issues_github().await.unwrap();
    }

    #[tokio::test]
    async fn why_in_pack() {
        super::why_in_pack().await.unwrap();
    }
}
