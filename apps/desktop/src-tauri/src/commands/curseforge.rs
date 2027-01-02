//! Domínio `curseforge` no app (ARCHITECTURE §4.1 e §14; P1-04).
//!
//! - O testador da chave: o "Testar" de Configurações → Chaves e contas (`secrets_test`) confere
//!   a chave da CurseForge na API (`GET /v1/games/432`). Chave recusada →
//!   `curseforge.CURSEFORGE_KEY_INVALID` ("A CurseForge recusou a chave.", CA-T21-02).
//! - `curseforge_icons`: as imagens dos projetos que a lista de Mods mostra (SPEC T06). Não
//!   recebe o pack e nunca pede a trava; nada da resposta vai para o disco.

use secrecy::SecretString;
use serde::Serialize;
use tauri::State;
use warden_curseforge::CurseforgeClient;
use warden_discovery::images::proxy_url;
use warden_http::{HttpClient, HttpConfig};
use warden_project::add::curseforge::icon_of;

use crate::commands::add_curseforge::ready_client_with_key;
use crate::commands::secrets::SecretTester;
use crate::error::AppError;
use crate::state::AppState;

/// A imagem de um projeto da CurseForge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CurseforgeIcon {
    /// ID do projeto.
    pub(crate) project_id: String,
    /// Endereço `warden-img://`: a imagem passa pelo app e não vai para o cache do WebView.
    pub(crate) icon_url: String,
}

/// As imagens dos projetos `project_ids`. Sem chave, ou com uma que a API recusou, nenhum pedido
/// sai e a lista vem vazia. Cofre que não abre e falha da API são erro: a interface tenta de novo.
/// Projeto sem imagem (ou que não existe mais) fica de fora.
#[tauri::command]
#[specta::specta]
pub(crate) async fn curseforge_icons(
    state: State<'_, AppState>,
    project_ids: Vec<String>,
) -> Result<Vec<CurseforgeIcon>, AppError> {
    icons_impl(&state, &project_ids).await.inspect_err(|error| {
        // A tela não mostra esta falha (SPEC T06); o registro é onde ela aparece.
        tracing::warn!(code = %error.code, "imagens da CurseForge não vieram para a lista de Mods");
    })
}

async fn icons_impl(
    state: &AppState,
    project_ids: &[String],
) -> Result<Vec<CurseforgeIcon>, AppError> {
    let ids: Vec<u64> = project_ids
        .iter()
        .filter_map(|id| id.parse().ok())
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let Some((client, key)) = ready_client_with_key(state)? else {
        return Ok(Vec::new());
    };
    // Uma falha é erro, e não lista vazia: a interface guardaria a lista vazia como resposta.
    let projects = client.projects(&ids, None).await.map_err(|error| {
        if matches!(error, warden_curseforge::Error::KeyInvalid { .. }) {
            state.curseforge.remember_rejected(&key);
        }
        AppError::from_domain(&error)
    })?;
    Ok(projects
        .iter()
        .filter_map(|project| {
            Some(CurseforgeIcon {
                project_id: project.id.to_string(),
                icon_url: proxy_url(&icon_of(project)?)?,
            })
        })
        .collect())
}

/// Confere a chave da CurseForge na API.
#[derive(Debug, Default)]
pub(crate) struct CurseforgeKeyTester {
    /// Endereço da API (`None`: o oficial, ou o de `WARDEN_API_BASE_CURSEFORGE` em debug).
    base_url: Option<String>,
}

impl CurseforgeKeyTester {
    #[cfg(test)]
    fn with_base_url(base_url: &str) -> Self {
        Self {
            base_url: Some(base_url.to_owned()),
        }
    }

    fn client(&self, key: SecretString) -> Result<CurseforgeClient, AppError> {
        let http = HttpClient::new(HttpConfig::for_version(env!("CARGO_PKG_VERSION")))
            .map_err(|error| AppError::from_domain(&error))?;
        let client = match &self.base_url {
            Some(base) => CurseforgeClient::with_base_url(http, base, Some(key)),
            None => CurseforgeClient::new(http, Some(key)),
        };
        client.map_err(|error| AppError::from_domain(&error))
    }
}

