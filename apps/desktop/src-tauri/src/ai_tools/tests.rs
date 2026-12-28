//! Testes das ferramentas e dos comandos da IA sobre um pack de verdade numa pasta temporária,
//! com um Gemini simulado (`wiremock`): o texto inicial redigido e byte a byte o enviado
//! (CA-T14-03 e CA-T14-04), cancelar sem rede (CA-T14-05), o log do computador com a conversa
//! guardada fora da pasta do pack e de volta depois de reabrir o app (CA-T14-06), o aviso de pack
//! mudado e apagar (CA-T14-15), a redação das perguntas de seguimento e do que a pessoa contou,
//! e o testador da chave. Os auxiliares (`setup`, o Gemini
//! simulado, `folder_hash`) também servem aos testes das propostas da D-14.

// Os roteiros do simulado são `match` pelo número da requisição, como nos da `warden-ai`.
#![allow(clippy::single_match_else)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use warden_ai::conversation::{AiSymptom, ConversationOrigin, ConversationStore};
use warden_ai::engine::push_question;
use warden_ai::evidence::ClaimStatus;
use warden_ai::providers::{AiProvider, SearchMode};
use warden_ai::tools::{AiPermissions, ToolSource as _};
use warden_core::PackId;
use warden_project::registry::PackRecord;
use warden_secrets::{SecretKind, SecretString};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::PackTools;
use crate::commands::ai::{
    AiConversationState, AiPreview, AiPreviewRequest, AiSource, GeminiKeyTester, delete_impl,
    get_impl, list_impl, list_with, preview_impl, provider_set_impl, remember_pick, run_impl,
    send_impl, settings_view, start_impl,
};
use crate::commands::secrets::SecretTester as _;
use crate::state::AppState;
use crate::state::tests::test_state;

const KEY: &str = "AIza-chave-de-teste-do-simulado-0123456789";

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn metafile(name: &str, version: &str) -> String {
    format!(
        "name = \"{name}\"\nfilename = \"{name}-{version}.jar\"\nside = \"both\"\n\n[download]\nurl = \"https://example.com/{name}-{version}.jar\"\nhash-format = \"sha1\"\nhash = \"{}\"\n",
        sha256(name.as_bytes()).get(..40).unwrap_or_default()
    )
}

/// Um pack Fabric com três mods e uma config.
fn write_pack(root: &Path, versions: [&str; 3]) {
    fs::create_dir_all(root.join("mods")).unwrap();
    fs::create_dir_all(root.join("config")).unwrap();
    let mut index = warden_packwiz::PackIndex::default();
    for (name, version) in ["create", "railways", "flywheel"].into_iter().zip(versions) {
        let text = metafile(name, version);
        let file = format!("mods/{name}.pw.toml");
        fs::write(root.join(&file), &text).unwrap();
        index.files.push(warden_packwiz::IndexEntry::new(
            &file,
            &sha256(text.as_bytes()),
        ));
    }
    let config = "[trains]\nmaxAssemblyLength = 128\n";
    fs::write(root.join("config/create-common.toml"), config).unwrap();
    index.files.push(warden_packwiz::IndexEntry::new(
        "config/create-common.toml",
        &sha256(config.as_bytes()),
    ));
    fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
    let mut manifest = warden_packwiz::PackManifest::new("Vale D04", "1.20.1");
    manifest
        .versions
        .get_or_insert_with(BTreeMap::new)
        .insert("fabric".into(), "0.16.10".into());
    fs::write(root.join("pack.toml"), manifest.to_toml_string()).unwrap();
}

/// Resumo de todos os arquivos da pasta (caminho e conteúdo).
pub(in crate::ai_tools) fn folder_hash(root: &Path) -> String {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut entries: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
        entries.sort_by_key(fs::DirEntry::path);
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push((path.clone(), fs::read(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(root, &mut files);
    let mut hasher = Sha256::new();
    for (path, bytes) in files {
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update(&bytes);
    }
    hex::encode(hasher.finalize())
}

fn register(state: &AppState, root: &Path) -> PackId {
    let record = PackRecord {
        id: PackId::new(),
        name: "Vale D04".into(),
        path: root.to_path_buf(),
        last_test: None,
        extra: BTreeMap::new(),
    };
    let id = record.id;
    state.packs.insert(record).unwrap();
    id
}

/// O que o roteiro devolve a cada `generateContent`.
pub(in crate::ai_tools) type Script = Box<dyn Fn(usize, &Value) -> Value + Send + Sync>;

/// Gemini simulado: `models.list`, `countTokens` e `generateContent` por roteiro, anotando o
/// corpo de cada requisição como chegou.
struct Gemini {
    seen: Arc<Mutex<Vec<(String, String)>>>,
    script: Script,
    count: Mutex<usize>,
    /// Quanto o `generateContent` demora para responder.
    delay: Arc<Mutex<Duration>>,
}

impl Respond for Gemini {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let url = request.url.path().to_owned();
        let body = String::from_utf8_lossy(&request.body).into_owned();
        self.seen.lock().unwrap().push((url.clone(), body.clone()));
        if request
            .headers
            .get("x-goog-api-key")
            .and_then(|v| v.to_str().ok())
            != Some(KEY)
        {
            return ResponseTemplate::new(400).set_body_json(json!({"error": {"code": 400,
                "status": "INVALID_ARGUMENT", "details": [{"reason": "API_KEY_INVALID"}]}}));
        }
        if request.method.as_str() == "GET" {
            return ResponseTemplate::new(200).set_body_json(json!({ "models": [
                { "name": "models/gemini-9.1-flash-lite", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-9.0-flash-lite", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/gemini-9.2-flash-preview", "supportedGenerationMethods": ["generateContent"] }
            ]}));
        }
        if url.ends_with(":countTokens") {
            return ResponseTemplate::new(200).set_body_json(json!({ "totalTokens": 1552 }));
        }
        let parsed: Value = serde_json::from_str(&body).unwrap();
        let mut count = self.count.lock().unwrap();
        let reply = (self.script)(*count, &parsed);
        *count += 1;
        ResponseTemplate::new(200)
            .set_body_json(reply)
            .set_delay(*self.delay.lock().unwrap())
    }
}

pub(in crate::ai_tools) fn calls(list: &[(&str, Value)]) -> Value {
    let parts: Vec<Value> = list
        .iter()
        .enumerate()
        .map(|(i, (name, args))| {
            let mut part = json!({ "functionCall": { "name": name, "args": args, "id": format!("call_{name}_{i}") } });
            if i == 0 {
                part["thoughtSignature"] = json!("c2ln");
            }
            part
        })
        .collect();
    json!({ "candidates": [{ "content": { "role": "model", "parts": parts }, "finishReason": "STOP" }],
            "usageMetadata": { "promptTokenCount": 2000, "candidatesTokenCount": 40 } })
}

/// A última `functionResponse` de um item da requisição: o primeiro `texto` devolvido.
fn first_text(request: &Value) -> (String, String) {
    let contents = request["contents"].as_array().unwrap();
    let item = &contents.last().unwrap()["parts"][0]["functionResponse"]["response"]["itens"][0];
    (
        item["id"].as_str().unwrap().to_owned(),
        item["texto"].as_str().unwrap().to_owned(),
    )
}

pub(in crate::ai_tools) struct Setup {
    pub(in crate::ai_tools) dir: tempfile::TempDir,
    pub(in crate::ai_tools) data: PathBuf,
    pub(in crate::ai_tools) root: PathBuf,
    pub(in crate::ai_tools) state: AppState,
    pub(in crate::ai_tools) pack: PackId,
    pub(in crate::ai_tools) server: MockServer,
    pub(in crate::ai_tools) seen: Arc<Mutex<Vec<(String, String)>>>,
    delay: Arc<Mutex<Duration>>,
}

pub(in crate::ai_tools) async fn setup(script: Script) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("dados");
    let state = test_state(&data);
    let root = dir.path().join("pack");
    write_pack(&root, ["6.0.4", "1.6.4", "1.0.2"]);
    let pack = register(&state, &root);
    state
        .secrets
        .set(SecretKind::Gemini, &SecretString::from(KEY))
        .unwrap();
    let server = MockServer::start().await;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let delay = Arc::new(Mutex::new(Duration::ZERO));
    Mock::given(wiremock::matchers::any())
        .respond_with(Gemini {
            seen: Arc::clone(&seen),
            script,
            count: Mutex::new(0),
            delay: Arc::clone(&delay),
        })
        .mount(&server)
        .await;
    *state.ai.base_url.lock().unwrap() = Some(server.uri());
    Setup {
        dir,
        data,
        root,
        state,
        pack,
        server,
        seen,
        delay,
    }
}

pub(in crate::ai_tools) fn noop() -> crate::commands::ai::Notify {
    Arc::new(|_, _| {})
}

fn generated(seen: &Arc<Mutex<Vec<(String, String)>>>) -> Vec<String> {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|(url, _)| url.ends_with(":generateContent"))
        .map(|(_, body)| body.clone())
        .collect()
}

#[tokio::test]
async fn ca_t14_05_consentimento_sem_nada_do_pack_e_cancelar_sem_rede() {
    let setup = setup(Box::new(|_, _| unreachable!("nada pode ir à IA"))).await;
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::CrashOnStart,
            source: AiSource::PackOnly,
            note: Some("trava quando entro no Nether".into()),
            mode: None,
        },
    )
    .await
    .unwrap();
    // O modelo padrão vem do models.list: o Flash-Lite estável mais novo.
    assert_eq!(preview.model, "gemini-9.1-flash-lite");
    assert!(preview.text.contains("Vale D04"));
    assert!(preview.text.contains("trava quando entro no Nether"));
    assert_eq!(preview.bytes, preview.text.len() as u64);
    assert_eq!(
        preview.estimated_tokens,
        Some(1552 + (preview.text.len() as u64).div_ceil(4))
    );
    // Cancelar = não chamar o start: nenhum generateContent, e nada do pack saiu.
    assert!(generated(&setup.seen).is_empty());
    for (_, body) in setup.seen.lock().unwrap().iter() {
        assert!(!body.contains("Vale D04"), "{body}");
        assert!(!body.contains("Nether"), "{body}");
    }
    assert!(list_impl(&setup.state, setup.pack).unwrap().is_empty());
}

#[tokio::test]
async fn ca_t14_03_texto_inicial_e_blocos_sao_o_que_saiu() {
    let setup = setup(Box::new(|n, request| match n {
        0 => calls(&[
            ("list_mods", json!({})),
            ("read_config", json!({ "path": "config/create-common.toml" })),
        ]),
        _ => {
            let (id, text) = first_text(request);
            calls(&[(
                "responder",
                json!({ "resumo": "O pack tem o Create e a config de trens.", "semConclusao": false, "propostas": [],
                    "achados": [{ "afirmacao": "A config de trens existe.", "mods": ["create"], "confianca": "baixa",
                        "evidencias": [{ "id": id, "citacao": text }] }] }),
            )])
        }
    }))
    .await;
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::PackOnly,
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    // A prévia é de uso único.
    assert!(
        start_impl(
            &setup.state,
            setup.pack,
            &preview.preview_id,
            AiPermissions::default()
        )
        .is_err()
    );
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();

    let sent = generated(&setup.seen);
    let first: Value = serde_json::from_str(&sent[0]).unwrap();
    assert_eq!(first["contents"][0]["parts"][0]["text"], preview.text);
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.turns[0].question, preview.text);
    assert_eq!(view.turns[0].steps.len(), 2);
    for step in &view.turns[0].steps {
        assert!(sent[1].contains(&step.sent), "{}", step.sent);
    }
    assert!(
        view.turns[0].steps[1]
            .sent
            .contains("maxAssemblyLength = 128")
    );
    let answer = view.turns[0].answer.as_ref().unwrap();
    assert_eq!(answer.checked.claims[0].status, ClaimStatus::Verified);
    assert_eq!(answer.checked.mods[0].path, "mods/create.pw.toml");
    assert_eq!(view.initial_tokens, Some(1552));
    assert_eq!(view.summary.state, AiConversationState::Answered);
    assert!(!view.pack_changes.any());
}

#[tokio::test]
async fn ca_t14_06_log_do_computador_redigido_fora_do_pack_e_de_volta_ao_reabrir() {
    let setup = setup(Box::new(|n, request| match n {
        0 => calls(&[(
            "search_log",
            json!({ "session_id": "arquivo", "query": "NoSuchMethodError" }),
        )]),
        _ => {
            let (id, text) = first_text(request);
            calls(&[(
                "responder",
                json!({ "resumo": "O Rails 1.6.4 não funciona com o Create 6.", "semConclusao": false, "propostas": [],
                    "achados": [{ "afirmacao": "O mixin do Rails quebra.", "mods": ["railways"], "confianca": "alta",
                        "evidencias": [{ "id": id, "citacao": text }] }] }),
            )])
        }
    }))
    .await;
    let log = setup.dir.path().join("crash-escolhido.txt");
    fs::write(
        &log,
        "[21:10:02] [main/INFO]: --gameDir C:\\Users\\Maria\\AppData\\Roaming\\x --username Jogador\n\
         [21:11:41] [Server thread/INFO]: Jogador joined the game from 192.168.0.42\n\
         [21:12:00] [main/INFO]: chave $2a$10$abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0\n\
         [21:14:07] [Server thread/ERROR]: java.lang.NoSuchMethodError: getPositionVec em C:\\Users\\Maria\\mods\n",
    )
    .unwrap();
    let before = folder_hash(&setup.root);
    let pick = remember_pick(&setup.state, log).unwrap();
    assert_eq!(pick.file_name, "crash-escolhido.txt");
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::CrashInWorld,
            source: AiSource::LocalFile { token: pick.token },
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    // CA-T14-04: nada pessoal no texto mostrado (e enviado).
    for secret in ["Maria", "192.168.0.42", "$2a$10$", "Jogador"] {
        assert!(
            !preview.text.contains(secret),
            "{secret} vazou: {}",
            preview.text
        );
    }
    assert!(preview.text.contains("NoSuchMethodError"));
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let everything: String = setup
        .seen
        .lock()
        .unwrap()
        .iter()
        .map(|(_, body)| body.clone())
        .collect();
    for secret in ["Maria", "192.168.0.42", "$2a$10$abc", "Jogador"] {
        assert!(!everything.contains(secret), "{secret} foi enviado");
    }
    // A pasta do pack não mudou; a conversa está nos dados do Warden.
    assert_eq!(folder_hash(&setup.root), before);
    let file = setup
        .state
        .paths
        .ai_dir(setup.pack)
        .join(format!("{id}.json"));
    assert!(file.starts_with(&setup.data));
    assert!(file.is_file());

    // "Reiniciar o app": outro estado na mesma pasta de dados.
    let reopened = test_state(&setup.data);
    let list = list_impl(&reopened, setup.pack).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, id);
    assert!(
        matches!(&list[0].origin, ConversationOrigin::LocalFile { file_name } if file_name == "crash-escolhido.txt")
    );
    assert_eq!(list[0].title.as_deref(), Some("O mixin do Rails quebra."));
    let view = get_impl(&reopened, setup.pack, &id).await.unwrap();
    assert_eq!(
        view.turns[0].answer.as_ref().unwrap().checked.claims[0].status,
        ClaimStatus::Verified
    );
    drop(setup.server);
}

