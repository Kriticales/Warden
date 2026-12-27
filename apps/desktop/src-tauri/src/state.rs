//! Estado do app, guardado pelo Tauri (`app.manage`) e recebido pelos comandos como
//! `State<'_, AppState>` (ARCHITECTURE §15; QUALITY §11: o único estado global mutável).
//!
//! Registro acréscimo-apenas (ROADMAP §1): cada tarefa acrescenta o seu campo no fim da
//! struct e a sua linha em [`AppState::open`].

use std::sync::Arc;

use warden_core::{AppPaths, remove_temp_files};
use warden_secrets::{BackendOverride, Secrets, SecretsConfig};

use crate::commands::java::JavaPackSources;
use crate::commands::secrets::SecretTesters;
use crate::error::AppError;
use crate::locks::PackLocks;
use crate::logging::Logging;
use crate::operations::{Notifier, OperationRegistry};
use crate::settings::{LoadOutcome, SettingsStore};
use crate::watcher::PackWatchers;

/// Estado do app.
#[derive(Debug)]
pub struct AppState {
    /// Pastas do app.
    pub paths: AppPaths,
    /// `settings.json`.
    pub settings: Arc<SettingsStore>,
    /// Chaves e tokens.
    pub secrets: Arc<Secrets>,
    /// Quem sabe testar cada chave (ligado pelas tarefas das APIs).
    pub secret_testers: SecretTesters,
    /// Operações longas.
    pub operations: OperationRegistry,
    /// Travas por pack.
    pub locks: PackLocks,
    /// Registros (ausente nos testes).
    pub logging: Option<Arc<Logging>>,
    /// Catálogo de versões do Minecraft e dos loaders (P1-05).
    pub catalog: warden_catalog::Catalog,
    /// Javas do teste (L-01).
    pub java: warden_java::JavaRuntimes,
    /// Quem lista os packs para a tabela de Java (registrado pela P1-07).
    pub java_packs: JavaPackSources,
    /// Registro local dos packs (P1-07).
    pub packs: Arc<warden_project::registry::Registry>,
    /// Cliente do Modrinth com o cache de metadados (P1-08: inventário e detalhes).
    pub modrinth: warden_modrinth::ModrinthClient,
    /// O jogo do Testar, um por vez, e o motor do launcher (L-04).
    pub(crate) tests: Arc<crate::test_session::TestSessions>,
    /// Último relatório de atualizações de cada pack (P1-12; só memória).
    pub update_reports: crate::commands::updates::UpdateReports,
    /// Manutenção dos mods: o que a CurseForge respondeu nesta execução (T29; só memória).
    pub(crate) maintenance: crate::commands::maintenance::Session,
    /// Downloads manuais da CurseForge em espera, por pack (L-06; só memória).
    pub(crate) manual_downloads: Arc<crate::commands::cf_blocked::ManualDownloadsHub>,
    /// Vigias de mudanças externas dos packs abertos (A-05).
    pub watchers: PackWatchers,
    /// Índices da busca em todas as configs, por origem (C-05; só memória).
    pub(crate) config_search: Arc<crate::commands::configs_search::ConfigSearchHub>,
    /// Console agrupado das sessões abertas na tela (D-09; só memória).
    pub(crate) console_groups: crate::commands::console::ConsoleGroups,
    /// O servidor local (L-09): um por vez, com o evento `server-state`.
    pub(crate) servers: Arc<crate::server_session::ServerSessions>,
    /// ✦ Diagnóstico com IA: prévias do consentimento, conversas respondendo e modelos (D-04;
    /// só memória).
    pub(crate) ai: Arc<crate::commands::ai::AiHub>,
    /// O último **Testar** de cada chave (T5; ADR-0069 e ADR-0070).
    pub(crate) key_checks: crate::key_checks::KeyChecks,
    /// O que a migração do `.env` antigo para o cofre fez nesta abertura (ADR-0069; só
    /// memória, mostrado uma vez em Configurações → Chaves e contas).
    pub(crate) env_migration:
        std::sync::Mutex<Option<crate::commands::secrets::EnvMigrationNotice>>,
    /// A verificação automática das atualizações do Java (só o app aberto a dispara).
    pub(crate) java_updates: crate::commands::java::JavaAutoUpdates,
    /// O fechamento do Warden que espera uma gravação terminar.
    pub(crate) quit: crate::commands::quit::QuitHub,
    /// O que o Modrinth tem no lugar dos mods da CurseForge, para o diálogo Publicar (só memória).
    pub(crate) modrinth_equivalents: Arc<crate::commands::publish::ModrinthEquivalents>,
    /// Endereços do GitHub num teste (`None`: os oficiais).
    #[cfg(test)]
    pub(crate) github_endpoints: Option<warden_versioning::github::GithubEndpoints>,
}