#[async_trait::async_trait]
impl SecretTester for CurseforgeKeyTester {
    async fn test(&self, value: SecretString) -> Result<(), AppError> {
        self.client(value)?
            .check_key(None)
            .await
            .map_err(|error| AppError::from_domain(&error))
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    use warden_curseforge::CurseforgeErrorCode;

    use super::*;
    use crate::error::ErrorCode;

    /// Servidor HTTP mínimo que responde `status` com `body` a um pedido e devolve o pedido
    /// recebido.
    fn one_shot(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let read = stream.read(&mut buffer).unwrap();
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
            }
            stream.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&request).into_owned()
        });
        (base, handle)
    }

    const KEY: &str = "$2a$10$chaveFalsaDoTesteDoApp000000000000000000000000";

    /// CA-T21-02 (backend): "Testar" com chave recusada devolve `CURSEFORGE_KEY_INVALID`.
    #[tokio::test]
    async fn ca_t21_02_chave_recusada() {
        let (base, server) = one_shot("403 Forbidden", "");
        let tester = CurseforgeKeyTester::with_base_url(&base);
        let error = tester
            .test(SecretString::from(KEY.to_owned()))
            .await
            .unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::Curseforge(CurseforgeErrorCode::KeyInvalid)
        );
        assert!(!error.detail.unwrap_or_default().contains(KEY));
        let request = server.join().unwrap();
        assert!(request.starts_with("GET /v1/games/432 "), "{request}");
        assert!(request.contains(&format!("x-api-key: {KEY}")), "{request}");
    }

    #[tokio::test]
    async fn chave_aceita() {
        let (base, server) = one_shot("200 OK", r#"{"data":{"id":432,"name":"Minecraft"}}"#);
        let tester = CurseforgeKeyTester::with_base_url(&base);
        tester
            .test(SecretString::from(KEY.to_owned()))
            .await
            .unwrap();
        server.join().unwrap();
    }

    #[tokio::test]
    async fn chave_vazia_e_a_mesma_que_sem_chave() {
        let tester = CurseforgeKeyTester::with_base_url("http://127.0.0.1:9/v1");
        let error = tester
            .test(SecretString::from(" ".to_owned()))
            .await
            .unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::Curseforge(CurseforgeErrorCode::KeyMissing)
        );
        assert!(format!("{:?}", CurseforgeKeyTester::default()).contains("base_url"));
    }

    const ICON: &str = "https://media.forgecdn.net/avatars/thumbnails/1/2/64/64/icone.png";

    /// Um app com a CurseForge simulada e, com `key`, a chave no cofre.
    async fn simulated(
        answer: wiremock::ResponseTemplate,
        key: bool,
    ) -> (tempfile::TempDir, AppState, wiremock::MockServer) {
        use wiremock::matchers::{method, path};

        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(method("POST"))
            .and(path("/v1/mods"))
            .respond_with(answer)
            .mount(&server)
            .await;
        let dir = tempfile::tempdir().unwrap();
        let mut state = crate::state::tests::test_state(dir.path());
        state.tests = std::sync::Arc::new(
            crate::test_session::TestSessions::new(&state.paths, &state.catalog)
                .with_curseforge_base(format!("{}/v1/", server.uri())),
        );
        if key {
            state
                .secrets
                .set(
                    warden_secrets::SecretKind::Curseforge,
                    &SecretString::from(KEY.to_owned()),
                )
                .unwrap();
        }
        (dir, state, server)
    }

    fn found() -> wiremock::ResponseTemplate {
        wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": [
            {"id": 1, "logo": {"thumbnailUrl": ICON}},
            {"id": 2, "logo": {"url": ICON}},
            {"id": 3, "logo": null},
        ]}))
    }

    fn wanted() -> Vec<String> {
        ["1", "2", "3", "1", "nao-e-numero"]
            .map(String::from)
            .to_vec()
    }

    #[tokio::test]
    async fn imagens_num_pedido_so_e_sem_repetir_na_sessao() {
        let (_dir, state, server) = simulated(found(), true).await;
        let icons = icons_impl(&state, &wanted()).await.unwrap();
        assert_eq!(
            icons
                .iter()
                .map(|icon| icon.project_id.as_str())
                .collect::<Vec<_>>(),
            ["1", "2"]
        );
        assert!(
            icons
                .iter()
                .all(|icon| icon.icon_url.starts_with("warden-img://localhost/")),
            "{icons:?}"
        );
        assert_eq!(icons_impl(&state, &wanted()[..2]).await.unwrap(), icons);
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1);
        let body: serde_json::Value = requests[0].body_json().unwrap();
        assert_eq!(body["modIds"], serde_json::json!([1, 2, 3]));
    }

    #[tokio::test]
    async fn sem_chave_nao_ha_pedido() {
        let (_dir, state, server) = simulated(found(), false).await;
        assert!(icons_impl(&state, &wanted()).await.unwrap().is_empty());
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn falha_da_api_e_erro_e_a_proxima_tenta_de_novo() {
        let (_dir, state, server) = simulated(wiremock::ResponseTemplate::new(400), true).await;
        assert!(icons_impl(&state, &wanted()).await.is_err());
        assert!(icons_impl(&state, &wanted()).await.is_err());
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn chave_recusada_nao_e_tentada_outra_vez() {
        let (_dir, state, server) = simulated(wiremock::ResponseTemplate::new(403), true).await;
        let error = icons_impl(&state, &wanted()).await.unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::Curseforge(CurseforgeErrorCode::KeyInvalid)
        );
        assert!(icons_impl(&state, &wanted()).await.unwrap().is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    /// Não conseguir ler o cofre não é "sem chave": a lista vazia valeria como resposta.
    #[tokio::test]
    async fn cofre_que_nao_abre_e_erro_e_a_proxima_tenta_de_novo() {
        let (dir, state, server) = simulated(found(), false).await;
        // No lugar do arquivo da chave, uma pasta: a leitura falha.
        let account = warden_secrets::SecretKind::Curseforge.account();
        let entry = dir.path().join("cofre-de-teste").join(account);
        std::fs::create_dir_all(&entry).unwrap();
        assert!(icons_impl(&state, &wanted()).await.is_err());
        assert!(server.received_requests().await.unwrap().is_empty());

        std::fs::remove_dir(&entry).unwrap();
        let key = SecretString::from(KEY.to_owned());
        let kind = warden_secrets::SecretKind::Curseforge;
        state.secrets.set(kind, &key).unwrap();
        assert_eq!(icons_impl(&state, &wanted()).await.unwrap().len(), 2);
    }

    /// A lista de um pack de verdade (250 mods) na API e nos servidores de imagem reais: cada
    /// projeto com logo ganha a imagem, e o `warden-img://` a entrega.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "rede"]
    async fn rede_t06_imagens_de_um_pack_grande() {
        let dir = tempfile::tempdir().unwrap();
        // O cofre de teste fica vazio: a chave vem do ambiente (recuo de debug), sem ir ao disco.
        let state = crate::state::tests::test_state(dir.path());
        let (client, _) = ready_client_with_key(&state)
            .unwrap()
            .expect("CURSEFORGE_API_KEY ausente: rode pelo `cargo xtask test-network`");
        // O JEI primeiro, e os mais populares por cima dele.
        let mut ids = vec!["238222".to_owned()];
        for page in 0..5 {
            let mut query = warden_curseforge::SearchQuery::new("")
                .class(warden_curseforge::ProjectClass::Mod);
            query.index = page * 50;
            query.page_size = 50;
            let found = client.search(&query, None).await.unwrap();
            ids.extend(found.mods.iter().map(|project| project.id.to_string()));
        }
        state.curseforge.key_changed();
        let icons = icons_impl(&state, &ids).await.unwrap();
        assert!(icons.iter().any(|icon| icon.project_id == "238222"));
        // Todas de uma vez, mais do que a lista pede ao rolar.
        let mut answers = tokio::task::JoinSet::new();
        for icon in icons.clone() {
            answers.spawn(async move {
                let status = crate::img_protocol::tests::status_for(&icon.icon_url).await;
                (icon.project_id, status)
            });
        }
        let mut failures = answers.join_all().await;
        failures.retain(|(_, status)| *status != 200);
        assert!(icons.len() > ids.len() * 9 / 10, "{}", icons.len());
        // Um logo apagado no servidor (502) não é defeito do Warden: até 2% passam. Recusa por
        // servidor, tipo ou tamanho (403, 415, 413), nenhuma.
        let (missing, refused): (Vec<_>, Vec<_>) =
            failures.into_iter().partition(|(_, status)| *status == 502);
        assert!(refused.is_empty(), "{refused:?}");
        assert!(missing.len() * 50 <= icons.len(), "{missing:?}");
    }
}