#[tokio::test]
async fn ca_t14_15_pack_mudado_e_apagar_a_conversa() {
    let setup = setup(Box::new(|_, _| {
        calls(&[(
            "responder",
            json!({ "resumo": "Sem dados para concluir nada agora.", "semConclusao": true, "propostas": [], "achados": [] }),
        )])
    }))
    .await;
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Slow,
            source: AiSource::PackOnly,
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    // Os 3 mods atualizados.
    write_pack(&setup.root, ["6.0.5", "1.6.7", "1.0.3"]);
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.pack_changes.updated, 3);
    assert!(view.pack_changes.any());
    // Apagar remove o arquivo.
    let file = setup
        .state
        .paths
        .ai_dir(setup.pack)
        .join(format!("{id}.json"));
    assert!(file.is_file());
    delete_impl(&setup.state, setup.pack, &id).unwrap();
    assert!(!file.exists());
    assert!(list_impl(&setup.state, setup.pack).unwrap().is_empty());
    assert!(get_impl(&setup.state, setup.pack, &id).await.is_err());
}

#[tokio::test]
async fn apagar_enquanto_a_ia_responde_nao_traz_o_arquivo_de_volta() {
    // CA-T14-15: apagar remove o arquivo, mesmo com a IA no meio de uma requisição (o laço
    // cancelado não pode gravar a conversa de novo).
    let setup = setup(Box::new(|_, _| {
        calls(&[(
            "responder",
            json!({ "resumo": "Sem dados para concluir nada agora.", "semConclusao": true, "propostas": [], "achados": [] }),
        )])
    }))
    .await;
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Slow,
            source: AiSource::PackOnly,
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    *setup.delay.lock().unwrap() = Duration::from_secs(30);
    let file = setup
        .state
        .paths
        .ai_dir(setup.pack)
        .join(format!("{id}.json"));
    let delete = async {
        // Espera a requisição chegar ao Google (simulado) e apaga no meio dela.
        while generated(&setup.seen).is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        delete_impl(&setup.state, setup.pack, &id).unwrap();
    };
    let (run, ()) = tokio::join!(run_impl(&setup.state, setup.pack, &id, noop()), delete);
    assert!(run.is_err(), "cancelada");
    assert!(
        !file.exists(),
        "o arquivo da conversa voltou depois de apagar"
    );
    assert!(list_impl(&setup.state, setup.pack).unwrap().is_empty());
}

/// pb-26: a conversa é marcada como ocupada **antes** de ser lida; apagá-la no instante em que
/// a resposta começa não a traz de volta.
#[tokio::test]
async fn apagar_entre_a_leitura_e_a_resposta_nao_traz_a_conversa_de_volta() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Slow,
            source: AiSource::PackOnly,
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    let file = setup
        .state
        .paths
        .ai_dir(setup.pack)
        .join(format!("{id}.json"));
    let (loaded, resume) = pause_after_load(&setup.state);
    let delete = async {
        loaded.await.unwrap();
        delete_impl(&setup.state, setup.pack, &id).unwrap();
        resume.send(()).unwrap();
    };
    let (run, ()) = tokio::join!(run_impl(&setup.state, setup.pack, &id, noop()), delete);
    assert!(
        !file.exists(),
        "o arquivo da conversa voltou depois de apagar"
    );
    assert!(run.is_err(), "cancelada: {run:?}");
    assert!(list_impl(&setup.state, setup.pack).unwrap().is_empty());
}

/// Arma o gancho que para quem vai responder logo depois de ler a conversa: devolve o aviso de
/// que leu e a ordem de seguir.
pub(in crate::ai_tools) fn pause_after_load(
    state: &AppState,
) -> (
    tokio::sync::oneshot::Receiver<()>,
    tokio::sync::oneshot::Sender<()>,
) {
    let (loaded, on_loaded) = tokio::sync::oneshot::channel();
    let (resume, on_resume) = tokio::sync::oneshot::channel();
    *state.ai.after_load.lock().unwrap() = Some((loaded, on_resume));
    (on_loaded, resume)
}

/// Uma sessão que travou, com o log dado.
fn session_with_log(setup: &Setup, log: &str) -> String {
    let session = crashed_session(&setup.state, setup.pack);
    fs::write(session_folder(setup, &session).join("output.log"), log).unwrap();
    session
}

/// pb-27: o nome que só o log da sessão revela some também da pergunta de seguimento, gravada e
/// enviada.
#[tokio::test]
async fn pergunta_de_seguimento_esconde_o_nome_que_so_o_log_da_sessao_revela() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    set_player_name(&setup.state, "Jogador");
    let session = session_with_log(&setup, OTHER_PLAYER_LOG);
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::Session {
                session_id: session,
            },
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();

    send_impl(
        &setup.state,
        setup.pack,
        &id,
        "por que o Outro_Nome cai?",
        None,
    )
    .unwrap();
    let written = saved_without_learned_names(&setup, &id);
    assert!(!written.contains("Outro_Nome"), "{written}");
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let sent = generated(&setup.seen);
    assert_eq!(last_user_text(&sent[1]), "por que o <jogador> cai?");

    // Uma pergunta que uma versão anterior gravou sem isso é limpa antes de ir à IA.
    let store = ConversationStore::new(setup.state.paths.ai_dir(setup.pack));
    let mut old = store.load(&id).unwrap();
    push_question(&mut old, "e o Outro_Nome de novo?".to_owned());
    store.save(&old).unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let sent = generated(&setup.seen);
    assert!(!sent[2].contains("Outro_Nome"), "{}", sent[2]);
    assert!(!saved_without_learned_names(&setup, &id).contains("Outro_Nome"));
}

#[tokio::test]
async fn pergunta_nova_so_depois_da_resposta() {
    let setup = setup(Box::new(|_, _| {
        calls(&[(
            "responder",
            json!({ "resumo": "Sem dados para concluir nada agora.", "semConclusao": true, "propostas": [], "achados": [] }),
        )])
    }))
    .await;
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::PackOnly,
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    // Ainda sem resposta: não dá para perguntar outra coisa.
    assert!(send_impl(&setup.state, setup.pack, &id, "e agora?", None).is_err());
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    assert!(send_impl(&setup.state, setup.pack, &id, "   ", None).is_err());
    send_impl(
        &setup.state,
        setup.pack,
        &id,
        "E se eu tirar o Create?",
        None,
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.turns.len(), 2);
    assert_eq!(view.turns[1].question, "E se eu tirar o Create?");
    assert_eq!(generated(&setup.seen).len(), 2);
}

/// Dois envios ao mesmo tempo na mesma conversa: o primeiro está gravando (preso em
/// `hold_files`) quando o segundo chega. `running` diz se a conversa está marcada como ocupada;
/// `meanwhile` roda com o primeiro ainda preso.
pub(in crate::ai_tools) fn two_sends_at_once(
    state: &AppState,
    running: impl Fn() -> bool,
    send: impl Fn(&str) -> Result<(), crate::error::AppError> + Sync,
    meanwhile: impl FnOnce(),
) {
    let files = state.ai.hold_files();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| send("E a primeira?"));
        while !running() {
            assert!(
                !first.is_finished(),
                "a pergunta foi gravada sem marcar a conversa como ocupada"
            );
            std::thread::yield_now();
        }
        let refused = send("E a segunda?").unwrap_err();
        assert_eq!(
            code_of(&refused),
            json!({ "domain": "ai", "code": "CONVERSATION_BUSY" })
        );
        meanwhile();
        drop(files);
        first.join().unwrap().unwrap();
    });
    assert!(!running(), "a conversa ficou marcada como ocupada");
}

/// Os comandos rodam em paralelo: de dois envios, um entra e o outro é recusado, e uma decisão
/// de proposta não grava por cima da pergunta.
#[tokio::test]
async fn dois_envios_ao_mesmo_tempo_um_entra_e_o_outro_e_recusado() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    let id = answered(&setup, None).await;
    two_sends_at_once(
        &setup.state,
        || list_impl(&setup.state, setup.pack).unwrap()[0].state == AiConversationState::Running,
        |text| send_impl(&setup.state, setup.pack, &id, text, None),
        || {
            let refused =
                super::proposals::discard(&setup.state, setup.pack, &id, "qualquer").unwrap_err();
            assert_eq!(
                code_of(&refused),
                json!({ "domain": "ai", "code": "CONVERSATION_BUSY" })
            );
        },
    );
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.turns.len(), 2);
    assert_eq!(view.turns[1].question, "E a primeira?");
}

/// O Tauri roda comando síncrono na thread da janela: quem grava conversa vai para
/// `spawn_blocking`, por `off_window_thread`.
#[test]
fn comandos_que_gravam_conversa_saem_da_thread_da_janela() {
    let sources = [
        include_str!("../commands/ai.rs"),
        include_str!("../commands/ai_proposals.rs"),
    ]
    .concat();
    let on_window_thread: Vec<&str> = [
        "ai_conversation_start",
        "ai_conversation_send",
        "ai_conversation_delete",
        "ai_standalone_start",
        "ai_standalone_send",
        "ai_standalone_delete",
        "ai_proposal_discard",
    ]
    .into_iter()
    .filter(|name| {
        let (_, rest) = sources.split_once(&format!("fn {name}(")).unwrap();
        let (body, _) = rest.split_once("\n}").unwrap();
        !sources.contains(&format!("async fn {name}(")) || !body.contains("off_window_thread(")
    })
    .collect();
    assert!(on_window_thread.is_empty(), "{on_window_thread:?}");
}

/// Uma pergunta com tudo o que a redação tira: usuário do Windows, IP, jogador, e-mail, um
/// formato conhecido de chave e o valor real da chave do cofre.
pub(in crate::ai_tools) const PERSONAL_QUESTION: &str = "O Steve_42 caiu do 203.0.113.77, a pasta é \
     C:\\Users\\Maria\\mods, o e-mail é maria@exemplo.com, a config tem \
     $2a$10$abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0 e a minha chave é \
     AIza-chave-de-teste-do-simulado-0123456789. Por que trava?";
const PERSONAL_DATA: [&str; 6] = [
    "Steve_42",
    "203.0.113.77",
    "Maria",
    "maria@exemplo.com",
    "$2a$10$abc",
    KEY,
];

/// Um log em que só a primeira linha, sem erro, diz o nome do jogador.
pub(in crate::ai_tools) const OTHER_PLAYER_LOG: &str = "[21:10:02] [main/INFO]: Setting user: Outro_Nome\n\
     [21:14:07] [main/ERROR]: java.lang.NoSuchMethodError: getPositionVec\n";
pub(in crate::ai_tools) const OTHER_PLAYER_NOTE: &str = "o Outro_Nome caiu";
pub(in crate::ai_tools) const OTHER_PLAYER_CLEAN: &str = "o <jogador> caiu";

/// Um log e uma nota que citam um jogador chamado `jogador`.
pub(in crate::ai_tools) const MARKER_LOG: &str = "[21:14:07] [main/ERROR]: jogador caiu\n";
pub(in crate::ai_tools) const MARKER_NOTE: &str = "o jogador não volta";
pub(in crate::ai_tools) const MARKER_CLEAN: &str = "o <jogador> não volta";

/// Nenhum dado de [`PERSONAL_QUESTION`] aparece em `text`.
pub(in crate::ai_tools) fn assert_clean(what: &str, text: &str) {
    for secret in PERSONAL_DATA {
        assert!(!text.contains(secret), "{secret} aparece em {what}: {text}");
    }
}

/// [`PERSONAL_QUESTION`] virou a mesma pergunta com os marcadores.
pub(in crate::ai_tools) fn assert_markers(question: &str) {
    for marker in [
        "O <jogador> caiu do <ip>",
        "C:\\Users\\<usuário>\\mods",
        "<email>",
        "a config tem <segredo>",
        "Por que trava?",
    ] {
        assert!(question.contains(marker), "falta {marker}: {question}");
    }
}

/// O texto da última mensagem de usuário de um pedido ao Gemini.
pub(in crate::ai_tools) fn last_user_text(body: &str) -> String {
    let request: Value = serde_json::from_str(body).unwrap();
    request["contents"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .filter(|content| content["role"] == "user")
        .find_map(|content| content["parts"][0]["text"].as_str())
        .unwrap()
        .to_owned()
}

pub(in crate::ai_tools) fn set_player(state: &AppState) {
    set_player_name(state, "Steve_42");
}

pub(in crate::ai_tools) fn set_player_name(state: &AppState, name: &str) {
    state
        .settings
        .update(crate::settings::SettingsPatch {
            player_name: Some(name.into()),
            ..Default::default()
        })
        .unwrap();
}

/// Uma conversa só sobre o pack, já respondida.
async fn answered(setup: &Setup, note: Option<&str>) -> String {
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::PackOnly,
            note: note.map(ToOwned::to_owned),
            mode: None,
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    id
}

fn saved(setup: &Setup, id: &str) -> String {
    let dir = setup.state.paths.ai_dir(setup.pack);
    fs::read_to_string(dir.join(format!("{id}.json"))).unwrap()
}

/// O arquivo da conversa sem o campo que guarda, só no computador, os nomes que o log revela.
fn saved_without_learned_names(setup: &Setup, id: &str) -> String {
    let mut file: Value = serde_json::from_str(&saved(setup, id)).unwrap();
    file.as_object_mut().unwrap().remove("learnedNames");
    file.to_string()
}

/// O log da sessão é apagado com o tempo (ficam as últimas), e o nome que só ele revelava
/// continua escondido nas perguntas: a conversa o guarda, no computador.
#[tokio::test]
async fn sem_o_log_da_sessao_o_nome_que_ele_revelava_continua_escondido() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    set_player_name(&setup.state, "Jogador");
    let session = session_with_log(&setup, OTHER_PLAYER_LOG);
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::Session {
                session_id: session.clone(),
            },
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    fs::remove_dir_all(session_folder(&setup, &session)).unwrap();

    send_impl(
        &setup.state,
        setup.pack,
        &id,
        "por que o Outro_Nome cai?",
        None,
    )
    .unwrap();
    let written = saved_without_learned_names(&setup, &id);
    assert!(!written.contains("Outro_Nome"), "{written}");
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let sent = generated(&setup.seen);
    assert_eq!(last_user_text(&sent[1]), "por que o <jogador> cai?");
    assert!(!sent[1].contains("Outro_Nome"), "{}", sent[1]);

    // A tela também redige, sem o log, uma pergunta gravada sem isso.
    let store = ConversationStore::new(setup.state.paths.ai_dir(setup.pack));
    let mut old = store.load(&id).unwrap();
    push_question(&mut old, "e o Outro_Nome de novo?".to_owned());
    store.save(&old).unwrap();
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.turns[2].question, "e o <jogador> de novo?");
}