impl AppState {
    /// Abre o estado: cria as pastas básicas, apaga temporários de quedas anteriores, lê as
    /// configurações, abre o cofre e leva para ele as chaves do `.env` antigo, se houver.
    pub(crate) fn open(
        paths: AppPaths,
        keyring_override: Option<BackendOverride>,
        notifier: Notifier,
        logging: Option<Arc<Logging>>,
    ) -> Result<(Self, LoadOutcome), AppError> {
        paths.create_base_dirs()?;
        match remove_temp_files(paths.config_dir()) {
            Ok(0) => {}
            Ok(removed) => {
                tracing::info!(removed, "temporários de uma gravação interrompida apagados");
            }
            // São só sobras: ficam para a próxima abertura.
            Err(error) => tracing::warn!(%error, "temporários antigos não apagados"),
        }
        let (settings, outcome) = SettingsStore::open(paths.settings_file())?;
        if let Some(logging) = &logging {
            logging.set_level(settings.get().log_level);
        }
        let secrets = Secrets::open(SecretsConfig::for_app(
            paths.secrets_env_file(),
            keyring_override,
        ));
        // ADR-0069: quem usava o `.env` tem as chaves levadas para o cofre agora.
        let env_migration = crate::commands::secrets::run_env_migration(&secrets, &settings);
        let key_checks =
            crate::key_checks::KeyChecks::open(paths.config_dir().join("key-checks.json"));
        let secret_testers = SecretTesters::default();
        secret_testers.register(
            warden_secrets::SecretKind::Curseforge,
            Arc::new(crate::commands::curseforge::CurseforgeKeyTester::default()),
        );
        secret_testers.register(
            warden_secrets::SecretKind::Github,
            Arc::new(crate::commands::github::GithubTokenTester),
        );
        secret_testers.register(
            warden_secrets::SecretKind::Gemini,
            Arc::new(crate::commands::ai::GeminiKeyTester::default()),
        );
        secret_testers.register(
            warden_secrets::SecretKind::Openai,
            Arc::new(AiKeyTester::new(warden_ai::providers::AiProvider::Openai)),
        );
        secret_testers.register(
            warden_secrets::SecretKind::Anthropic,
            Arc::new(AiKeyTester::new(
                warden_ai::providers::AiProvider::Anthropic,
            )),
        );
        let catalog = crate::commands::catalog::open_catalog(&paths)?;
        let java = open_java(&paths)?;
        let java_updates = crate::commands::java::JavaAutoUpdates::new(paths.config_dir());
        let packs = warden_project::registry::Registry::open(paths.packs_registry_file())
            .map_err(|error| AppError::from_domain(&error))?;
        let packs = Arc::new(packs);
        // A tabela de Java de Configurações lista os packs registrados (handoff da L-01).
        let java_packs = JavaPackSources::default();
        java_packs.register(Arc::new(crate::commands::packs::RegistryJavaPacks(
            Arc::clone(&packs),
        )));
        let modrinth = crate::commands::inventory::open_modrinth(&paths)?;
        let tests = Arc::new(crate::test_session::TestSessions::new(&paths, &catalog));
        Ok((
            Self {
                paths,
                settings: Arc::new(settings),
                secrets: Arc::new(secrets),
                secret_testers,
                operations: OperationRegistry::new(notifier),
                locks: PackLocks::new(),
                logging,
                catalog,
                java,
                java_packs,
                packs,
                modrinth,
                tests,
                update_reports: crate::commands::updates::UpdateReports::default(),
                maintenance: crate::commands::maintenance::Session::default(),
                manual_downloads: Arc::default(),
                watchers: PackWatchers::new(),
                config_search: Arc::default(),
                console_groups: crate::commands::console::ConsoleGroups::default(),
                servers: Arc::default(),
                ai: Arc::default(),
                key_checks,
                env_migration: std::sync::Mutex::new(env_migration),
                java_updates,
                quit: crate::commands::quit::QuitHub::default(),
                modrinth_equivalents: Arc::default(),
                #[cfg(test)]
                github_endpoints: None,
            },
            outcome,
        ))
    }
}

/// Configurações › Testar da chave da OpenAI e da Anthropic (D-16 e D-17): pede a lista de
/// modelos com a chave e aplica a regra do provedor. Chave recusada vira `KEY_INVALID`; uma chave
/// sem nenhum modelo da regra, `PROVIDER_NO_MODEL`.
struct AiKeyTester {
    provider: warden_ai::providers::AiProvider,
    /// Endereço da API (`None`: o oficial, ou o de `WARDEN_API_BASE_*` em debug).
    base_url: Option<String>,
}

impl AiKeyTester {
    fn new(provider: warden_ai::providers::AiProvider) -> Self {
        Self {
            provider,
            base_url: None,
        }
    }
}

