//! As propostas no app, sobre um pack de verdade numa pasta temporária, com o Gemini simulado e
//! o packwiz de `binaries/` (CA-T14-12): a proposta não muda nada até **Aplicar**; Aplicar
//! mostra a diferença, grava só aquela linha e cria o ponto de segurança; **Descartar** não grava
//! nada (hash da pasta antes e depois); o pack mudado depois da diferença não é gravado.

use std::fs;

use serde_json::{Value, json};
use warden_ai::proposals::{ProposalKind, ProposalState};
use warden_ai::tools::{AiPermissions, ToolSource as _};
use warden_project::configs::LineEnding;
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo};
use wiremock::matchers::{method, path as url_path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::*;
use crate::ai_tools::tests::{Setup, calls, folder_hash, noop, setup};
use crate::commands::ai::{
    AiPreviewRequest, AiSource, get_impl, preview_impl, run_impl, start_impl,
};
use crate::commands::inventory::tests::{packwiz_binary, test_packwiz};

const CONFIG: &str = "config/create-common.toml";

fn propose(value: &str) -> (&'static str, Value) {
    (
        "propose_edit_config",
        json!({ "path": CONFIG, "key": ["trains", "maxAssemblyLength"], "value": value,
                "motivo": "Trens longos travam o servidor.",
                "evidencias": [{ "id": "config:config/create-common.toml#L2", "citacao": "maxAssemblyLength = 128" }] }),
    )
}

/// A IA lê a config, propõe dois valores para a mesma chave e responde.
fn script() -> crate::ai_tools::tests::Script {
    Box::new(|n, _| match n {
        0 => calls(&[("read_config", json!({ "path": CONFIG }))]),
        1 => calls(&[propose("256"), propose("512")]),
        _ => calls(&[(
            "responder",
            json!({ "resumo": "Aumentar o limite de montagem dos trens deve resolver.", "semConclusao": false,
                    "achados": [], "propostas": [] }),
        )]),
    })
}

/// Conversa rodada até a resposta, com o pack versionado (para o ponto de segurança).
async fn conversation(setup: &Setup) -> String {
    PackRepo::init(
        &setup.root,
        InitialPoint::Created,
        &Identity::for_pack("Kriticales", None),
        Moment::new(1_790_787_600, -180),
    )
    .unwrap();
    let preview = preview_impl(
        &setup.state,
        setup.pack,
        AiPreviewRequest {
            symptom: warden_ai::conversation::AiSymptom::CrashInWorld,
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
    id
}

#[tokio::test]
async fn ca_t14_12_so_aplicar_grava_so_aquela_linha_com_ponto_de_seguranca_e_descartar_nada() {
    let Some(binary) = packwiz_binary() else {
        return;
    };
    let setup = setup(script()).await;
    let cli = test_packwiz(&setup.state, binary);
    let config_path = setup.root.join(CONFIG);
    let original = fs::read_to_string(&config_path).unwrap();
    let id = conversation(&setup).await;
    let untouched = folder_hash(&setup.root);

    // A IA propôs: dois cartões pendentes, nada mudou no pack.
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.proposals.len(), 2, "{:?}", view.turns[0].steps);
    assert!(
        view.proposals
            .iter()
            .all(|p| p.state == ProposalState::Pending)
    );
    assert_eq!(view.proposals[0].summary.from.as_deref(), Some("128"));
    assert_eq!(view.proposals[0].summary.to.as_deref(), Some("256"));
    assert_eq!(view.summary.pending_proposals, 2);
    assert_eq!(folder_hash(&setup.root), untouched);

    // Aplicar mostra a diferença exata; mostrar não grava.
    let review = review(&setup.state, setup.pack, &id, "p1").await.unwrap();
    assert!(review.changes_pack);
    let ProposalPreview::EditConfig {
        before, after, key, ..
    } = &review.preview
    else {
        panic!("{:?}", review.preview);
    };
    assert_eq!(key, "trains.maxAssemblyLength");
    assert_eq!(before, &original);
    assert_eq!(after, &original.replace("= 128", "= 256"));
    assert_eq!(folder_hash(&setup.root), untouched);

    // Descartar a outra: nada é gravado na pasta do pack.
    let discarded = discard(&setup.state, setup.pack, &id, "p2").unwrap();
    assert!(matches!(discarded.state, ProposalState::Discarded { .. }));
    assert_eq!(folder_hash(&setup.root), untouched);

    // Aplicar com o token do que foi mostrado: só aquela linha muda, com ponto de segurança.
    let repo = PackRepo::open(&setup.root).unwrap();
    assert!(repo.safety_points().unwrap().is_empty());
    let applied = apply_using(
        &setup.state,
        setup.pack,
        &id,
        "p1",
        &review.token,
        Some(&cli),
    )
    .await
    .unwrap();
    let written = fs::read_to_string(&config_path).unwrap();
    let changed: Vec<(&str, &str)> = original
        .lines()
        .zip(written.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(
        changed,
        [("maxAssemblyLength = 128", "maxAssemblyLength = 256")]
    );
    assert_eq!(original.lines().count(), written.lines().count());
    let points = repo.safety_points().unwrap();
    assert_eq!(points.len(), 1);
    assert!(
        points[0].reason.contains("proposta da IA"),
        "{}",
        points[0].reason
    );
    assert_eq!(
        applied.safety_point.as_deref(),
        Some(points[0].name.as_str())
    );
    assert!(matches!(
        applied.proposal.state,
        ProposalState::Applied { .. }
    ));

    // Decidida não muda mais; a conversa guarda as duas decisões.
    let again = apply_using(
        &setup.state,
        setup.pack,
        &id,
        "p1",
        &review.token,
        Some(&cli),
    )
    .await;
    assert_eq!(
        again.unwrap_err().code,
        AppError::from_domain(&warden_ai::Error::ProposalDecided { id: "p1".into() }).code
    );
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert!(matches!(
        view.proposals[0].state,
        ProposalState::Applied { .. }
    ));
    assert!(matches!(
        view.proposals[1].state,
        ProposalState::Discarded { .. }
    ));
    assert_eq!(view.summary.pending_proposals, 0);
}

#[tokio::test]
async fn pack_mudado_depois_da_diferenca_nao_e_gravado() {
    let Some(binary) = packwiz_binary() else {
        return;
    };
    let setup = setup(script()).await;
    let cli = test_packwiz(&setup.state, binary);
    let id = conversation(&setup).await;
    let review = review(&setup.state, setup.pack, &id, "p1").await.unwrap();
    // Alguém mudou a config depois de a diferença aparecer.
    let config_path = setup.root.join(CONFIG);
    let edited = fs::read_to_string(&config_path)
        .unwrap()
        .replace("= 128", "= 64");
    fs::write(&config_path, &edited).unwrap();
    let before = folder_hash(&setup.root);
    let stale = apply_using(
        &setup.state,
        setup.pack,
        &id,
        "p1",
        &review.token,
        Some(&cli),
    )
    .await;
    assert_eq!(
        stale.unwrap_err().code,
        AppError::from_domain(&warden_ai::Error::ProposalStale { id: "p1".into() }).code
    );
    assert_eq!(
        folder_hash(&setup.root),
        before,
        "nada gravado, nem ponto de segurança"
    );
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.proposals[0].state, ProposalState::Pending);
}

#[tokio::test]
async fn proposta_com_chave_inexistente_volta_para_a_ia() {
    let setup = setup(Box::new(|n, _| match n {
        0 => calls(&[("read_config", json!({ "path": CONFIG }))]),
        1 => calls(&[(
            "propose_edit_config",
            json!({ "path": CONFIG, "key": ["trains", "naoExiste"], "value": "1", "motivo": "x",
                    "evidencias": [{ "id": "config:config/create-common.toml#L2", "citacao": "maxAssemblyLength" }] }),
        )]),
        _ => calls(&[(
            "responder",
            json!({ "resumo": "Não achei a causa com o que vi.", "semConclusao": true, "achados": [], "propostas": [] }),
        )]),
    }))
    .await;
    let id = conversation(&setup).await;
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert!(view.proposals.is_empty());
    let step = view.turns[0]
        .steps
        .iter()
        .find(|step| step.name == "propose_edit_config")
        .unwrap();
    assert!(!step.ok);
    assert!(
        step.sent.contains("trains.naoExiste não existe"),
        "{}",
        step.sent
    );
}

fn content(text: &str) -> warden_project::configs::ConfigContent {
    warden_project::configs::ConfigContent {
        path: "config/x.toml".into(),
        text: Some(text.into()),
        hash: "h".into(),
        size: 0,
        line_ending: LineEnding::Crlf,
        read_only: None,
        modified_at_ms: None,
    }
}

#[test]
fn edicao_de_config_no_windows_mantem_o_crlf_e_o_resto_do_arquivo() {
    let text =
        "# Limite\r\n[general]\r\n\t#Range: 1 ~ 512\r\n\tmaxChunks = 900\r\n\tname = \"x\"\r\n";
    let prepared =
        edit_config(content(text), &["general".into(), "maxChunks".into()], "2").unwrap();
    let ProposalPreview::EditConfig { after, .. } = &prepared.preview else {
        panic!();
    };
    assert_eq!(after, &text.replace("maxChunks = 900", "maxChunks = 2"));
    assert_eq!(prepared.summary.from.as_deref(), Some("900"));
    let Action::EditConfig { hash, .. } = &prepared.action else {
        panic!();
    };
    assert_eq!(
        hash, "h",
        "a gravação confere o arquivo lido para a diferença"
    );

    for (key, value) in [
        (vec!["general", "maxChunks"], "muitos"),
        (vec!["general", "nada"], "1"),
        (vec!["general", "maxChunks"], "900"),
    ] {
        let key: Vec<String> = key.into_iter().map(ToOwned::to_owned).collect();
        assert!(
            edit_config(content(text), &key, value).is_err(),
            "{key:?} = {value}"
        );
    }
    let flag = "[a]\nligado = true\n";
    let prepared = edit_config(content(flag), &["a".into(), "ligado".into()], "false").unwrap();
    assert!(
        matches!(&prepared.preview, ProposalPreview::EditConfig { after, .. } if after == "[a]\nligado = false\n")
    );
    assert!(edit_config(content(flag), &["a".into(), "ligado".into()], "talvez").is_err());
}

#[test]
fn areas_relidas_pela_interface() {
    let config = ProposalKind::EditConfig {
        path: CONFIG.into(),
        key: vec![],
        value: String::new(),
    };
    assert_eq!(areas_of(&config), [PackArea::Configs, PackArea::History]);
    assert_eq!(
        areas_of(&ProposalKind::RemoveMod {
            path: "mods/a.pw.toml".into()
        }),
        [PackArea::Inventory, PackArea::History]
    );
    assert!(areas_of(&ProposalKind::RunTest).is_empty());
}

const MOD: &str = "mods/create.pw.toml";

/// Uma versão do mod no Modrinth simulado (o ID é também o número).
fn version(id: &str, kind: &str, loader: &str, date: &str) -> Value {
    json!({
        "id": id, "project_id": "PROJ0000", "name": id, "version_number": id,
        "version_type": kind, "game_versions": ["1.20.1"], "loaders": [loader],
        "date_published": date,
        "files": [{
            "hashes": { "sha1": "1".repeat(40), "sha512": "cd".repeat(64) },
            "url": format!("https://cdn.modrinth.com/data/PROJ0000/{id}.jar"),
            "filename": format!("{id}.jar"), "primary": true, "size": 10
        }],
        "dependencies": []
    })
}

/// `GET /v2/versions?ids=[...]`: só as pedidas.
struct ByIds(Vec<Value>);

impl Respond for ByIds {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let ids = request
            .url
            .query_pairs()
            .find(|(key, _)| key == "ids")
            .map(|(_, value)| serde_json::from_str::<Vec<String>>(&value).unwrap())
            .unwrap_or_default();
        let found: Vec<&Value> = self
            .0
            .iter()
            .filter(|version| ids.iter().any(|id| version["id"] == id.as_str()))
            .collect();
        ResponseTemplate::new(200).set_body_json(found)
    }
}

/// O pack com o mod instalado na versão `installed` e o Modrinth simulado: `listed` são as
/// versões do projeto que servem para o pack; `others`, as que só saem pelo ID.
async fn with_modrinth(
    installed: &str,
    listed: Vec<Value>,
    others: Vec<Value>,
) -> (Setup, MockServer) {
    let mut setup = setup(Box::new(|_, _| unreachable!("nada pode ir à IA"))).await;
    let metafile = warden_packwiz::Metafile::modrinth(
        &warden_packwiz::ModrinthFile {
            title: "Create".into(),
            project_id: "PROJ0000".into(),
            version_id: installed.into(),
            filename: format!("{installed}.jar"),
            url: format!("https://cdn.modrinth.com/data/PROJ0000/{installed}.jar"),
            hash_format: warden_packwiz::HashFormat::Sha512,
            hash: "cd".repeat(64),
        },
        warden_packwiz::Side::Both,
    );
    fs::write(setup.root.join(MOD), metafile.to_toml_string()).unwrap();

    let mut project: Value = serde_json::from_str(include_str!(
        "../../../../../../crates/warden-modrinth/tests/fixtures/http/2026-10-04-project-sodium.json"
    ))
    .unwrap();
    project["id"] = json!("PROJ0000");
    let server = MockServer::start().await;
    let by_id = listed.iter().cloned().chain(others).collect();
    for (route, response) in [
        ("/v2/projects", json!([project])),
        ("/v2/project/PROJ0000/version", json!(listed)),
    ] {
        Mock::given(method("GET"))
            .and(url_path(route))
            .respond_with(ResponseTemplate::new(200).set_body_json(response))
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(url_path("/v2/versions"))
        .respond_with(ByIds(by_id))
        .mount(&server)
        .await;
    let http = warden_http::HttpClient::new(warden_http::HttpConfig::for_version("1")).unwrap();
    setup.state.modrinth = warden_modrinth::ModrinthClient::with_base_url(
        http,
        &format!("{}/v2/", server.uri()),
        None,
    )
    .unwrap();
    (setup, server)
}

/// O que a IA recebe ao propor: a versão do cartão, ou a frase da recusa.
async fn proposed(setup: &Setup, change: ProposalKind) -> Result<String, String> {
    PackTools::new(&setup.state, setup.pack, setup.root.clone(), None)
        .check_proposal(&change)
        .await
        .map(|summary| summary.to.unwrap())
}

fn update() -> ProposalKind {
    ProposalKind::UpdateMod { path: MOD.into() }
}

const JAN: &str = "2026-01-01T00:00:00Z";
const FEB: &str = "2026-02-01T00:00:00Z";
const MAR: &str = "2026-03-01T00:00:00Z";

/// Como na verificação de atualizações (CA-T10-03): só o canal escolhido em Configurações.
#[tokio::test]
async fn atualizar_so_propoe_versao_do_canal_escolhido() {
    let alpha = || version("2.9.0", "alpha", "fabric", MAR);
    let installed = || version("2.8.17", "release", "fabric", JAN);

    let (setup, _server) = with_modrinth("2.8.17", vec![alpha(), installed()], vec![]).await;
    let refused = proposed(&setup, update()).await.unwrap_err();
    assert!(refused.contains("já está na versão 2.8.17"), "{refused}");
    // Pedida pelo número, a alfa continua valendo: quem decide é o usuário, com o canal à vista.
    let explicit = ProposalKind::ChangeVersion {
        path: MOD.into(),
        version: "2.9.0".into(),
    };
    assert_eq!(proposed(&setup, explicit).await.unwrap(), "2.9.0");
    // Com beta e alfa ligadas em Configurações, a mais nova é a alfa.
    setup
        .state
        .settings
        .update(crate::settings::SettingsPatch {
            show_prerelease_versions: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(proposed(&setup, update()).await.unwrap(), "2.9.0");

    let stable = version("2.8.21", "release", "fabric", FEB);
    let (setup, _server) =
        with_modrinth("2.8.17", vec![alpha(), stable, installed()], vec![]).await;
    assert_eq!(proposed(&setup, update()).await.unwrap(), "2.8.21");
}

/// Num `NeoForge` 1.20.1, a lista traz as versões `NeoForge` antes das `Forge` mais novas.
#[tokio::test]
async fn atualizar_nunca_propoe_versao_mais_antiga() {
    let (setup, _server) = with_modrinth(
        "forge-2",
        vec![
            version("neo-1", "release", "neoforge", JAN),
            version("forge-2", "release", "forge", FEB),
        ],
        vec![],
    )
    .await;
    let manifest = setup.root.join("pack.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let neoforge = text.replace("fabric = \"0.16.10\"", "neoforge = \"47.1.106\"");
    assert_ne!(text, neoforge);
    fs::write(&manifest, neoforge).unwrap();
    let refused = proposed(&setup, update()).await.unwrap_err();
    assert!(refused.contains("já está na versão forge-2"), "{refused}");
}

/// A instalada fora da lista: achada pelo ID, dá para comparar as datas; sumida da fonte, não
/// dá para saber o que é mais novo, e a proposta é recusada.
#[tokio::test]
async fn atualizar_com_a_instalada_fora_das_compativeis() {
    let stable = || version("2.8.21", "release", "fabric", FEB);
    let mut other_minecraft = version("2.8.17", "release", "fabric", JAN);
    other_minecraft["game_versions"] = json!(["1.19.2"]);

    let (setup, _server) =
        with_modrinth("2.8.17", vec![stable()], vec![other_minecraft.clone()]).await;
    assert_eq!(proposed(&setup, update()).await.unwrap(), "2.8.21");

    other_minecraft["date_published"] = json!(MAR);
    let (setup, _server) = with_modrinth("2.8.17", vec![stable()], vec![other_minecraft]).await;
    let refused = proposed(&setup, update()).await.unwrap_err();
    assert!(refused.contains("mais nova que a instalada"), "{refused}");

    let (setup, _server) = with_modrinth("2.8.17", vec![stable()], vec![]).await;
    let refused = proposed(&setup, update()).await.unwrap_err();
    assert!(refused.contains("propose_change_version"), "{refused}");
}

/// app-ia-11: a config com o nome do jogador no caminho vai à IA com um apelido, e a proposta
/// feita com ele grava o arquivo de verdade.
#[tokio::test]
async fn proposta_para_config_com_o_nome_do_jogador_grava_o_arquivo_certo() {
    const PERSONAL: &str = "config/Steve_42/hud.toml";
    let Some(binary) = packwiz_binary() else {
        return;
    };
    let setup = setup(Box::new(|n, request| match n {
        0 => calls(&[("read_log", json!({ "session_id": "x", "from": 1, "to": 1 }))]),
        1 => calls(&[("search_configs", json!({ "query": "escala" }))]),
        2 => {
            let last = request["contents"].as_array().unwrap().last().unwrap();
            let id = last["parts"][0]["functionResponse"]["response"]["itens"][0]["id"]
                .as_str()
                .unwrap();
            let path = id.trim_start_matches("config:").trim_end_matches("#L1");
            calls(&[(
                "propose_edit_config",
                json!({ "path": path, "key": ["escala"], "value": "3", "motivo": "x",
                        "evidencias": [{ "id": id, "citacao": "escala = 2" }] }),
            )])
        }
        _ => calls(&[(
            "responder",
            json!({ "resumo": "Aumentar a escala.", "semConclusao": false, "achados": [], "propostas": [] }),
        )]),
    }))
    .await;
    let cli = test_packwiz(&setup.state, binary);
    crate::ai_tools::tests::add_file(&setup.root, PERSONAL, "escala = 2\n");
    crate::ai_tools::tests::set_player(&setup.state);
    let id = conversation(&setup).await;

    // Nenhum pedido levou o nome.
    for (url, body) in setup.seen.lock().unwrap().iter() {
        assert!(!body.contains("Steve_42"), "{url}");
    }
    let view = get_impl(&setup.state, setup.pack, &id).await.unwrap();
    assert_eq!(view.proposals.len(), 1, "{:?}", view.turns[0].steps);
    // O cartão e a diferença são para a pessoa: mostram o caminho de verdade.
    assert_eq!(
        view.proposals[0].summary.target.as_deref(),
        Some("config/Steve_42/hud.toml: escala")
    );
    let review = review(&setup.state, setup.pack, &id, "p1").await.unwrap();
    assert!(
        matches!(&review.preview, ProposalPreview::EditConfig { path, .. } if path == PERSONAL)
    );
    let token = &review.token;
    apply_using(&setup.state, setup.pack, &id, "p1", token, Some(&cli))
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(setup.root.join(PERSONAL)).unwrap(),
        "escala = 3\n"
    );
}

/// pb-28: o ponto de segurança já existe quando a gravação falha; o Histórico é avisado assim
/// mesmo.
#[tokio::test]
async fn proposta_que_falha_depois_do_ponto_de_seguranca_avisa_o_historico() {
    let setup = setup(script()).await;
    // Um packwiz que não existe: a gravação falha depois de o ponto ser criado.
    let broken = Packwiz::new(
        setup.dir.path().join("sem-packwiz"),
        setup.state.paths.packwiz_cache_dir(),
        setup.state.paths.packwiz_config_file(),
    );
    let id = conversation(&setup).await;
    let review = review(&setup.state, setup.pack, &id, "p1").await.unwrap();
    let mut told = Vec::new();
    let result = apply_notifying(
        &setup.state,
        setup.pack,
        &id,
        "p1",
        &review.token,
        Some(&broken),
        |areas| told.extend(areas),
    )
    .await;
    assert!(result.is_err(), "{result:?}");
    let repo = PackRepo::open(&setup.root).unwrap();
    assert_eq!(repo.safety_points().unwrap().len(), 1);
    assert!(told.contains(&PackArea::History), "{told:?}");
}