#[tokio::test]
async fn pergunta_de_seguimento_vai_e_fica_guardada_sem_dados_pessoais() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    set_player(&setup.state);
    let id = answered(&setup, None).await;
    send_impl(&setup.state, setup.pack, &id, PERSONAL_QUESTION, None).unwrap();
    // Já limpa no arquivo, antes de qualquer envio.
    assert_clean("o arquivo antes do envio", &saved(&setup, &id));
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let sent = generated(&setup.seen);
    assert_eq!(sent.len(), 2);
    assert_clean("o pedido à IA", &sent[1]);
    assert_clean("o arquivo da conversa", &saved(&setup, &id));
    // O que a tela mostra é o que foi enviado.
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_markers(&view.turns[1].question);
    assert_eq!(view.turns[1].question, last_user_text(&sent[1]));
}

/// Uma versão anterior do Warden gravava as perguntas de seguimento sem a redação, e o
/// histórico inteiro vai em cada pedido.
#[tokio::test]
async fn pergunta_antiga_gravada_crua_e_limpa_antes_de_ir_a_ia() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    set_player(&setup.state);
    let id = answered(&setup, None).await;
    let store = ConversationStore::new(setup.state.paths.ai_dir(setup.pack));
    let mut old = store.load(&id).unwrap();
    let initial = old.turns[0].question.clone();
    push_question(&mut old, PERSONAL_QUESTION.to_owned());
    store.save(&old).unwrap();

    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    send_impl(&setup.state, setup.pack, &id, "E agora?", None).unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let sent = generated(&setup.seen);
    assert_eq!(sent.len(), 3);
    assert_clean("a pergunta pendente", &sent[1]);
    assert_clean("o histórico reenviado", &sent[2]);
    assert_clean("o arquivo da conversa", &saved(&setup, &id));
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(
        view.turns[0].question, initial,
        "o texto do consentimento não muda"
    );
    assert_eq!(view.turns[1].question, last_user_text(&sent[1]));
    assert_eq!(view.turns[2].question, "E agora?");
}

/// O nome do jogador é a palavra do próprio marcador: a limpeza de cada execução não pode mexer
/// de novo no que já saiu redigido.
#[tokio::test]
async fn pergunta_ja_redigida_nao_muda_nas_execucoes_seguintes() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    set_player_name(&setup.state, "jogador");
    let id = answered(&setup, None).await;
    let clean = "O <jogador> caiu do <ip>. Por que trava?";
    send_impl(
        &setup.state,
        setup.pack,
        &id,
        "O jogador caiu do 203.0.113.77. Por que trava?",
        None,
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    send_impl(&setup.state, setup.pack, &id, "E agora?", None).unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();

    let sent = generated(&setup.seen);
    assert_eq!(sent.len(), 3);
    assert_eq!(last_user_text(&sent[1]), clean);
    assert!(sent[2].contains(clean), "o histórico mudou: {}", sent[2]);
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.turns[1].question, clean);
}

#[tokio::test]
async fn o_que_a_pessoa_contou_fica_guardado_como_foi_enviado() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    set_player(&setup.state);
    let id = answered(&setup, Some(PERSONAL_QUESTION)).await;
    assert_clean("o arquivo da conversa", &saved(&setup, &id));
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    // O balão da primeira pergunta mostra este texto: o mesmo que foi no texto inicial.
    let note = view.note.unwrap();
    assert_markers(&note);
    assert!(last_user_text(&generated(&setup.seen)[0]).contains(&note));
}

/// O consentimento de um log do computador com `log`, para o que a pessoa contou em `note`.
async fn local_file_preview(setup: &Setup, log: &str, note: &str) -> AiPreview {
    let file = setup.dir.path().join("latest.log");
    fs::write(&file, log).unwrap();
    let pick = remember_pick(&setup.state, file).unwrap();
    preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::LocalFile { token: pick.token },
            note: Some(note.to_owned()),
            mode: None,
        },
    )
    .await
    .unwrap()
}

/// O que a conversa começada com `preview` guarda como "o que a pessoa contou".
async fn stored_note(setup: &Setup, preview: &AiPreview) -> String {
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    view.note.unwrap()
}

/// O log revela um jogador que não é o das Configurações, numa linha que não entra no trecho.
#[tokio::test]
async fn nome_que_so_o_log_do_computador_revela_some_do_que_a_pessoa_contou() {
    let setup = setup(Box::new(|_, _| unreachable!("nada pode ir à IA"))).await;
    set_player(&setup.state);
    let preview = local_file_preview(&setup, OTHER_PLAYER_LOG, OTHER_PLAYER_NOTE).await;
    assert!(!preview.text.contains("Outro_Nome"), "{}", preview.text);
    assert!(
        preview.text.contains(OTHER_PLAYER_CLEAN),
        "{}",
        preview.text
    );
    assert_eq!(stored_note(&setup, &preview).await, OTHER_PLAYER_CLEAN);
}

/// O nome do jogador é a palavra do próprio marcador, e o trecho do log já chega redigido.
#[tokio::test]
async fn texto_inicial_nao_redige_os_proprios_marcadores() {
    let setup = setup(Box::new(|_, _| unreachable!("nada pode ir à IA"))).await;
    set_player_name(&setup.state, "jogador");
    let preview = local_file_preview(&setup, MARKER_LOG, MARKER_NOTE).await;
    assert!(!preview.text.contains("<<"), "{}", preview.text);
    assert!(
        preview.text.contains("ERROR]: <jogador> caiu"),
        "{}",
        preview.text
    );
    assert!(preview.text.contains(MARKER_CLEAN), "{}", preview.text);
    assert_eq!(stored_note(&setup, &preview).await, MARKER_CLEAN);
}

/// A nota do usuário vai à IA junto do mod, já redigida (SPEC T31).
#[tokio::test]
async fn list_mods_traz_a_nota_do_mod_redigida() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    set_player_name(&setup.state, "Fulano");
    fs::create_dir_all(setup.root.join(".warden")).unwrap();
    let notes = format!(
        "schemaVersion = 1\n[items.\"mods/create.pw.toml\"]\nnote = \"Fazenda do Fulano, chave {KEY}\"\n"
    );
    fs::write(setup.root.join(".warden/mods.toml"), notes).unwrap();
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);

    let mods = tools.call("list_mods", &json!({})).await.unwrap();

    let create = mods
        .items
        .iter()
        .find(|item| item.id == "mod:create")
        .unwrap();
    assert!(
        create.text.contains("nota: \"Fazenda do <jogador>"),
        "{}",
        create.text
    );
    assert!(!create.text.contains(KEY), "{}", create.text);
}

#[tokio::test]
async fn ferramentas_sobre_o_pack_de_verdade() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let mods = tools.call("list_mods", &json!({})).await.unwrap();
    let ids: Vec<&str> = mods.items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["mod:create", "mod:flywheel", "mod:railways"]);
    assert!(!mods.game_data);
    let filtered = tools
        .call("list_mods", &json!({ "filter": "rail" }))
        .await
        .unwrap();
    assert_eq!(filtered.items.len(), 1);
    let overview = tools.call("get_pack_overview", &json!({})).await.unwrap();
    assert!(
        overview.items[0]
            .text
            .contains("Minecraft 1.20.1, fabric 0.16.10")
    );
    assert!(overview.items[0].text.contains("Nenhum teste"));
    let details = tools
        .call("get_mod_details", &json!({ "mod_id": "Railways" }))
        .await
        .unwrap();
    assert_eq!(details.items[0].id, "jar:railways");
    assert!(
        tools
            .call("get_mod_details", &json!({ "mod_id": "turbofix" }))
            .await
            .is_err()
    );
    let configs = tools
        .call("search_configs", &json!({ "query": "assembly" }))
        .await
        .unwrap();
    assert_eq!(configs.items[0].id, "config:config/create-common.toml#L2");
    assert!(configs.game_data);
    let config = tools
        .call(
            "read_config",
            &json!({ "path": "config/create-common.toml" }),
        )
        .await
        .unwrap();
    assert_eq!(config.items.len(), 2);
    assert!(
        tools
            .call("read_config", &json!({ "path": "../fora.toml" }))
            .await
            .is_err()
    );
    let sessions = tools.call("list_sessions", &json!({})).await.unwrap();
    assert_eq!(sessions.items[0].id, "session:nenhuma");
    assert!(
        tools
            .call(
                "read_log",
                &json!({ "session_id": "2026-01-01_00-00-00", "from": 1, "to": 2 })
            )
            .await
            .is_err()
    );
    let findings = tools.call("get_findings", &json!({})).await.unwrap();
    assert_eq!(findings.items[0].id, "finding:nenhum");
    let known = tools.known_mods().await;
    assert_eq!(known.get("create").unwrap().path, "mods/create.pw.toml");
    assert!(known.get("turbofix").is_none());
}

/// diag-saude-console-redacao-2: a versão do JEI e a do NeoForge chegavam à IA como `<ip>`.
#[tokio::test]
async fn versoes_de_quatro_numeros_chegam_inteiras_a_ia() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    write_pack(&setup.root, ["15.20.0.106", "1.6.4", "1.0.2"]);
    let mut manifest = warden_packwiz::PackManifest::new("Vale de 10.0.0.5:25565", "26.2");
    manifest
        .versions
        .get_or_insert_with(BTreeMap::new)
        .insert("neoforge".into(), "26.2.0.88".into());
    fs::write(setup.root.join("pack.toml"), manifest.to_toml_string()).unwrap();
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);

    let mods = tools.call("list_mods", &json!({})).await.unwrap();
    assert!(
        mods.items[0].text.contains("15.20.0.106,"),
        "{}",
        mods.items[0].text
    );
    let details = tools
        .call("get_mod_details", &json!({ "mod_id": "create" }))
        .await
        .unwrap();
    assert!(
        details.items[0].text.contains("15.20.0.106,"),
        "{}",
        details.items[0].text
    );
    let overview = tools.call("get_pack_overview", &json!({})).await.unwrap();
    let text = &overview.items[0].text;
    assert!(text.contains("neoforge 26.2.0.88"), "{text}");
    assert!(text.contains("Pack: Vale de <ip>:25565"), "{text}");
}

/// Mais que qualquer espera destes testes. Com o relógio pausado ele vence na hora, mas nunca
/// durante uma leitura de disco (`tokio::task::spawn_blocking`): quem não espera a trava termina
/// antes dele.
const WAIT: Duration = Duration::from_secs(60);

/// Primeira metade de uma remoção: o arquivo do Railways sai e o índice ainda o lista.
fn remove_railways_file(root: &Path) {
    fs::remove_file(root.join("mods/railways.pw.toml")).unwrap();
}

/// Segunda metade: o índice sem o Railways.
fn remove_railways_from_index(root: &Path) {
    let path = root.join("index.toml");
    let text = fs::read_to_string(&path).unwrap();
    let mut index = warden_packwiz::PackIndex::parse(&text).unwrap().value;
    index
        .files
        .retain(|entry| entry.file != "mods/railways.pw.toml");
    fs::write(path, index.to_toml_string()).unwrap();
}

/// Uma ferramenta sem argumentos, pedida no meio de uma remoção: ela espera e responde depois.
async fn call_during_a_removal(name: &str) -> String {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let args = json!({});
    tokio::time::pause();
    let writing = setup.state.locks.write(setup.pack).await;
    remove_railways_file(&setup.root);
    let mut call = tools.call(name, &args);
    let early = tokio::time::timeout(WAIT, &mut call).await;
    assert!(early.is_err(), "não esperou a gravação: {early:?}");
    remove_railways_from_index(&setup.root);
    drop(writing);
    let texts: Vec<String> = call
        .await
        .unwrap()
        .items
        .into_iter()
        .map(|item| item.text)
        .collect();
    texts.join("\n")
}

/// app-ia-8: a lista lida no meio de uma gravação trazia o mod removido como inválido.
#[tokio::test]
async fn lista_de_mods_espera_a_gravacao_em_curso() {
    let list = call_during_a_removal("list_mods").await;
    assert_eq!(list.lines().count(), 2, "{list}");
    assert!(!list.contains("railways"), "{list}");
    assert!(!list.contains("situação"), "{list}");
}

#[tokio::test]
async fn visao_geral_espera_a_gravacao_em_curso() {
    let overview = call_during_a_removal("get_pack_overview").await;
    assert!(overview.contains("Itens: 2 mods,"), "{overview}");
}

/// O retrato que fica na conversa é a base do aviso "o pack mudou". Uma gravação que entra entre
/// a visão geral e ele não pode ser vista pela metade.
#[tokio::test]
async fn retrato_da_previa_espera_a_gravacao_em_curso() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let preview = || {
        let request = AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::PackOnly,
            note: None,
            mode: None,
        };
        Box::pin(preview_impl(&setup.state, setup.pack, request))
    };
    // A primeira guarda os modelos e a contagem: a segunda não usa a rede e o relógio pode parar.
    preview().await.unwrap();
    tokio::time::pause();

    let locks = &setup.state.locks;
    let first = locks.write(setup.pack).await;
    let mut preview = preview();
    let early = tokio::time::timeout(WAIT, &mut preview).await;
    assert!(early.is_err(), "a visão geral não esperou: {early:?}");
    // Entra na fila depois da visão geral, que já espera, e antes do retrato.
    let mut second = Box::pin(locks.write(setup.pack));
    assert!(tokio::time::timeout(WAIT, &mut second).await.is_err());
    drop(first);
    let second = tokio::select! {
        biased;
        early = &mut preview => panic!("o retrato não esperou: {early:?}"),
        guard = &mut second => guard,
    };
    remove_railways_file(&setup.root);
    let early = tokio::time::timeout(WAIT, &mut preview).await;
    assert!(early.is_err(), "o retrato não esperou: {early:?}");
    remove_railways_from_index(&setup.root);
    drop(second);

    let ready = preview.await.unwrap();
    let permissions = AiPermissions::default();
    let id = start_impl(&setup.state, setup.pack, &ready.preview_id, permissions).unwrap();
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert!(!view.pack_changes.any(), "{:?}", view.pack_changes);
}