#[async_trait::async_trait]
impl crate::commands::secrets::SecretTester for AiKeyTester {
    async fn test(&self, value: secrecy::SecretString) -> Result<(), AppError> {
        use warden_ai::providers;
        let http = warden_http::HttpClient::new(providers::http_config(
            warden_http::HttpConfig::for_version(env!("CARGO_PKG_VERSION")),
        ))
        .map_err(|error| AppError::from_domain(&error))?;
        let client = match &self.base_url {
            Some(base) => providers::connect_with_base_url(self.provider, http, base, value),
            None => providers::connect(self.provider, http, value),
        }
        .map_err(|error| AppError::from_domain(&error))?;
        client
            .models()
            .await
            .map(|_| ())
            .map_err(|error| AppError::from_domain(&error))
    }
}

/// Serviço de Java com as fontes oficiais. Apaga sobras de instalações interrompidas e Javas
/// substituídos sem uso; uma falha nessa limpeza não impede o app de abrir.
fn open_java(paths: &AppPaths) -> Result<warden_java::JavaRuntimes, AppError> {
    let http = warden_http::HttpClient::new(warden_http::HttpConfig::for_version(env!(
        "CARGO_PKG_VERSION"
    )))
    .map_err(|error| AppError::from_domain(&error))?;
    let java = warden_java::JavaRuntimes::new(
        warden_java::JavaRuntimesConfig::for_app(paths)?,
        http,
        Arc::new(warden_java::ProcessProbe::default()),
    )?;
    match java.startup_cleanup() {
        Ok(0) => {}
        Ok(removed) => tracing::info!(removed, "sobras de Javas apagadas"),
        Err(error) => tracing::warn!(%error, "limpeza dos Javas não terminou"),
    }
    Ok(java)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::Path;

    /// Estado de teste numa pasta temporária, com o cofre de teste em arquivo.
    pub(crate) fn test_state(root: &Path) -> AppState {
        let paths = AppPaths::from_dev_root(root).unwrap();
        let vault = BackendOverride::TestFile(root.join("cofre-de-teste"));
        AppState::open(paths, Some(vault), Arc::new(|_| {}), None)
            .unwrap()
            .0
    }

    #[test]
    fn abre_numa_pasta_vazia_sem_criar_settings() {
        let dir = tempfile::tempdir().unwrap();
        let state = test_state(dir.path());
        assert!(state.paths.logs_dir().is_dir());
        assert!(!state.settings.exists());
        assert!(format!("{:?}", state.secret_testers).contains("Curseforge"));
        let testers = format!("{:?}", state.secret_testers);
        assert!(
            testers.contains("Openai") && testers.contains("Anthropic"),
            "{testers}"
        );
    }

    #[tokio::test]
    async fn testador_da_chave_da_openai_e_da_anthropic() {
        use crate::commands::secrets::SecretTester as _;
        use secrecy::SecretString;
        use warden_ai::providers::AiProvider;
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let code = |error: AppError| serde_json::to_value(error.code).unwrap()["code"].clone();
        let server = MockServer::start().await;
        let list = |ids: &[&str]| serde_json::json!({ "data": ids.iter().map(|id| serde_json::json!({ "id": id })).collect::<Vec<_>>() });
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .and(header("authorization", "Bearer chave-openai-boa"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(list(&["gpt-6-luna", "gpt-6-sol"])),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .and(header("authorization", "Bearer chave-openai-sem-modelo"))
            .respond_with(ResponseTemplate::new(200).set_body_json(list(&["gpt-6.1-sol", "o3"])))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .and(header("x-api-key", "chave-anthropic-boa"))
            .and(header("anthropic-version", "2023-06-01"))
            .respond_with(ResponseTemplate::new(200).set_body_json(list(&["claude-sonnet-5-5"])))
            .mount(&server)
            .await;
        Mock::given(method("GET")).respond_with(ResponseTemplate::new(401).set_body_json(
            serde_json::json!({ "error": { "type": "authentication_error", "code": "invalid_api_key", "message": "x" } }),
        ))
        .mount(&server)
        .await;

        let openai = AiKeyTester {
            provider: AiProvider::Openai,
            base_url: Some(server.uri()),
        };
        openai
            .test(SecretString::from("chave-openai-boa"))
            .await
            .unwrap();
        let error = openai
            .test(SecretString::from("chave-openai-sem-modelo"))
            .await
            .unwrap_err();
        assert_eq!(code(error), "PROVIDER_NO_MODEL");
        let error = openai.test(SecretString::from("outra")).await.unwrap_err();
        assert_eq!(code(error), "KEY_INVALID");

        let anthropic = AiKeyTester {
            provider: AiProvider::Anthropic,
            base_url: Some(server.uri()),
        };
        anthropic
            .test(SecretString::from("chave-anthropic-boa"))
            .await
            .unwrap();
        let error = anthropic
            .test(SecretString::from("outra"))
            .await
            .unwrap_err();
        assert_eq!(code(error), "KEY_INVALID");
    }

    /// ADR-0069 (CA-T21-07): quem abre o app no antigo modo `.env` tem as chaves levadas
    /// para o cofre, o `.env` apagado e o `secretsBackend` tirado do `settings.json`.
    #[test]
    fn apaga_temporarios_e_migra_o_modo_env_para_o_cofre() {
        use warden_secrets::{ExposeSecret as _, SecretKind};
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.json.1-0.warden-tmp"), b"{").unwrap();
        std::fs::write(
            config.join("settings.json"),
            r#"{"schemaVersion":1,"secretsBackend":"envfile"}"#,
        )
        .unwrap();
        std::fs::write(
            config.join(".env"),
            "GEMINI_API_KEY='chave-de-teste-do-gemini-0000'\n",
        )
        .unwrap();
        let state = test_state(dir.path());
        assert!(!config.join("settings.json.1-0.warden-tmp").exists());
        assert!(!config.join(".env").exists());
        assert_eq!(
            state
                .secrets
                .get(SecretKind::Gemini)
                .unwrap()
                .unwrap()
                .expose_secret(),
            "chave-de-teste-do-gemini-0000"
        );
        let settings = std::fs::read_to_string(config.join("settings.json")).unwrap();
        assert!(!settings.contains("secretsBackend"), "{settings}");
        assert_eq!(
            *state.env_migration.lock().unwrap(),
            Some(crate::commands::secrets::EnvMigrationNotice::Moved {
                moved: vec![SecretKind::Gemini],
                file_removed: true,
            })
        );
    }

    fn open_in(root: &Path, logging: Option<Arc<Logging>>) -> Result<AppState, AppError> {
        let paths = AppPaths::from_dev_root(root).unwrap();
        let vault = BackendOverride::TestFile(root.join("cofre-de-teste"));
        AppState::open(paths, Some(vault), Arc::new(|_| {}), logging).map(|(state, _)| state)
    }

    #[test]
    fn lista_de_packs_ilegivel_nao_impede_o_app_de_abrir() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("packs.json"), b"{ quebrado").unwrap();
        let state = open_in(dir.path(), None).unwrap();
        assert!(state.packs.records().is_empty());
        let recovery = state.packs.recovery().unwrap();
        assert_eq!(std::fs::read(&recovery.backup).unwrap(), b"{ quebrado");
    }

    /// Um temporário que não dá para apagar é só uma sobra: o app abre do mesmo jeito.
    #[cfg(unix)]
    #[test]
    fn temporario_que_nao_da_para_apagar_nao_impede_o_app_de_abrir() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.json.1-0.warden-tmp"), b"{").unwrap();
        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o555)).unwrap();
        let opened = open_in(dir.path(), None);
        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o755)).unwrap();
        opened.unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn windows_temporario_preso_por_outro_programa_nao_impede_o_app_de_abrir() {
        use std::os::windows::fs::OpenOptionsExt as _;
        /// Leitura e escrita, sem `FILE_SHARE_DELETE`.
        const SHARE_READ_WRITE: u32 = 0x1 | 0x2;
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        let temp = config.join("settings.json.1-0.warden-tmp");
        std::fs::write(&temp, b"{").unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_WRITE)
            .open(&temp)
            .unwrap();
        open_in(dir.path(), None).unwrap();
        assert!(temp.exists());
        drop(held);
    }

    /// Quem abre o app registra o motivo da falha depois de `open` voltar: os registros têm de
    /// continuar ligados.
    #[test]
    fn falha_ao_abrir_ainda_pode_ser_registrada() {
        let dir = tempfile::tempdir().unwrap();
        // Uma pasta no lugar da lista: não é conteúdo estragado, é falha de leitura.
        std::fs::create_dir_all(dir.path().join("config/packs.json")).unwrap();
        let logs = tempfile::tempdir().unwrap();
        let message = crate::logging::with_logging(logs.path(), |logging| {
            let logging = Arc::new(logging);
            let error = open_in(dir.path(), Some(Arc::clone(&logging))).unwrap_err();
            crate::startup_failure::record(&error, Some(&logging))
        });
        assert!(message.contains("ler packs.json"), "{message}");
        assert!(
            message.contains(&logs.path().display().to_string()),
            "{message}"
        );
        let log = std::fs::read_dir(logs.path()).unwrap().next().unwrap();
        let text = std::fs::read_to_string(log.unwrap().path()).unwrap();
        assert!(text.contains("o Warden não conseguiu abrir"), "{text}");
        assert!(text.contains("ler packs.json"), "{text}");
    }
}