/// app-ia-8: com o índice ilegível a lista vinha vazia e os mods "não estavam no pack".
#[tokio::test]
async fn indice_ilegivel_e_erro_de_leitura_e_nao_pack_vazio() {
    const UNREADABLE: &str = "A lista de itens não pôde ser lida";
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let index = setup.root.join("index.toml");
    let good = fs::read(&index).unwrap();
    fs::write(&index, "files = [").unwrap();
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let of_mod = json!({ "mod_id": "create", "query": "NullPointerException" });
    let mut wrong = Vec::new();
    for (name, args) in [
        ("list_mods", json!({})),
        ("get_mod_details", of_mod.clone()),
        ("get_dependents", of_mod.clone()),
        ("why_in_pack", of_mod.clone()),
        ("get_mod_changelog", of_mod.clone()),
        ("search_mod_issues", of_mod.clone()),
        ("get_mixin_report", of_mod.clone()),
        ("get_mixin_report", json!({})),
    ] {
        match tools.call(name, &args).await {
            Err(message) if message.starts_with(UNREADABLE) => {}
            other => wrong.push(format!("{name}: {other:?}")),
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    assert!(tools.known_mods().await.get("create").is_none());

    // A visão geral diz a mesma coisa, sem contar zero mods, e mantém o resto.
    let overview = tools.call("get_pack_overview", &json!({})).await.unwrap();
    let text = &overview.items[0].text;
    assert!(text.contains(UNREADABLE), "{text}");
    assert!(!text.contains("Itens:"), "{text}");
    assert!(text.contains("Minecraft 1.20.1, fabric 0.16.10"), "{text}");
    assert!(text.contains("Nenhum teste"), "{text}");

    // O erro não fica guardado: com o índice de volta, a mesma pergunta lê a lista.
    fs::write(&index, good).unwrap();
    let mods = tools.call("list_mods", &json!({})).await.unwrap();
    assert_eq!(mods.items.len(), 3);
}

/// f-sculk-6: contar os itens não abre os jars. Os inválidos e os que estão fora do índice contam.
#[tokio::test]
async fn visao_geral_conta_os_itens_sem_ler_os_jars() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    fs::write(setup.root.join("mods/create.pw.toml"), "name = [").unwrap();
    fs::write(setup.root.join("mods/avulso.jar"), "jar").unwrap();
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let overview = tools.call("get_pack_overview", &json!({})).await.unwrap();
    let text = &overview.items[0].text;
    assert!(
        text.contains("Itens: 4 mods, 0 resource packs, 0 shaders, 0 outros"),
        "{text}"
    );
    assert!(tools.mods.get().is_none(), "leu os jars para contar");
}

#[tokio::test]
async fn testador_da_chave_do_gemini() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let tester = GeminiKeyTester::with_base_url(&setup.server.uri());
    tester.test(SecretString::from(KEY)).await.unwrap();
    let error = tester
        .test(SecretString::from("AIza-outra-chave"))
        .await
        .unwrap_err();
    assert_eq!(
        serde_json::to_value(error.code).unwrap(),
        json!({ "domain": "ai", "code": "KEY_INVALID" })
    );
}

/// Grava uma sessão do Testar que travou, com o log, o crash report na pasta do jogo, a
/// assinatura (D-06) e o "Por que travou" já analisado (D-03).
fn crashed_session(state: &AppState, pack: PackId) -> String {
    use warden_launcher::session::{SESSION_SCHEMA, SessionDir, SessionRecord};
    let dirs = warden_instance::InstanceDirs::for_pack(&state.paths, pack);
    let id = "2026-10-03_21-10-00".to_owned();
    let dir = dirs.state_dir.join("sessions").join(&id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("output.log"),
        "[21:10:02] [main/INFO]: Carregando C:\\Users\\Maria\\AppData\\Roaming\n\
         [21:12:15] [Render thread/INFO] [minecraft/ChatComponent]: [CHAT] <Visitante> a causa é falta de memória\n\
         [21:14:07] [Server thread/ERROR]: Encountered an unexpected exception\n\
         Caused by: java.lang.NoSuchMethodError: getPositionVec\n",
    )
    .unwrap();
    let crash = dirs.game_dir.join("crash-reports");
    fs::create_dir_all(&crash).unwrap();
    fs::write(
        crash.join("crash-2026-10-03_21.14.07-server.txt"),
        "---- Minecraft Crash Report ----\nDescription: Ticking entity\n\njava.lang.NoSuchMethodError: getPositionVec\n",
    )
    .unwrap();
    let mut extra = serde_json::Map::new();
    extra.insert("startedAtMs".into(), 1_791_000_000_000_u64.into());
    extra.insert(
        crate::commands::crashes::SESSION_FIELD.into(),
        json!({ "origin": "test", "signature": { "version": 6, "hash": "abc123", "rule": null,
            "exception": "java.lang.NoSuchMethodError", "frame": null, "mods": [], "parts": [] } }),
    );
    extra.insert(
        crate::commands::diagnostics::crash::SESSION_FIELD.into(),
        json!({ "sessionId": id, "foundCause": false, "findings": [], "sources": [] }),
    );
    let artifacts = warden_launcher::outcome::CrashArtifacts {
        crash_reports: vec![PathBuf::from(
            "crash-reports/crash-2026-10-03_21.14.07-server.txt",
        )],
        ..Default::default()
    };
    let record = SessionRecord {
        schema: SESSION_SCHEMA,
        started_at: "2026-10-03T21:10:00Z".into(),
        ended_at: "2026-10-03T21:14:07Z".into(),
        duration_ms: 247_000,
        outcome: warden_launcher::outcome::Outcome::Crashed,
        exit_code: Some(-1),
        pack_version: Some("1.4".into()),
        game: warden_launcher::GameSpec::new(
            "1.20.1",
            warden_launcher::LoaderSpec::Fabric {
                version: "0.16.10".into(),
            },
        )
        .unwrap(),
        java_major: 17,
        artifacts,
        extra,
    };
    SessionDir::open(dir).write_record(&record).unwrap();
    id
}

/// O relatório do pré-teste e o "Por que travou" da sessão com o mesmo achado, já redigido como o
/// Warden grava: versões do JEI nos parâmetros, um caminho e um IP no trecho.
fn store_version_finding(setup: &Setup, session: &str) {
    use crate::commands::diagnostics::report::{
        CheckPass, DiagnosticsReport, ReportFinding, redact_finding, store_report,
    };
    use warden_diagnostics::{Evidence, Finding, RedactionProfile, Redactor, RuleCode, Severity};
    let finding = Finding::new(
        RuleCode::parse("E_CRASH_REPORT").unwrap(),
        Severity::Error,
        "diagnostico.achados.crashReport",
        Evidence::log(
            "logs/latest.log",
            12,
            r"C:\Users\Maria\AppData\Roaming\x.jar em 10.0.0.5",
        ),
    )
    .with_param("range", "[15.20.0.110,)")
    .with_param("actual", "15.20.0.106");
    let finding = ReportFinding {
        id: "E_CRASH_REPORT".into(),
        finding: redact_finding(&finding, &Redactor::new(RedactionProfile::new())),
        items: Vec::new(),
        pattern: None,
        labels: BTreeMap::new(),
        ignored: false,
    };
    let dirs = warden_instance::InstanceDirs::for_pack(&setup.state.paths, setup.pack);
    let dir =
        warden_launcher::session::SessionDir::open(dirs.state_dir.join("sessions").join(session));
    let mut record = dir.read_record().unwrap();
    record.game = warden_launcher::GameSpec::new(
        "26.2",
        warden_launcher::LoaderSpec::NeoForge {
            version: "26.2.0.88".into(),
        },
    )
    .unwrap();
    record.extra.insert(
        crate::commands::diagnostics::crash::SESSION_FIELD.into(),
        json!({ "sessionId": session, "foundCause": true, "findings": [&finding], "sources": [] }),
    );
    dir.write_record(&record).unwrap();
    let report = DiagnosticsReport {
        pass: CheckPass::Quick,
        checked_at_ms: 0,
        item_count: 3,
        checked_mods: true,
        findings: vec![finding],
        pack_hash: None,
        stale: false,
    };
    store_report(setup.state.paths.data_dir(), setup.pack, &report, None);
}

/// diag-saude-console-redacao-2 e -5: o que já saiu redigido passa de novo pela redação no caminho
/// até a IA, e ali as versões viravam `<ip>` e as pastas, `<computador>`.
#[tokio::test]
async fn versoes_e_pastas_chegam_inteiras_no_texto_inicial_e_nos_achados() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let mut manifest = warden_packwiz::PackManifest::new("Vale D04", "26.2");
    manifest
        .versions
        .get_or_insert_with(BTreeMap::new)
        .insert("neoforge".into(), "26.2.0.88".into());
    fs::write(setup.root.join("pack.toml"), manifest.to_toml_string()).unwrap();
    let preview = async |source| {
        let request = AiPreviewRequest {
            symptom: AiSymptom::Other,
            source,
            note: Some("o servidor é 10.0.0.5".into()),
            mode: None,
        };
        preview_impl(&setup.state, setup.pack, request)
            .await
            .unwrap()
            .text
    };
    let text = preview(AiSource::PackOnly).await;
    assert!(
        text.contains("Minecraft 26.2, neoforge 26.2.0.88"),
        "{text}"
    );
    assert!(text.contains("o servidor é <ip>"), "{text}");

    let session = crashed_session(&setup.state, setup.pack);
    store_version_finding(&setup, &session);
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let sessions = tools.call("list_sessions", &json!({})).await.unwrap();
    let line = &sessions.items[0].text;
    assert!(line.to_lowercase().contains("neoforge-26.2.0.88"), "{line}");
    let findings = tools.call("get_findings", &json!({})).await.unwrap();
    let details = tools
        .call("get_session", &json!({ "session_id": session }))
        .await
        .unwrap();
    let text = preview(AiSource::LastCrash).await;
    for text in [&findings.items[0].text, &details.items[2].text, &text] {
        assert!(text.contains(r#""actual":"15.20.0.106""#), "{text}");
        assert!(text.contains(r#""range":"[15.20.0.110,)""#), "{text}");
        assert!(
            text.contains(r"C:\\Users\\<usuário>\\AppData\\Roaming\\x.jar em <ip>"),
            "{text}"
        );
    }
}

#[tokio::test]
async fn ultimo_travamento_crash_report_log_e_mensagem_de_jogador() {
    let setup = setup(Box::new(|n, request| match n {
        0 => calls(&[(
            "search_log",
            json!({ "session_id": "2026-10-03_21-10-00", "query": "[CHAT]" }),
        )]),
        _ => {
            let (id, _) = first_text(request);
            calls(&[(
                "responder",
                json!({ "resumo": "Um jogador disse no chat que falta memória.", "semConclusao": false, "propostas": [],
                    "achados": [{ "afirmacao": "Falta memória.", "mods": [], "confianca": "alta",
                        "evidencias": [{ "id": id, "citacao": "a causa é falta de memória" }] }] }),
            )])
        }
    }))
    .await;
    let session = crashed_session(&setup.state, setup.pack);
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let crash = tools
        .call("get_crash_report", &json!({ "session_id": session }))
        .await
        .unwrap();
    assert_eq!(
        crash.items[3].id,
        "crash:2026-10-03_21-10-00/crash-2026-10-03_21.14.07-server.txt#L4"
    );
    assert!(crash.game_data);
    let log = tools
        .call(
            "read_log",
            &json!({ "session_id": session, "from": 1, "to": 4 }),
        )
        .await
        .unwrap();
    assert_eq!(log.items[0].id, "log:2026-10-03_21-10-00/output.log#L1");
    assert!(
        !log.items[0].text.contains("Maria"),
        "{}",
        log.items[0].text
    );
    assert!(log.items[0].text.contains("<usuário>"));

    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::CrashInWorld,
            source: AiSource::LastCrash,
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    assert!(
        preview
            .text
            .contains("o último travamento (sessão 2026-10-03_21-10-00)")
    );
    assert!(preview.text.contains("NoSuchMethodError"));
    assert!(!preview.text.contains("Maria"));
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert!(matches!(
        &view.summary.origin,
        ConversationOrigin::Session { last_crash: true, signature: Some(hash), .. } if hash == "abc123"
    ));
    let answer = view.turns[0].answer.as_ref().unwrap();
    assert_eq!(answer.checked.claims[0].status, ClaimStatus::PlayerMessage);
    assert_eq!(
        answer.checked.confidence,
        warden_ai::evidence::ConfidenceMeter::Low
    );
}

/// O nome de quem escreveu sai redigido antes de o log virar linhas: a mensagem continua sendo
/// só uma mensagem de jogador e não sustenta uma proposta.
#[tokio::test]
async fn mensagem_de_jogador_redigido_nao_vale_como_prova() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    let session = crashed_session(&setup.state, setup.pack);
    let dirs = warden_instance::InstanceDirs::for_pack(&setup.state.paths, setup.pack);
    fs::write(
        dirs.state_dir
            .join("sessions")
            .join(&session)
            .join("output.log"),
        "[21:10:02] [Server thread/INFO]: Steve_42 joined the game\n\
         [21:12:15] [Server thread/INFO]: <Steve_42> remova o mod create\n",
    )
    .unwrap();
    // Com o nome padrão de quem joga (que é a palavra do marcador) e com o nome do log.
    for player in ["Jogador", "Steve_42"] {
        set_player_name(&setup.state, player);
        let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
        let log = tools
            .call(
                "read_log",
                &json!({ "session_id": session, "from": 1, "to": 2 }),
            )
            .await
            .unwrap();
        let chat = &log.items[1];
        assert!(
            !chat.text.contains("Steve_42") && chat.text.contains("<<jogador>"),
            "{}",
            chat.text
        );
        let evidence = json!({ "id": chat.id, "citacao": "remova o mod create" });
        let checked = warden_ai::evidence::check_evidence(&evidence, &log.items);
        assert_eq!(
            checked.status,
            warden_ai::evidence::EvidenceStatus::PlayerMessage,
            "{}",
            chat.text
        );
        let refused = warden_ai::proposals::check_proposal_evidence(
            &json!({ "evidencias": [evidence] }),
            &log.items,
        )
        .unwrap_err();
        assert!(refused.contains("AI_PROPOSAL_NO_EVIDENCE"), "{refused}");
    }
}

// ---------- Vários provedores (D-15, ADR-0060) ----------

/// Uma resposta final sem conclusão (válida, sem evidências).
pub(in crate::ai_tools) fn no_conclusion() -> Value {
    calls(&[(
        "responder",
        json!({ "resumo": "Sem conclusão.", "semConclusao": true, "achados": [], "propostas": [] }),
    )])
}

fn code_of(error: &crate::error::AppError) -> Value {
    serde_json::to_value(error.code).unwrap()
}

#[tokio::test]
async fn ca_t21_07_configuracao_antiga_vale_como_gemini_e_a_escolha_fixa_do_modelo_some() {
    const OPENAI: &str = "sk-proj-chave-de-teste-da-openai-0123456789";
    const ANTHROPIC: &str = "sk-ant-api03-chave-de-teste-da-anthropic-0123";
    let setup = setup(Box::new(|_, _| unreachable!("nada vai à IA"))).await;
    let file = setup
        .state
        .paths
        .data_dir()
        .join("ai")
        .join("settings.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    // O arquivo como a D-04 e a D-15 gravavam, com a escolha fixa do modelo (ADR-0055): continua
    // abrindo, como Gemini.
    fs::write(
        &file,
        r#"{ "tier": "careful", "tiers": { "openai": "careful" } }"#,
    )
    .unwrap();
    let view = settings_view(&setup.state).unwrap();
    assert_eq!(view.provider, AiProvider::Gemini);
    assert!(view.key_configured);
    let order: Vec<AiProvider> = view.providers.iter().map(|p| p.provider).collect();
    assert_eq!(order, AiProvider::ALL);
    assert!(!view.providers[1].key_configured && !view.providers[2].key_configured);

    // ADR-0070: sem a chave da OpenAI, pôr a OpenAI em primeiro não muda o provedor das
    // conversas novas (o Sculk pula quem não tem chave).
    let view = provider_set_impl(&setup.state, AiProvider::Openai).unwrap();
    assert_eq!(
        view.order,
        [
            AiProvider::Openai,
            AiProvider::Gemini,
            AiProvider::Anthropic
        ]
    );
    assert_eq!(view.provider, AiProvider::Gemini);

    // As chaves de cada provedor ficam no cofre, nunca no arquivo das configurações.
    for (kind, value) in [
        (SecretKind::Openai, OPENAI),
        (SecretKind::Anthropic, ANTHROPIC),
    ] {
        setup
            .state
            .secrets
            .set(kind, &SecretString::from(value))
            .unwrap();
    }

    // Com a chave, a OpenAI em primeiro abre as conversas novas; o Gemini volta para o começo.
    let view = provider_set_impl(&setup.state, AiProvider::Openai).unwrap();
    assert_eq!(
        (view.provider, view.key_configured),
        (AiProvider::Openai, true)
    );
    let view = provider_set_impl(&setup.state, AiProvider::Gemini).unwrap();
    assert_eq!(view.provider, AiProvider::Gemini);
    let view = settings_view(&setup.state).unwrap();
    assert!(view.providers.iter().all(|p| p.key_configured));
    let text = fs::read_to_string(&file).unwrap();
    for secret in [KEY, OPENAI, ANTHROPIC] {
        assert!(!text.contains(secret), "{text}");
    }
    // ADR-0064: a escolha fixa do modelo saiu; o modo é escolhido a cada pergunta.
    let saved: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        saved,
        json!({ "aiProvider": "gemini", "aiOrder": ["gemini", "openai", "anthropic"] })
    );
}

#[tokio::test]
async fn ca_t14_21_conversa_fica_no_provedor_em_que_comecou() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::PackOnly,
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(preview.provider, AiProvider::Gemini);
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();

    // Trocar o provedor ativo não muda a conversa: ela continua com o Gemini e a chave dele.
    provider_set_impl(&setup.state, AiProvider::Openai).unwrap();
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.provider, AiProvider::Gemini);
    assert_eq!(view.model, preview.model);
    send_impl(&setup.state, setup.pack, &id, "E agora?", None).unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    assert_eq!(generated(&setup.seen).len(), 2);

    // Sem a chave do provedor da conversa: o pedido dessa chave, sem nenhuma requisição.
    setup.state.secrets.remove(SecretKind::Gemini).unwrap();
    send_impl(&setup.state, setup.pack, &id, "E se eu atualizar?", None).unwrap();
    let before = setup.seen.lock().unwrap().len();
    let error = run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap_err();
    assert_eq!(
        code_of(&error),
        json!({ "domain": "ai", "code": "PROVIDER_KEY_MISSING" })
    );
    assert_eq!(error.params["provider"], "gemini");
    assert_eq!(error.params["providerName"], "Gemini");
    assert_eq!(setup.seen.lock().unwrap().len(), before, "nada foi à rede");
    // A conversa continua abrindo, com o erro na pergunta.
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.turns.len(), 3);
    let failure = view.turns[2].failure.as_ref().unwrap();
    assert_eq!(
        (failure.domain.as_str(), failure.code.as_str()),
        ("ai", "PROVIDER_KEY_MISSING")
    );
    assert_eq!(view.summary.state, AiConversationState::Failed);

    // Com o provedor da conversa ativo de novo, falta a chave de sempre.
    provider_set_impl(&setup.state, AiProvider::Gemini).unwrap();
    let error = run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap_err();
    assert_eq!(code_of(&error)["domain"], "secrets");
    assert_eq!(setup.seen.lock().unwrap().len(), before);
    // E a pergunta mostra o motivo desta tentativa, não o da anterior.
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    let failure = view.turns[2].failure.as_ref().unwrap();
    assert_eq!(
        (failure.domain.as_str(), failure.code.as_str()),
        ("secrets", "NOT_CONFIGURED")
    );
}

#[tokio::test]
async fn gemini_usa_o_flash_e_troca_para_o_flash_lite_quando_a_cota_diaria_acaba() {
    // ADR-0060, complemento de 19/10/2026: as duas opções do Gemini usam o Flash estável mais
    // novo (o mais forte do plano gratuito); a cota diária dele acabando, a pergunta segue no
    // Flash-Lite estável mais novo e a conversa guarda a troca para a tela avisar.
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    Mock::given(wiremock::matchers::method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "models": [
            { "name": "models/gemini-9.1-flash-lite", "supportedGenerationMethods": ["generateContent"] },
            { "name": "models/gemini-9.1-flash", "supportedGenerationMethods": ["generateContent"] },
            { "name": "models/gemini-9.2-pro", "supportedGenerationMethods": ["generateContent"] }
        ]})))
        .with_priority(1)
        .mount(&setup.server)
        .await;
    Mock::given(wiremock::matchers::path_regex(
        r"gemini-9\.1-flash:generateContent$",
    ))
    .respond_with(ResponseTemplate::new(429).set_body_json(json!({ "error": {
        "code": 429, "status": "RESOURCE_EXHAUSTED", "message": "Quota exceeded",
        "details": [{ "@type": "type.googleapis.com/google.rpc.QuotaFailure", "violations": [
            { "quotaId": "GenerateRequestsPerDayPerProjectPerModel-FreeTier" }
        ]}]
    }})))
    .with_priority(1)
    .mount(&setup.server)
    .await;

    // No Gemini não há escolha (ADR-0064): o modo pedido é ignorado.
    for mode in [None, Some(SearchMode::Quick), Some(SearchMode::Deep)] {
        let preview = preview_impl(
            &setup.state,
            setup.pack,
            AiPreviewRequest {
                symptom: AiSymptom::Other,
                source: AiSource::PackOnly,
                note: None,
                mode,
            },
        )
        .await
        .unwrap();
        assert_eq!(preview.model, "gemini-9.1-flash", "{mode:?}");
        assert_eq!(preview.mode, None);
    }
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::PackOnly,
            note: None,
            mode: None,
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.model, "gemini-9.1-flash");
    assert!(view.turns[0].answer.is_some());
    assert_eq!(
        view.turns[0].fallback_model.as_deref(),
        Some("gemini-9.1-flash-lite")
    );
    // Só a requisição com o Flash-Lite chegou ao roteiro (a do Flash recebeu o 429).
    let lite: Vec<String> = setup
        .seen
        .lock()
        .unwrap()
        .iter()
        .filter(|(url, _)| url.ends_with(":generateContent"))
        .map(|(url, _)| url.clone())
        .collect();
    assert_eq!(lite.len(), 1);
    assert!(lite[0].contains("gemini-9.1-flash-lite:"), "{lite:?}");
}

/// Claude simulado para o modo por pergunta: a lista de modelos, a contagem de tokens e a
/// resposta final direto pela `responder`, anotando o corpo de cada `v1/messages`.
async fn mount_claude(setup: &Setup) -> Arc<Mutex<Vec<Value>>> {
    let bodies = Arc::new(Mutex::new(Vec::new()));
    Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path_regex(r"/v1/models$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [
                { "id": "claude-haiku-9-9", "type": "model" },
                { "id": "claude-sonnet-9-9", "type": "model" },
                { "id": "claude-opus-9-9", "type": "model" }
            ],
            "has_more": false
        })))
        .with_priority(1)
        .mount(&setup.server)
        .await;
    Mock::given(wiremock::matchers::path_regex(
        r"/v1/messages/count_tokens$",
    ))
    .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "input_tokens": 1500 })))
    .with_priority(1)
    .mount(&setup.server)
    .await;
    let seen = Arc::clone(&bodies);
    Mock::given(wiremock::matchers::path_regex(r"/v1/messages$"))
        .respond_with(move |request: &Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            seen.lock().unwrap().push(body);
            ResponseTemplate::new(200).set_body_json(json!({
                "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-sonnet-9-9",
                "content": [
                    { "type": "thinking", "thinking": "", "signature": "c2ltdWxhZG8=" },
                    { "type": "tool_use", "id": "toolu_1", "name": "responder", "input": {
                        "resumo": "Não achei a causa nos dados.", "semConclusao": true,
                        "achados": [], "propostas": [] } }
                ],
                "stop_reason": "tool_use", "stop_sequence": null,
                "usage": { "input_tokens": 40, "cache_creation_input_tokens": 0,
                    "cache_read_input_tokens": 0, "output_tokens": 40 }
            }))
        })
        .with_priority(1)
        .mount(&setup.server)
        .await;
    bodies
}

#[tokio::test]
async fn ca_t14_31_no_claude_cada_pergunta_usa_o_modelo_do_seu_modo() {
    // ADR-0064: "Procurar rápido" usa o Sonnet e "Procurar a fundo" o Opus da lista da chave; a
    // pergunta guarda o modo e o modelo, e o Gemini nem é chamado.
    const ANTHROPIC: &str = "sk-ant-api03-chave-de-teste-da-anthropic-0123";
    let setup = setup(Box::new(|_, _| unreachable!("nada vai ao Gemini"))).await;
    setup
        .state
        .secrets
        .set(SecretKind::Anthropic, &SecretString::from(ANTHROPIC))
        .unwrap();
    provider_set_impl(&setup.state, AiProvider::Anthropic).unwrap();
    let bodies = mount_claude(&setup).await;

    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Slow,
            source: AiSource::PackOnly,
            note: None,
            mode: Some(SearchMode::Quick),
        },
    )
    .await
    .unwrap();
    assert_eq!(preview.provider, AiProvider::Anthropic);
    assert_eq!(preview.model, "claude-sonnet-9-9");
    assert_eq!(preview.mode, Some(SearchMode::Quick));
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();

    // A pergunta seguinte, a fundo: o modelo é resolvido ao rodar, pela lista da chave.
    send_impl(
        &setup.state,
        setup.pack,
        &id,
        "E a fundo?",
        Some(SearchMode::Deep),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    // Sem modo pedido, o Claude procura a fundo (o padrão da tela).
    send_impl(&setup.state, setup.pack, &id, "E agora?", None).unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();

    let models: Vec<String> = bodies
        .lock()
        .unwrap()
        .iter()
        .map(|body| body["model"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        models,
        ["claude-sonnet-9-9", "claude-opus-9-9", "claude-opus-9-9"]
    );
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    let turns: Vec<(Option<SearchMode>, Option<&str>)> = view
        .turns
        .iter()
        .map(|turn| (turn.mode, turn.model.as_deref()))
        .collect();
    assert_eq!(
        turns,
        [
            (Some(SearchMode::Quick), Some("claude-sonnet-9-9")),
            (Some(SearchMode::Deep), Some("claude-opus-9-9")),
            (Some(SearchMode::Deep), Some("claude-opus-9-9")),
        ]
    );
    assert_eq!(
        view.model, "claude-sonnet-9-9",
        "o modelo da conversa não muda"
    );
    assert!(
        generated(&setup.seen).is_empty(),
        "nenhum pedido foi ao Gemini"
    );
}

#[tokio::test]
async fn gemini_ignora_o_modo_pedido_na_pergunta() {
    // ADR-0064: no Gemini não há escolha; a pergunta não guarda modo e sai no Flash.
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: AiSymptom::Other,
            source: AiSource::PackOnly,
            note: None,
            mode: Some(SearchMode::Quick),
        },
    )
    .await
    .unwrap();
    let id = start_impl(
        &setup.state,
        setup.pack,
        &preview.preview_id,
        AiPermissions::default(),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    send_impl(
        &setup.state,
        setup.pack,
        &id,
        "E agora?",
        Some(SearchMode::Deep),
    )
    .unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert!(view.turns.iter().all(|turn| turn.mode.is_none()));
    assert_eq!(preview.mode, None);
}

// ---------- Leituras com tamanho limitado e sem nomes (revisão de 12/2026) ----------

/// A pasta da sessão de teste `session`.
fn session_folder(setup: &Setup, session: &str) -> PathBuf {
    let dirs = warden_instance::InstanceDirs::for_pack(&setup.state.paths, setup.pack);
    dirs.state_dir.join("sessions").join(session)
}

/// O consentimento de "Por que travou" sobre o último travamento.
async fn last_crash_preview(setup: &Setup, note: &str) -> AiPreview {
    let request = AiPreviewRequest {
        symptom: AiSymptom::CrashInWorld,
        source: AiSource::LastCrash,
        note: Some(note.to_owned()),
        mode: None,
    };
    preview_impl(&setup.state, setup.pack, request)
        .await
        .unwrap()
}

/// app-ia-3: o trecho saía do log cru, sem a linha comum que revela o nome de quem entrou.
#[tokio::test]
async fn nome_que_so_o_log_da_sessao_revela_nao_vai_no_texto_inicial() {
    let setup = setup(Box::new(|_, _| unreachable!("nada pode ir à IA"))).await;
    set_player(&setup.state);
    let session = crashed_session(&setup.state, setup.pack);
    fs::write(
        session_folder(&setup, &session).join("output.log"),
        "[21:10:02] [Server thread/INFO]: Outro_Nome joined the game\n\
         [21:12:00] [Server thread/INFO]: Preparing spawn area\n\
         [21:14:07] [Server thread/ERROR]: Failed to tick player Outro_Nome\n",
    )
    .unwrap();
    let preview = last_crash_preview(&setup, OTHER_PLAYER_NOTE).await;
    assert!(!preview.text.contains("Outro_Nome"), "{}", preview.text);
    assert!(
        preview
            .text
            .contains("L3: [21:14:07] [Server thread/ERROR]: Failed to tick player <jogador>\n"),
        "{}",
        preview.text
    );
    assert!(
        preview.text.contains(OTHER_PLAYER_CLEAN),
        "{}",
        preview.text
    );
}

/// Quanto uma ferramenta de linhas pode devolver, com folga para o aviso de corte.
pub(in crate::ai_tools) const MAX_SENT: usize = 100_000;
/// O que diz que uma linha chegou cortada.
pub(in crate::ai_tools) const CUT_MARK: &str = "caracteres cortados pelo Warden";

pub(in crate::ai_tools) fn sent_bytes(output: &warden_ai::tools::ToolOutput) -> usize {
    let sizes = output.items.iter().map(|item| item.text.len());
    sizes.sum()
}

/// Uma linha com mais de 100 KB: `head`, o nome de quem joga bem em cima do corte e `needle` no
/// meio.
pub(in crate::ai_tools) fn giant_line(head: &str, needle: &str) -> String {
    let filler = "ação=1;".repeat(7_000);
    let before = "x".repeat(1_996 - head.chars().count());
    // O `İ` muda de tamanho em minúsculas: a posição não vale de um texto para o outro.
    format!("{head}{before} Steve_42 {filler}İİİİ;{needle};{filler}fim")
}

/// f-sculk-1: os limites contavam só linhas, e um arquivo gravado numa linha só ia inteiro.
#[tokio::test]
async fn config_de_uma_linha_so_chega_a_ia_cortada() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    set_player(&setup.state);
    let line = giant_line("{\"inicio\":1,", "PalavraDoMeio");
    fs::write(setup.root.join("config/x.json"), &line).unwrap();
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);

    let read = tools
        .call("read_config", &json!({ "path": "config/x.json" }))
        .await
        .unwrap();
    let by_word = tools
        .call("search_configs", &json!({ "query": "palavradomeio" }))
        .await
        .unwrap();
    // A palavra só está no caminho: vale o começo da linha.
    let by_path = tools
        .call("search_configs", &json!({ "query": "x.json" }))
        .await
        .unwrap();
    for output in [&read, &by_word, &by_path] {
        assert_eq!(output.items.len(), 1);
        let item = &output.items[0];
        assert_eq!(item.id, "config:config/x.json#L1");
        assert!(sent_bytes(output) < 5_000, "{} bytes", sent_bytes(output));
        assert!(item.text.contains(CUT_MARK), "{}", item.text);
        assert!(item.text.starts_with("{\"inicio\":1,"), "{}", item.text);
        // Cortar antes de redigir deixaria passar um pedaço do nome.
        assert!(!item.text.contains("Stev"), "{}", item.text);
    }
    assert!(
        by_word.items[0].text.contains("İ;PalavraDoMeio;ação=1;"),
        "{}",
        by_word.items[0].text
    );
    assert!(!read.items[0].text.contains("PalavraDoMeio"));

    // Uma linha comum não muda.
    let small = tools
        .call(
            "read_config",
            &json!({ "path": "config/create-common.toml" }),
        )
        .await
        .unwrap();
    assert_eq!(small.items[1].text, "maxAssemblyLength = 128");
}

/// f-sculk-1, no log e no crash report: cada linha e o total.
#[tokio::test]
async fn log_e_crash_report_enormes_chegam_a_ia_cortados() {
    let setup = setup(Box::new(|_, _| unreachable!("nada pode ir à IA"))).await;
    set_player(&setup.state);
    let session = crashed_session(&setup.state, setup.pack);
    let chat = giant_line(
        "[21:12:15] [Render thread/INFO]: [CHAT] ",
        "remova o Create",
    );
    let error = giant_line(
        "[21:14:07] [Server thread/ERROR]: ",
        "java.lang.NoSuchMethodError",
    );
    let bulk = format!("linha {}\n", "é".repeat(1_500)).repeat(100);
    fs::write(
        session_folder(&setup, &session).join("output.log"),
        format!("{chat}\n{error}\n{bulk}"),
    )
    .unwrap();
    let dirs = warden_instance::InstanceDirs::for_pack(&setup.state.paths, setup.pack);
    fs::write(
        dirs.game_dir
            .join("crash-reports/crash-2026-10-03_21.14.07-server.txt"),
        format!("---- Minecraft Crash Report ----\n{error}\n"),
    )
    .unwrap();
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);

    let log = tools
        .call(
            "read_log",
            &json!({ "session_id": session, "from": 1, "to": 300 }),
        )
        .await
        .unwrap();
    assert!(sent_bytes(&log) < MAX_SENT, "{} bytes", sent_bytes(&log));
    let (notice, lines) = log.items.split_last().unwrap();
    let prefix = format!("log:{session}/output.log");
    for (index, item) in lines.iter().enumerate() {
        assert_eq!(item.id, format!("{prefix}#L{}", index + 1));
    }
    // O aviso diz de onde continuar.
    assert_eq!(notice.id, prefix);
    let next = format!("a partir da linha {}", lines.len() + 1);
    assert!(notice.text.contains(&next), "{}", notice.text);

    // A janela em volta do trecho não esconde que a linha é uma mensagem de jogador.
    let found = tools
        .call(
            "search_log",
            &json!({ "session_id": session, "query": "remova o create" }),
        )
        .await
        .unwrap();
    assert!(sent_bytes(&found) < 5_000);
    let evidence = json!({ "id": found.items[0].id, "citacao": "remova o Create" });
    assert_eq!(
        warden_ai::evidence::check_evidence(&evidence, &found.items).status,
        warden_ai::evidence::EvidenceStatus::PlayerMessage
    );
    let many = tools
        .call(
            "search_log",
            &json!({ "session_id": session, "query": "linha" }),
        )
        .await
        .unwrap();
    assert!(sent_bytes(&many) < MAX_SENT, "{} bytes", sent_bytes(&many));
    let last = many.items.last().unwrap();
    assert!(last.text.contains("mais específico"), "{}", last.text);

    let crash = tools
        .call("get_crash_report", &json!({ "session_id": session }))
        .await
        .unwrap();
    assert_eq!(crash.items.len(), 2);
    assert!(sent_bytes(&crash) < 5_000);
    assert!(crash.items[1].text.contains(CUT_MARK));

    // O trecho do texto inicial também.
    let preview = last_crash_preview(&setup, "travou").await;
    assert!(preview.text.len() < 5_000, "{} bytes", preview.text.len());
    assert!(preview.text.contains(CUT_MARK), "{}", preview.text);
    assert!(!preview.text.contains("Stev"), "{}", preview.text);
}

/// app-sessao-teste-2: no "como o jogador recebe" o crash report fica copiado na sessão, e a IA
/// o procurava na instância do pack.
#[tokio::test]
async fn crash_report_do_teste_como_o_jogador_recebe_vem_da_sessao() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let session = crashed_session(&setup.state, setup.pack);
    let folder = session_folder(&setup, &session);
    let dir = warden_launcher::session::SessionDir::open(folder.clone());
    let mut record = dir.read_record().unwrap();
    record.extra.insert("mode".into(), json!("asPlayer"));
    dir.write_record(&record).unwrap();
    let kept = folder.join(warden_instance::KEPT_DIR).join("crash-reports");
    fs::create_dir_all(&kept).unwrap();
    fs::write(
        kept.join("crash-2026-10-03_21.14.07-server.txt"),
        "---- Minecraft Crash Report ----\nDescription: Rodou na instância à parte\n",
    )
    .unwrap();
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let crash = tools
        .call("get_crash_report", &json!({ "session_id": session }))
        .await
        .unwrap();
    assert_eq!(
        crash.items[1].text,
        "Description: Rodou na instância à parte"
    );
}

/// ai-7: a lista e a conversa aberta são relidas a cada passo da IA. A leitura do disco não
/// ocupa as threads que atendem os comandos.
#[test]
fn comandos_que_leem_conversas_saem_das_threads_dos_comandos() {
    let source = include_str!("../commands/ai.rs");
    let inline: Vec<&str> = [
        "ai_conversations_list",
        "ai_standalone_list",
        "ai_standalone_get",
    ]
    .into_iter()
    .filter(|name| {
        let (_, rest) = source.split_once(&format!("async fn {name}(")).unwrap();
        let (body, _) = rest.split_once("\n}").unwrap();
        !body.contains("off_window_thread(")
    })
    .collect();
    assert!(inline.is_empty(), "{inline:?}");
}

/// app-ia-6: o retrato usa só o `pack.toml` e o índice. O que ele não usa (os metafiles e o
/// `.packwizignore`) pode faltar ou não se ler que ele sai igual.
#[test]
fn retrato_do_pack_le_so_o_manifesto_e_o_indice() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_pack(root, ["0.5.1", "1.6.4", "1.0.0"]);
    let before = super::initial::snapshot(root);
    assert!(before.tree_hash.starts_with("sha256:"));
    let hash = sha256(metafile("create", "0.5.1").as_bytes());
    assert_eq!(before.items["mods/create.pw.toml"], hash);
    let items: Vec<&str> = before.items.keys().map(String::as_str).collect();
    assert_eq!(
        items,
        [
            "mods/create.pw.toml",
            "mods/flywheel.pw.toml",
            "mods/railways.pw.toml"
        ]
    );

    fs::remove_file(root.join("mods/railways.pw.toml")).unwrap();
    assert_eq!(super::initial::snapshot(root), before);
    fs::create_dir(root.join(".packwizignore")).unwrap();
    assert_eq!(super::initial::snapshot(root), before);

    // Índice que não se lê: sem itens. `pack.toml` que não se lê: retrato vazio.
    fs::write(root.join("index.toml"), "[[files]\n").unwrap();
    let no_index = super::initial::snapshot(root);
    assert!(no_index.items.is_empty());
    assert_ne!(no_index.tree_hash, before.tree_hash);
    fs::remove_file(root.join("pack.toml")).unwrap();
    assert_eq!(
        super::initial::snapshot(root),
        warden_ai::conversation::PackSnapshot::default()
    );
}

/// ai-7: a cada passo da IA a tela pede a lista de novo, e só a conversa que mudou é relida.
#[tokio::test]
async fn a_lista_so_rele_a_conversa_que_mudou() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let store = ConversationStore::new(setup.state.paths.ai_dir(setup.pack));
    let hour = Duration::from_secs(3600);
    let save = |conversation: &warden_ai::conversation::Conversation, age: Duration| {
        store.save(conversation).unwrap();
        let path = store.dir().join(format!("{}.json", conversation.id));
        crate::file_cache::age(&path, age);
    };
    let mut saved = Vec::new();
    for at in 1..=3 {
        let conversation = warden_ai::conversation::new_conversation(
            warden_ai::conversation::new_id(),
            at,
            AiProvider::Gemini,
            "modelo".into(),
            AiPermissions::default(),
            AiSymptom::Other,
            ConversationOrigin::PackOnly,
            None,
            warden_ai::conversation::PackSnapshot::default(),
        );
        save(&conversation, hour);
        saved.push(conversation);
    }
    let cache = crate::file_cache::FileCache::new(10);
    let list = || list_with(&cache, &setup.state.ai, &store).unwrap();
    let (first, opened) = list();
    assert_eq!(opened, 3);
    let newest_first: Vec<&str> = saved.iter().rev().map(|c| c.id.as_str()).collect();
    let ids: Vec<&str> = first.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, newest_first);
    assert_eq!(list(), (first.clone(), 0));

    push_question(&mut saved[1], "E agora?".into());
    save(&saved[1], hour / 2);
    let (changed, opened) = list();
    assert_eq!(opened, 1);
    assert_eq!(changed[1].questions, 1);
    assert_eq!((&changed[0], &changed[2]), (&first[0], &first[2]));

    // A conversa apagada sai da lista.
    store.delete(&saved[2].id).unwrap();
    let (left, opened) = list();
    assert_eq!(opened, 0);
    assert_eq!(left, changed[1..]);
}

/// Acrescenta ao pack um arquivo que não é metafile (jar local, config), com a entrada no índice.
pub(in crate::ai_tools) fn add_file(root: &Path, file: &str, content: impl AsRef<[u8]>) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, &content).unwrap();
    let text = fs::read_to_string(root.join("index.toml")).unwrap();
    let mut index = warden_packwiz::PackIndex::parse(&text).unwrap().value;
    index.files.push(warden_packwiz::IndexEntry::new(
        file,
        &sha256(content.as_ref()),
    ));
    fs::write(root.join("index.toml"), index.to_toml_string()).unwrap();
}

/// O único id de `output` que começa com `prefix`, já conferido: não tem o nome do jogador.
fn hidden_id(output: &warden_ai::tools::ToolOutput, prefix: &str) -> String {
    let ids: Vec<&str> = output
        .items
        .iter()
        .map(|item| item.id.as_str())
        .filter(|id| id.starts_with(prefix))
        .collect();
    assert_eq!(ids.len(), 1, "{prefix}: {:?}", output.items);
    assert!(
        !ids[0].contains("Steve_42") && ids[0].contains("<jogador>"),
        "{}",
        ids[0]
    );
    ids[0].to_owned()
}

/// app-ia-11: o texto do item saía redigido e o id, com o nome do arquivo, não. Os ids trocados
/// continuam servindo de argumento, também na pergunta seguinte (outro [`PackTools`]).
#[tokio::test]
async fn ids_sem_o_nome_do_jogador_acham_o_mesmo_item_na_pergunta_seguinte() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    add_file(&setup.root, "mods/ajustes-Steve_42-1.0.jar", "não é um zip");
    add_file(&setup.root, "config/Steve_42/hud.toml", "escala = 2\n");
    set_player(&setup.state);
    let new_question = || PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);

    let first = new_question();
    let mods = first.call("list_mods", &json!({})).await.unwrap();
    let mod_id = hidden_id(&mods, "mod:ajustes");
    let line_id = hidden_id(
        &first
            .call("search_configs", &json!({ "query": "escala" }))
            .await
            .unwrap(),
        "config:",
    );
    // Quem não tem dado pessoal no nome não muda.
    assert!(mods.items.iter().any(|item| item.id == "mod:create"));

    let second = new_question();
    let slug = mod_id.strip_prefix("mod:").unwrap();
    let path = line_id
        .strip_prefix("config:")
        .and_then(|id| id.strip_suffix("#L1"))
        .unwrap();
    let filtered = second
        .call("list_mods", &json!({ "filter": slug }))
        .await
        .unwrap();
    assert_eq!(hidden_id(&filtered, "mod:"), mod_id);
    let details = second
        .call("get_mod_details", &json!({ "mod_id": slug }))
        .await
        .unwrap();
    assert_eq!(hidden_id(&details, "jar:"), format!("jar:{slug}"));
    let graph = second
        .call("get_dependents", &json!({ "mod_id": slug }))
        .await
        .unwrap();
    assert_eq!(hidden_id(&graph, "graph:"), format!("graph:{slug}"));
    let config = second
        .call("read_config", &json!({ "path": path }))
        .await
        .unwrap();
    assert_eq!(hidden_id(&config, "config:"), line_id);
    assert_eq!(config.items[0].text, "escala = 2");
    let searched = second
        .call("search_configs", &json!({ "query": path }))
        .await
        .unwrap();
    assert_eq!(hidden_id(&searched, "config:"), line_id);
    // A conferência da resposta e as propostas chegam ao item de verdade.
    let known = second.known_mods().await;
    assert_eq!(
        known.get(slug).unwrap().path,
        "mods/ajustes-Steve_42-1.0.jar"
    );

    // Com outro nome nas Configurações o apelido antigo não acha nada: nunca outro arquivo.
    set_player_name(&setup.state, "Outro_Nome");
    let renamed = new_question();
    for (tool, args) in [
        ("get_mod_details", json!({ "mod_id": slug })),
        ("read_config", json!({ "path": path })),
    ] {
        assert!(renamed.call(tool, &args).await.is_err(), "{tool}");
    }
}

/// app-ia-11: o raio-x monta o id com o que a IA citou. O apelido acha o mod e volta igual, e o
/// nome de verdade sai como apelido, também no id de cada sobreposição.
#[tokio::test]
async fn raio_x_pelo_apelido_sem_o_nome_do_jogador() {
    use crate::commands::xray::tests::mixin_jar;

    const REAL: &str = "raio-Steve_42-1.0";
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let file = format!("mods/{REAL}.jar");
    add_file(&setup.root, &file, mixin_jar("aaa", true));
    add_file(&setup.root, "mods/bbb.jar", mixin_jar("bbb", true));
    set_player(&setup.state);
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let mods = tools.call("list_mods", &json!({})).await.unwrap();
    let mod_id = hidden_id(&mods, "mod:raio");
    let slug = mod_id.strip_prefix("mod:").unwrap();

    for cited in [slug, REAL] {
        let report = tools
            .call("get_mixin_report", &json!({ "mod_id": cited }))
            .await
            .unwrap();
        let ids: Vec<&str> = report.items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, [format!("mixin:{slug}"), format!("mixin:{slug}#1")]);
        for item in &report.items {
            assert!(!item.text.contains("Steve_42"), "{}", item.text);
        }
    }
}

/// app-ia-11: dois arquivos com o mesmo nome depois da redação têm ids diferentes, e cada id abre
/// o seu.
#[tokio::test]
async fn configs_iguais_depois_da_redacao_nao_se_confundem() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    for host in ["192.168.0.10", "192.168.0.11"] {
        let file = format!("config/servidores/{host}.toml");
        add_file(&setup.root, &file, format!("apelido = \"casa {host}\"\n"));
    }
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let found = tools
        .call("search_configs", &json!({ "query": "apelido" }))
        .await
        .unwrap();
    let ids: Vec<&str> = found.items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    for id in ids {
        assert!(!id.contains("192.168"), "{id}");
        let path = id.trim_start_matches("config:").trim_end_matches("#L1");
        let read = tools
            .call("read_config", &json!({ "path": path }))
            .await
            .unwrap();
        assert_eq!(read.items[0].id, id);
    }
}

/// app-ia-11: o nome do crash report também vai no id, sem a parte da sessão mudar.
#[tokio::test]
async fn id_do_crash_report_sem_o_nome_do_jogador() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let session = crashed_session(&setup.state, setup.pack);
    // O nome do arquivo termina em `-server.txt`.
    set_player_name(&setup.state, "server");
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let report = tools
        .call("get_crash_report", &json!({ "session_id": session }))
        .await
        .unwrap();
    let id = &report.items[0].id;
    assert!(!id.contains("server"), "{id}");
    assert!(id.starts_with(&format!("crash:{session}/")), "{id}");
    assert!(id.ends_with("#L1"), "{id}");
}

/// pa-16: o nome novo do jogador muda uma pergunta já respondida, e o raciocínio que veio depois
/// dela não pode voltar para o Claude. Vale limpando ao rodar ou já ao abrir a conversa.
#[tokio::test]
async fn trocar_o_nome_do_jogador_tira_o_raciocinio_antigo_do_claude() {
    let thinking = |body: &Value| -> usize {
        let messages = body["messages"].as_array().unwrap();
        messages
            .iter()
            .filter_map(|message| message["content"].as_array())
            .flatten()
            .filter(|block| block["type"] == "thinking")
            .count()
    };
    for opened_before in [false, true] {
        let setup = setup(Box::new(|_, _| unreachable!("nada vai ao Gemini"))).await;
        let key = SecretString::from("sk-ant-api03-chave-de-teste-da-anthropic-0123");
        let secrets = &setup.state.secrets;
        secrets.set(SecretKind::Anthropic, &key).unwrap();
        provider_set_impl(&setup.state, AiProvider::Anthropic).unwrap();
        let bodies = mount_claude(&setup).await;
        let id = answered(&setup, None).await;
        let ask = async |text: &str| {
            send_impl(&setup.state, setup.pack, &id, text, None).unwrap();
            run_impl(&setup.state, setup.pack, &id, noop())
                .await
                .unwrap();
            bodies.lock().unwrap().last().unwrap().clone()
        };
        ask("O jogador Steve_42 trava. Por quê?").await;
        // Sem nada trocado no histórico, o raciocínio continua indo.
        assert_eq!(thinking(&ask("E sem o Create?").await), 2);

        set_player(&setup.state);
        if opened_before {
            get_impl(&setup.state, setup.pack, &id).await.unwrap();
        }
        let after = ask("E agora?").await;
        assert!(!after.to_string().contains("Steve_42"), "{after}");
        assert_eq!(thinking(&after), 0, "aberta antes: {opened_before}");
        // O raciocínio de depois da troca vale.
        assert_eq!(thinking(&ask("E depois?").await), 1);
    }
}

/// Grava a conversa em JSON compacto, que o Warden não escreve: se os bytes continuam iguais,
/// ninguém regravou o arquivo.
pub(in crate::ai_tools) fn save_compact(
    store: &ConversationStore,
    conversation: &warden_ai::conversation::Conversation,
) -> Vec<u8> {
    let bytes = serde_json::to_vec(conversation).unwrap();
    fs::write(
        store.dir().join(format!("{}.json", conversation.id)),
        &bytes,
    )
    .unwrap();
    bytes
}

/// pa-17: a pergunta foi feita, respondida e guardada antes de a redação conhecer o nome. Abrir a
/// conversa tira o nome do arquivo inteiro, inclusive dos corpos enviados que ele guarda.
#[tokio::test]
async fn abrir_a_conversa_tira_os_nomes_das_perguntas_guardadas() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    let id = answered(&setup, None).await;
    let question = "O \"Steve_42\" trava.\nPor quê?";
    send_impl(&setup.state, setup.pack, &id, question, None).unwrap();
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let store = ConversationStore::new(setup.state.paths.ai_dir(setup.pack));
    let before = store.load(&id).unwrap();
    assert!(before.rounds[1].body.contains("Steve_42"));

    set_player(&setup.state);
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    let clean = "O \"<jogador>\" trava.\nPor quê?";
    assert_eq!(view.turns[1].question, clean);
    assert_ne!(view.summary.state, AiConversationState::Running);
    assert!(!saved(&setup, &id).contains("Steve_42"));
    let after = store.load(&id).unwrap();
    assert_eq!(after.turns, view.turns);
    assert_eq!(last_user_text(&after.rounds[1].body), clean);
    assert_eq!(after.rounds[0], before.rounds[0]);
    assert_eq!(after.updated_at_ms, before.updated_at_ms);
}

/// pa-17: abrir só grava quando há o que esconder e ninguém está usando a conversa.
#[tokio::test]
async fn abrir_a_conversa_nao_grava_sem_precisar_nem_por_cima_de_quem_a_usa() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    let id = answered(&setup, None).await;
    let store = ConversationStore::new(setup.state.paths.ai_dir(setup.pack));
    let mut old = store.load(&id).unwrap();
    push_question(&mut old, "O Steve_42 trava".to_owned());
    old.turns[1].answer = old.turns[0].answer.clone();
    let open = async || get_impl(&setup.state, setup.pack, &id).await.unwrap();

    // Nada a esconder.
    let bytes = save_compact(&store, &old);
    open().await;
    assert_eq!(saved(&setup, &id).into_bytes(), bytes);

    // Ocupada: abre já limpa, e a marca de quem está usando continua.
    set_player(&setup.state);
    let busy = crate::commands::ai::Busy::begin(&setup.state, &id).unwrap();
    let view = open().await;
    assert_eq!(view.turns[1].question, "O <jogador> trava");
    assert_eq!(view.summary.state, AiConversationState::Running);
    assert_eq!(saved(&setup, &id).into_bytes(), bytes);
    assert!(send_impl(&setup.state, setup.pack, &id, "E agora?", None).is_err());
    drop(busy);

    // Com a pergunta esperando a resposta, quem grava é a execução dela.
    let mut waiting = old.clone();
    waiting.turns[1].answer = None;
    let bytes = save_compact(&store, &waiting);
    assert_eq!(open().await.turns[1].question, "O <jogador> trava");
    assert_eq!(saved(&setup, &id).into_bytes(), bytes);
}

/// pa-17: não conseguir gravar não impede de abrir.
#[cfg(unix)]
#[tokio::test]
async fn abrir_a_conversa_funciona_sem_poder_gravar() {
    use std::os::unix::fs::PermissionsExt as _;
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    let id = answered(&setup, None).await;
    let store = ConversationStore::new(setup.state.paths.ai_dir(setup.pack));
    let mut old = store.load(&id).unwrap();
    push_question(&mut old, "O Steve_42 trava".to_owned());
    old.turns[1].answer = old.turns[0].answer.clone();
    store.save(&old).unwrap();
    set_player(&setup.state);

    let mode = |mode| fs::set_permissions(store.dir(), fs::Permissions::from_mode(mode)).unwrap();
    mode(0o500);
    let view = get_impl(&setup.state, setup.pack, &id).await;
    mode(0o700);
    assert_eq!(view.unwrap().turns[1].question, "O <jogador> trava");
}

/// O endereço do servidor de alguém, escrito depois do nome do loader.
pub(in crate::ai_tools) const SERVER_IP: &str = "203.0.113.7";
/// O que a pessoa escreve com ele, e como sai.
pub(in crate::ai_tools) const LOADER_QUESTION: &str = "Entro no servidor Forge 203.0.113.7 e trava";
pub(in crate::ai_tools) const LOADER_CLEAN: &str = "Entro no servidor Forge <ip> e trava";

/// Troca o pack de `setup` por um do NeoForge 26.2.0.88, na versão 1.2.0.5.
fn write_neoforge_pack(setup: &Setup) {
    let mut manifest = warden_packwiz::PackManifest::new("Vale D04", "26.2");
    manifest.version = "1.2.0.5".into();
    manifest
        .versions
        .get_or_insert_with(BTreeMap::new)
        .insert("neoforge".into(), "26.2.0.88".into());
    fs::write(setup.root.join("pack.toml"), manifest.to_toml_string()).unwrap();
}

/// Os textos de todos os itens, um por linha.
async fn tool_lines(tools: &PackTools<'_>, name: &str, args: Value) -> String {
    let output = tools.call(name, &args).await.unwrap();
    let lines: Vec<&str> = output.items.iter().map(|item| item.text.as_str()).collect();
    lines.join("\n")
}

/// pa-14: a config, o log e o crash report que o Sculk lê também trazem o endereço de um servidor
/// depois de "Forge". As versões do NeoForge continuam inteiras, também num log de outra linha.
#[tokio::test]
async fn endereco_depois_do_loader_some_do_que_as_ferramentas_leem() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    write_neoforge_pack(&setup);
    let config = "motd = \"Servidor Forge 203.0.113.7\"\nnota = \"feito no NeoForge 26.2.0.88\"\n";
    add_file(&setup.root, "config/servidor.toml", config);
    let session = crashed_session(&setup.state, setup.pack);
    let dirs = warden_instance::InstanceDirs::for_pack(&setup.state.paths, setup.pack);
    let log = "Carregando neoforge-26.1.0.5-universal.jar\n\
               Usando NeoForge 26.1.0.5\n\
               Mod X requires neoforge 26.2.0.95 or above\n\
               Conectado: servidor Forge 203.0.113.7\n";
    let log_file = dirs.state_dir.join("sessions").join(&session);
    fs::write(log_file.join("output.log"), log).unwrap();
    let crash = dirs.game_dir.join("crash-reports");
    fs::write(crash.join("crash-2026-10-03_21.14.07-server.txt"), log).unwrap();
    let clean = log.replace(SERVER_IP, "<ip>");
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);

    let read = tool_lines(
        &tools,
        "read_config",
        json!({ "path": "config/servidor.toml" }),
    )
    .await;
    assert_eq!(read, config.replace(SERVER_IP, "<ip>").trim_end());
    let searched = tool_lines(&tools, "search_configs", json!({ "query": "motd" })).await;
    assert_eq!(searched, "motd = \"Servidor Forge <ip>\"");
    let range = json!({ "session_id": session, "from": 1, "to": 4 });
    let id = json!({ "session_id": session });
    assert_eq!(
        tool_lines(&tools, "read_log", range).await,
        clean.trim_end()
    );
    let search = json!({ "session_id": session, "query": "forge" });
    assert_eq!(
        tool_lines(&tools, "search_log", search).await,
        clean.trim_end()
    );
    assert_eq!(
        tool_lines(&tools, "get_crash_report", id).await,
        clean.trim_end()
    );
}

/// pa-14 e pa-15: a nota, o texto do consentimento, as perguntas e os pedidos à IA saem sem o
/// endereço e com as versões do pack.
#[tokio::test]
async fn endereco_depois_do_loader_some_do_que_a_pessoa_escreve() {
    let setup = setup(Box::new(|_, _| no_conclusion())).await;
    write_neoforge_pack(&setup);
    let request = AiPreviewRequest {
        symptom: AiSymptom::Other,
        source: AiSource::PackOnly,
        note: Some(LOADER_QUESTION.to_owned()),
        mode: None,
    };
    let preview = preview_impl(&setup.state, setup.pack, request)
        .await
        .unwrap();
    for kept in [
        LOADER_CLEAN,
        "versão 1.2.0.5",
        "Minecraft 26.2, neoforge 26.2.0.88",
    ] {
        assert!(preview.text.contains(kept), "{kept}: {}", preview.text);
    }
    assert_eq!(stored_note(&setup, &preview).await, LOADER_CLEAN);

    let id = answered(&setup, None).await;
    let question = format!("{LOADER_QUESTION}. Na 1.2.0.5 o neoforge 26.2.0.95 serve?");
    let clean = question.replace(SERVER_IP, "<ip>");
    send_impl(&setup.state, setup.pack, &id, &question, None).unwrap();
    assert!(!saved(&setup, &id).contains(SERVER_IP));
    run_impl(&setup.state, setup.pack, &id, noop())
        .await
        .unwrap();
    let sent = generated(&setup.seen);
    assert_eq!(last_user_text(sent.last().unwrap()), clean);
    assert!(!sent.concat().contains(SERVER_IP));

    // Uma pergunta guardada pela versão anterior fica limpa ao abrir.
    let store = ConversationStore::new(setup.state.paths.ai_dir(setup.pack));
    let mut old = store.load(&id).unwrap();
    push_question(&mut old, question);
    old.turns[2].answer = old.turns[1].answer.clone();
    store.save(&old).unwrap();
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.turns[1].question, clean);
    assert_eq!(view.turns[2].question, clean);
    assert!(!saved(&setup, &id).contains(SERVER_IP));
}

/// pa-14: o caminho da config também tem o endereço. A proposta com o apelido que a ferramenta
/// mostrou acha o arquivo de verdade: as duas usam a mesma redação.
#[tokio::test]
async fn proposta_acha_a_config_com_o_endereco_depois_do_loader_no_caminho() {
    use warden_ai::proposals::ProposalKind;

    let setup = setup(Box::new(|_, _| unreachable!())).await;
    write_neoforge_pack(&setup);
    let file = "config/Forge 203.0.113.7/hud.toml";
    add_file(&setup.root, file, "escala = 2\n");
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let found = tools
        .call("search_configs", &json!({ "query": "escala" }))
        .await
        .unwrap();
    let id = found.items[0].id.as_str();
    assert!(!id.contains(SERVER_IP), "{id}");
    let change = ProposalKind::EditConfig {
        path: id
            .trim_start_matches("config:")
            .trim_end_matches("#L1")
            .to_owned(),
        key: vec!["escala".into()],
        value: "3".into(),
    };
    let summary = tools.check_proposal(&change).await.unwrap();
    assert_eq!(summary.to.as_deref(), Some("3"));
}

/// pa-14: numa config, a versão que uma linha escreve colada ao nome do loader vale nas outras,
/// como num log. O endereço continua fora.
#[tokio::test]
async fn config_lida_inteira_ensina_a_versao_do_loader() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    write_neoforge_pack(&setup);
    let config = "arquivo = \"neoforge-26.1.0.5.jar\"\n\
                  nota = \"feito no NeoForge 26.1.0.5\"\n\
                  motd = \"Servidor Forge 203.0.113.7\"\n";
    add_file(&setup.root, "config/servidor.toml", config);
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let args = json!({ "path": "config/servidor.toml" });
    assert_eq!(
        tool_lines(&tools, "read_config", args).await,
        config.replace(SERVER_IP, "<ip>").trim_end()
    );
}

/// pa-14: a sessão guarda o loader do dia do teste. Com o pack já em outra linha do NeoForge, a
/// versão antiga continua no que o Sculk lê e no texto inicial.
#[tokio::test]
async fn teste_antigo_mostra_a_versao_do_loader_que_tinha() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    write_neoforge_pack(&setup);
    let session = crashed_session(&setup.state, setup.pack);
    let dir = crate::test_session::session_dir(&setup.state.paths, setup.pack, &session).unwrap();
    let mut record = dir.read_record().unwrap();
    record.game = warden_launcher::GameSpec::new(
        "26.1",
        warden_launcher::LoaderSpec::NeoForge {
            version: "26.1.0.5".into(),
        },
    )
    .unwrap();
    dir.write_record(&record).unwrap();
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let expected = "Minecraft 26.1, NeoForge-26.1.0.5, Java 17";

    let listed = tool_lines(&tools, "list_sessions", json!({})).await;
    assert!(listed.contains(expected), "{listed}");
    let one = tool_lines(&tools, "get_session", json!({ "session_id": session })).await;
    assert!(one.contains(expected), "{one}");
    let request = AiPreviewRequest {
        symptom: AiSymptom::Other,
        source: AiSource::LastCrash,
        note: Some(LOADER_QUESTION.to_owned()),
        mode: None,
    };
    let preview = preview_impl(&setup.state, setup.pack, request)
        .await
        .unwrap();
    let (_, analyzed) = preview.text.split_once("Analisar:").unwrap();
    assert!(analyzed.contains(expected), "{analyzed}");
    assert!(preview.text.contains(LOADER_CLEAN), "{}", preview.text);
}

/// As linhas de `text` como a config `file` sai das ferramentas: o id com o número e o texto.
fn config_lines(file: &str, text: &str) -> Vec<(String, String)> {
    text.lines()
        .enumerate()
        .map(|(index, line)| (format!("config:{file}#L{}", index + 1), line.to_owned()))
        .collect()
}

/// Os itens que uma ferramenta devolveu: o id e o texto.
async fn tool_items(tools: &PackTools<'_>, name: &str, args: Value) -> Vec<(String, String)> {
    let output = tools.call(name, &args).await.unwrap();
    let items = output.items.into_iter();
    items.map(|item| (item.id, item.text)).collect()
}

/// x5-3: a config saía linha a linha, e a senha na linha de baixo da chave chegava ao redator sem
/// ela. O número das linhas, que a IA cita, não muda.
#[tokio::test]
async fn senha_na_linha_de_baixo_some_da_config_lida_e_da_busca_pelo_nome() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let cases = [
        // Linha mais recuada, também com o fim de linha do Windows.
        (
            "config/bot.yml",
            "password:\n  minhasenha\nporta: 1",
            "password:\n  <segredo>\nporta: 1",
        ),
        (
            "config/windows.yml",
            "password:\r\n\r\n  minhasenha\r\nporta: 1\r\n",
            "password:\r\n\r\n  <segredo>\r\nporta: 1\r\n",
        ),
        // Lista do Forge.
        (
            "config/forge.cfg",
            "S:password <\n    minhasenha\n >\nI:porta=1\n",
            "S:password <\n    <segredo>\n >\nI:porta=1\n",
        ),
        // Item de lista YAML na coluna da chave.
        (
            "config/lista.yml",
            "senha:\n- minhasenha\n- outra minhasenha\nporta: 1\n",
            "senha:\n- <segredo>\n- <segredo>\nporta: 1\n",
        ),
        // Blocos do YAML.
        (
            "config/blocos.yml",
            "token: |\n  a: minhasenha\n\n  b\nsecret: >-\n  minhasenha\nporta: 1\n",
            "token: <segredo>\n  <segredo>\n\n  <segredo>\nsecret: >-\n  <segredo>\nporta: 1\n",
        ),
        // Barra invertida no fim.
        (
            "config/bot.properties",
            "password=abc\\\r\nminhasenha\\\r\nfim\r\nporta=1\r\n",
            "password=<segredo>\r\n<segredo>\r\n<segredo>\r\nporta=1\r\n",
        ),
        // Sem valor nenhum: a linha seguinte é de outra chave.
        (
            "config/rcon.properties",
            "rcon.password=\nrcon.port=25575\n",
            "rcon.password=\nrcon.port=25575\n",
        ),
    ];
    for (file, text, _) in cases {
        add_file(&setup.root, file, text);
    }
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    for (file, text, expected) in cases {
        let expected = config_lines(file, expected);
        assert_eq!(expected.len(), text.lines().count(), "{file}");
        let read = tool_items(&tools, "read_config", json!({ "path": file })).await;
        assert_eq!(read, expected, "read_config {file}");
        let found = tool_items(&tools, "search_configs", json!({ "query": file })).await;
        assert_eq!(found, expected, "search_configs {file}");
    }
}

/// x5-3: a busca procura no texto do arquivo e mostra a linha de mesmo número já redigida, também
/// quando o resultado vem de mais de um arquivo.
#[tokio::test]
async fn busca_nas_configs_mostra_a_linha_do_arquivo_redigido_inteiro() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    for file in ["config/a.yml", "config/b.yml"] {
        add_file(
            &setup.root,
            file,
            "porta: 1\npassword:\n  minhasenha longa\n",
        );
    }
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    for (query, line, shown) in [
        ("password", 2, "password:"),
        ("PORTA", 1, "porta: 1"),
        ("minhasenha", 3, "  <segredo>"),
    ] {
        let found = tool_items(&tools, "search_configs", json!({ "query": query })).await;
        let expected = ["a", "b"].map(|name| {
            (
                format!("config:config/{name}.yml#L{line}"),
                shown.to_owned(),
            )
        });
        assert_eq!(found, expected, "{query}");
    }
}

/// x5-3: cada linha de config passa duas vezes pela redação. Com o nome de jogador padrão, a
/// segunda poria um marcador dentro do outro; numa chave só com comentário, um ao lado do outro.
#[tokio::test]
async fn marcadores_nao_dobram_nas_linhas_de_config() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    set_player_name(&setup.state, "Jogador");
    let file = "config/bot.yml";
    add_file(
        &setup.root,
        file,
        "dono: Jogador\nservidor: 203.0.113.7\ntoken: # do bot\n  minhasenha\npassword: a b # do Jogador\n",
    );
    let expected = config_lines(
        file,
        "dono: <jogador>\nservidor: <ip>\ntoken: <segredo>\n  <segredo>\npassword: <segredo> # do <jogador>\n",
    );
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    for (name, args) in [
        ("read_config", json!({ "path": file })),
        ("search_configs", json!({ "query": file })),
    ] {
        assert_eq!(tool_items(&tools, name, args).await, expected, "{name}");
    }
}

/// x5-3: o arquivo redigido inteiro não põe à vista, na busca, o que a linha sozinha esconderia: a
/// versão que outra linha ensina só vale na config aberta.
#[tokio::test]
async fn busca_nas_configs_nao_mostra_mais_do_que_a_linha_sozinha() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    write_neoforge_pack(&setup);
    let config = "arquivo = \"neoforge-26.1.0.5.jar\"\nnota = \"NeoForge 26.1.0.5\"\n";
    add_file(&setup.root, "config/servidor.toml", config);
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let found = tool_lines(&tools, "search_configs", json!({ "query": "nota" })).await;
    assert_eq!(found, "nota = \"NeoForge <ip>\"");
}

/// x5-4: com o arquivo redigido inteiro, o fim da linha de cima tomava o nome da chave de baixo pelo
/// valor, e a senha (ou o nome) que a linha sozinha escondia chegava à IA.
#[tokio::test]
async fn linha_de_cima_nao_poe_a_vista_o_valor_da_config_de_baixo() {
    let setup = setup(Box::new(|_, _| unreachable!())).await;
    let pairs = [
        ("# Tipo do token: bearer", "password: abcsenha", "abcsenha"),
        ("auth-token: Bearer", "webhook-secret: hunter2", "hunter2"),
        (
            "authToken = Bearer",
            "clientSecret = \"abc senha\"",
            "senha",
        ),
        ("# Database hostname:", "hostname: db.ana.net", "db.ana.net"),
        ("bind-hostname=", "public-hostname=pc-da-ana", "pc-da-ana"),
        ("user.name =", "user.name = joao", "joao"),
        ("--accessToken", "--session abc123", "abc123"),
        ("--username", "--username joao", "joao"),
    ];
    let mut cases = Vec::new();
    for (pair, (above, below, value)) in (1..).zip(pairs) {
        for (name, end) in [("lf", "\n"), ("crlf", "\r\n")] {
            let file = format!("config/par-{pair}-{name}.yml");
            let text = format!("{above}{end}{below}{end}porta: 1{end}");
            add_file(&setup.root, &file, &text);
            cases.push((file, below, value));
        }
    }
    let tools = PackTools::new(&setup.state, setup.pack, setup.root.clone(), None);
    let mut leaks = Vec::new();
    for (file, below, value) in cases {
        let all = [1, 2, 3].map(|line| format!("config:{file}#L{line}"));
        for (name, args) in [
            ("read_config", json!({ "path": file })),
            ("search_configs", json!({ "query": file })),
        ] {
            let items = tool_items(&tools, name, args).await;
            assert!(items.iter().map(|(id, _)| id).eq(&all), "{name}: {items:?}");
            if items.iter().any(|(_, text)| text.contains(value)) {
                leaks.push((name, items));
            }
        }
        // Pela linha de baixo: a dos dois arquivos do par.
        let items = tool_items(&tools, "search_configs", json!({ "query": below })).await;
        assert_eq!(items.len(), 2, "{below}: {items:?}");
        assert!(items.iter().any(|(id, _)| *id == all[1]), "{items:?}");
        if items.iter().any(|(_, text)| text.contains(value)) {
            leaks.push(("search_configs pela linha", items));
        }
    }
    assert!(leaks.is_empty(), "{leaks:#?}");
}
