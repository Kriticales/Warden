//! Erro único que atravessa o IPC (ARCHITECTURE §5; ADR-0018).
//!
//! Todo comando devolve `Result<T, AppError>`. O `AppError` nasce do erro de uma crate de
//! domínio (que implementa [`warden_core::DomainError`]) por [`AppError::from_domain`] ou pelo
//! `?`, com o código estável, os parâmetros da frase traduzida, o detalhe técnico (truncado em
//! 16 KB e sem segredos) e, quando houver, a operação em que aconteceu.
//!
//! Registro acréscimo-apenas: cada domínio novo entra como variante de [`ErrorCode`] com o
//! seu `INTERNAL`; códigos novos entram só no enum da própria crate (ROADMAP §1).

use std::any::Any;
use std::collections::BTreeMap;

use serde::Serialize;
use warden_core::{CoreErrorCode, DomainCode, DomainError, NoDomainCode, OperationId};

/// Maior `detail` aceito (ARCHITECTURE §5).
pub(crate) const MAX_DETAIL_BYTES: usize = 16 * 1024;

/// Erro devolvido por todo comando (`Result<T, AppError>`). A interface mostra a frase do
/// catálogo para `code`, com `params`, e `detail` e `operationId` em "Detalhes técnicos".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code}")]
pub struct AppError {
    /// Código estável, por domínio.
    pub code: ErrorCode,
    /// Valores para a frase traduzida (nome do mod, versão…).
    pub params: BTreeMap<String, String>,
    /// Evidência técnica (saída de ferramenta, status HTTP, caminho), sem segredos e com até
    /// 16 KB.
    pub detail: Option<String>,
    /// Se repetir a mesma ação pode dar certo.
    pub retryable: bool,
    /// Operação em que o erro aconteceu, quando houver.
    pub operation_id: Option<OperationId>,
}

impl AppError {
    /// Erro com um código, sem parâmetros.
    #[must_use]
    pub fn new(code: impl Into<ErrorCode>) -> Self {
        Self {
            code: code.into(),
            params: BTreeMap::new(),
            detail: None,
            retryable: false,
            operation_id: None,
        }
    }

    /// Erro de bug: invariante quebrada, sem código específico ainda.
    #[must_use]
    pub fn internal(detail: impl Into<String>) -> Self {
        Self::new(AppErrorCode::Internal).with_detail(detail)
    }

    /// Operação cancelada pelo usuário (`core.CANCELLED`).
    #[must_use]
    pub fn cancelled() -> Self {
        Self::new(CoreErrorCode::Cancelled)
    }

    /// Converte o erro de uma crate de domínio. A falha do packwiz numa gravação do pack chega
    /// com o código do `packwizCli`, que tem a frase certa (ARCHITECTURE §6.5, item 6).
    #[must_use]
    pub fn from_domain<E>(error: &E) -> Self
    where
        E: DomainError,
        E::Code: Into<ErrorCode>,
    {
        let code = match error.code() {
            DomainCode::Core(code) => ErrorCode::Core(code),
            DomainCode::Domain(code) => packwiz_code(error).unwrap_or_else(|| code.into()),
        };
        let mut app_error = Self::new(code);
        app_error.params = error.params();
        app_error.detail = error.detail().map(truncate_detail);
        app_error.retryable = error.retryable();
        app_error
    }

    /// Acrescenta o detalhe técnico (truncado em 16 KB).
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(truncate_detail(detail.into()));
        self
    }

    /// Acrescenta um parâmetro da frase.
    #[must_use]
    pub fn with_param(mut self, name: &str, value: impl Into<String>) -> Self {
        self.params.insert(name.to_owned(), value.into());
        self
    }

    /// Marca a operação em que o erro aconteceu.
    #[must_use]
    pub fn in_operation(mut self, operation: OperationId) -> Self {
        self.operation_id = Some(operation);
        self
    }

    /// Se é o cancelamento pedido pelo usuário.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.code == ErrorCode::Core(CoreErrorCode::Cancelled)
    }
}

impl From<warden_core::CoreError> for AppError {
    fn from(error: warden_core::CoreError) -> Self {
        Self::from_domain(&error)
    }
}

impl From<warden_secrets::SecretsError> for AppError {
    fn from(error: warden_secrets::SecretsError) -> Self {
        Self::from_domain(&error)
    }
}

/// O código da falha do packwiz guardada num erro do serviço de packs. Fica na conversão
/// central para valer em todos os comandos que gravam no pack.
fn packwiz_code(error: &dyn Any) -> Option<ErrorCode> {
    let origin = error.downcast_ref::<warden_project::Error>()?.packwiz()?;
    Some(match origin.code() {
        DomainCode::Core(code) => ErrorCode::Core(code),
        DomainCode::Domain(code) => code.into(),
    })
}

/// Trunca em [`MAX_DETAIL_BYTES`], sem cortar um caractere ao meio.
fn truncate_detail(mut detail: String) -> String {
    const MARK: &str = "\n… (detalhe truncado)";
    if detail.len() <= MAX_DETAIL_BYTES {
        return detail;
    }
    let mut end = MAX_DETAIL_BYTES - MARK.len();
    while !detail.is_char_boundary(end) {
        end -= 1;
    }
    detail.truncate(end);
    detail.push_str(MARK);
    detail
}

macro_rules! error_domains {
    ($( $(#[$doc:meta])* $variant:ident($code:ty) = $name:literal ),+ $(,)?) => {
        /// Código de erro com o domínio: `{ "domain": "app", "code": "INTERNAL" }` no JSON.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, specta::Type)]
        #[serde(tag = "domain", content = "code", rename_all = "camelCase")]
        pub enum ErrorCode {
            $( $(#[$doc])* $variant($code), )+
        }

        impl ErrorCode {
            /// Nome do domínio no JSON (`packwizCli`, `core`…).
            #[must_use]
            pub const fn domain(&self) -> &'static str {
                match self {
                    $( Self::$variant(_) => $name, )+
                }
            }

            /// Todos os domínios, com o seu `INTERNAL` (testes de contrato).
            #[cfg(test)]
            pub(crate) fn all_internal() -> Vec<Self> {
                vec![$( Self::$variant(<$code>::Internal), )+]
            }
        }

        $(
            impl From<$code> for ErrorCode {
                fn from(code: $code) -> Self {
                    Self::$variant(code)
                }
            }
        )+
    };
}

error_domains! {
    /// Erros do próprio app (`warden-app`).
    App(AppErrorCode) = "app",
    /// Comuns a todos: cancelamento, tempo esgotado, disco, caminho fora da raiz, rede.
    Core(CoreErrorCode) = "core",
    /// Formato packwiz (`warden-packwiz`).
    Packwiz(warden_packwiz::PackwizErrorCode) = "packwiz",
    /// Sidecar do packwiz (`warden-packwiz-cli`).
    PackwizCli(warden_packwiz_cli::PackwizCliErrorCode) = "packwizCli",
    /// Serviço do pack (`warden-project`).
    Project(warden_project::ProjectErrorCode) = "project",
    /// Metadados de jars (`warden-jarmeta`).
    Jarmeta(warden_jarmeta::JarmetaErrorCode) = "jarmeta",
    /// API do Modrinth (`warden-modrinth`).
    Modrinth(warden_modrinth::ModrinthErrorCode) = "modrinth",
    /// API da CurseForge (`warden-curseforge`).
    Curseforge(warden_curseforge::CurseforgeErrorCode) = "curseforge",
    /// Catálogo de versões (`warden-catalog`).
    Catalog(warden_catalog::CatalogErrorCode) = "catalog",
    /// Configs dos mods (`warden-configs`).
    Configs(warden_configs::ConfigsErrorCode) = "configs",
    /// Java (`warden-java`).
    Java(warden_java::JavaErrorCode) = "java",
    /// Launcher (`warden-launcher`).
    Launcher(warden_launcher::LauncherErrorCode) = "launcher",
    /// Instância de teste (`warden-instance`).
    Instance(warden_instance::InstanceErrorCode) = "instance",
    /// Diagnóstico (`warden-diagnostics`).
    Diagnostics(warden_diagnostics::DiagnosticsErrorCode) = "diagnostics",
    /// IA (`warden-ai`).
    Ai(warden_ai::AiErrorCode) = "ai",
    /// Versionamento (`warden-versioning`).
    Versioning(warden_versioning::VersioningErrorCode) = "versioning",
    /// Exportação (`warden-export`).
    Export(warden_export::ExportErrorCode) = "export",
    /// Chaves e tokens (`warden-secrets`).
    Secrets(warden_secrets::SecretsErrorCode) = "secrets",
    /// Cliente HTTP (`warden-http`).
    Http(warden_http::HttpErrorCode) = "http",
    /// Raio-x de mixins (`warden-mixin`; D4).
    Mixin(warden_mixin::MixinErrorCode) = "mixin",
    /// Busca do culpado (`warden-bisect`; D4).
    Bisect(warden_bisect::BisectErrorCode) = "bisect",
    /// Servidor local (`warden-server`; D4).
    Server(warden_server::ServerErrorCode) = "server",
    /// Desempenho do jogo (`warden-perf`; D4).
    Perf(warden_perf::PerfErrorCode) = "perf",
    /// Página de descoberta (`warden-discovery`; D4).
    Discovery(warden_discovery::DiscoveryErrorCode) = "discovery",
    /// Importação (`warden-import`; D4).
    Import(warden_import::ImportErrorCode) = "import",
    /// Scripts KubeJS e CraftTweaker (`warden-scripts`; D4).
    Scripts(warden_scripts::ScriptsErrorCode) = "scripts",
    /// Segurança dos mods (`warden-security`; 1.2).
    Security(warden_security::SecurityErrorCode) = "security",
}

impl From<NoDomainCode> for ErrorCode {
    fn from(never: NoDomainCode) -> Self {
        match never {}
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // O código é uma variante sem dados: o JSON é `{"domain": "...", "code": "..."}`.
        let code = serde_json::to_value(self)
            .ok()
            .and_then(|value| value.get("code")?.as_str().map(str::to_owned))
            .unwrap_or_default();
        write!(f, "{}.{code}", self.domain())
    }
}

/// Códigos do domínio `app`. Só acréscimo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, specta::Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AppErrorCode {
    /// Bug: todo `INTERNAL` visto em teste ou uso vira tarefa para um código específico.
    Internal,
    /// A operação pedida não existe (já terminou há muito tempo ou o id está errado).
    OperationNotFound,
    /// A operação não pode ser cancelada neste momento.
    OperationNotCancellable,
    /// Um valor das configurações foi recusado (`params.field` diz qual).
    SettingsInvalid,
    /// O `settings.json` foi gravado por uma versão mais nova do Warden; esta não o altera.
    SettingsNewerVersion,
    /// Já existe um jogo aberto (ou em preparação) no Warden; um por vez (L-04). `params`:
    /// `packId`, `packName`.
    GameAlreadyRunning,
    /// "Parar jogo" sem jogo aberto neste pack.
    NoGameRunning,
    /// Arquivos que o pack colocou na instância mudaram durante o teste anterior e seriam
    /// substituídos (`params.count`, `params.files`).
    TestInstanceChanged,
    /// O pack mudou em todas as tentativas de baixar os arquivos dele e copiá-lo para o teste
    /// (ADR-0078, item 11).
    TestPackKeepsChanging,
    /// O loader do pack não é aceito pelo Testar (`params.loader`).
    TestLoaderUnsupported,
    /// A sessão de teste pedida não existe mais (`params.sessionId`).
    TestSessionNotFound,
    /// A instância de teste ainda não existe (o pack nunca foi testado).
    TestInstanceMissing,
    /// Mudanças do teste anterior esperam revisão; testar de novo as desfaria
    /// (`params.sessionId`, o teste delas).
    TestCapturePending,
    /// Não há mudanças desse teste para revisar (outro teste começou depois).
    CaptureNotFound,
    /// As mudanças desse teste já foram revisadas (trazidas ou descartadas).
    CaptureResolved,
    /// Um arquivo mudou (no pack ou no jogo) depois que a lista foi mostrada (`params.path`).
    CaptureStale,
    /// O item escolhido não pode ser trazido para o pack (`params.path`).
    CaptureInvalid,
    /// Aviso: memória acima de 8 GB com Java 8 (`params.memoryMb`).
    TestMemoryHighJava8,
    /// O arquivo pedido não é um arquivo de travamento da sessão (`params.path`).
    TestArtifactInvalid,
    /// Faltam arquivos do Minecraft (ou do loader) e não deu para baixá-los, em geral por
    /// falta de internet (`params.count`, `params.names`, `params.more`; a lista completa vai
    /// nos detalhes técnicos). SPEC T13: sem internet, a mensagem diz exatamente o que falta.
    TestGameFilesMissing,
    /// O pré-teste achou erros que podem impedir o jogo de abrir (D-03). `params`: `count`
    /// (erros que valem, sem os ignorados) e `step` (`check`: "Verificar o pack"; `final`:
    /// "Verificação final"). Os achados ficam no último relatório (`diagnostics_report_get`);
    /// "Testar mesmo assim" repete o pedido com `ignorePackErrors`.
    TestPackHasErrors,
    /// O download manual pedido não está mais na lista (o teste foi cancelado ou já
    /// continuou; L-06).
    ManualDownloadNotWaiting,
    /// O mod bloqueado não tem a página de download conhecida (L-06).
    ManualDownloadNoPage,
    /// "Limpar cache" com um jogo aberto ou em preparação (A-06). `params`: `packName`.
    StorageGameRunning,
    /// "Limpar cache" com outra tarefa em andamento (A-06). `params`: `count`.
    StorageOperationRunning,
    /// O perfil do teste pedido não existe mais (`params.profileId`; L-08).
    TestProfileNotFound,
    /// Já existe um perfil do teste com esse nome (`params.name`; L-08).
    TestProfileNameTaken,
    /// O perfil Padrão não pode ser renomeado nem apagado (L-08).
    TestProfileDefaultLocked,
    /// O pack já tem o máximo de perfis do teste (`params.max`; L-08).
    TestProfileLimit,
    /// Aviso `W_PERF_FLAGS`: argumentos do teste impedem o Warden de ler a memória do jogo
    /// (`params.args`; ADR-0038, L-08).
    TestPerfFlags,
    /// Aviso: a memória do teste passa de 75% da memória do computador (`params.memoryMb`,
    /// `params.totalMb`; L-08).
    TestMemoryAboveRam,
    /// Aviso: "Entrar direto no mundo de teste" sem mundo de teste na instância; o jogo abre
    /// no menu (L-08).
    TestQuickPlayNoWorld,
    /// Aviso: a versão do Minecraft do pack não aceita entrar direto no mundo; o jogo abre no
    /// menu (`params.minecraft`; L-08).
    TestQuickPlayUnsupported,
    /// Aviso: o pack ainda não foi publicado (ou o repositório é privado); o "Testar como o
    /// jogador recebe" usa o pack exportado agora, servido só neste computador (L-07).
    TestPlayerLocalSource,
    /// Aviso: o link entregou um `pack.toml` diferente do da última publicação (o GitHub
    /// guarda o arquivo por até 5 minutos; L-07).
    TestPlayerOldVersion,
    /// O link do pack não respondeu (`params.status`: o código HTTP, vazio sem resposta; L-07).
    TestPlayerLinkUnreachable,
    /// Mods da CurseForge bloqueados para apps de terceiros que o Warden não conseguiu pôr no
    /// lugar do jogador (`params.count`, `params.names`; L-07).
    TestPlayerBlocked,
    /// Análise sem pack (D-19): o link colado não é do mclo.gs nem do pastebin.
    AiLinkUnsupported,
    /// O link começa com `http://`: só HTTPS (`params.site`; D-19).
    AiLinkNotHttps,
    /// O link é do hastebin, que exige uma chave para ler os textos (D-19).
    AiLinkNeedsKey,
    /// O link é do site certo, mas não aponta para um texto (`params.site`; D-19).
    AiLinkInvalid,
    /// O texto do link não existe mais no site (`params.site`; D-19).
    AiLinkNotFound,
    /// O site do link não entregou o texto (`params.site`, `params.status`: o código HTTP, vazio
    /// sem resposta; D-19).
    AiLinkUnreachable,
    /// O site do link não respondeu no tempo-limite (`params.site`, `params.seconds`; D-19).
    AiLinkTimeout,
    /// O link abriu, mas o texto está vazio (`params.site`; D-19).
    AiLinkEmpty,
}

#[cfg(test)]
mod tests {
    use super::*;
    use warden_secrets::{SecretKind, SecretsError, SecretsErrorCode};

    #[test]
    fn serializa_com_dominio_e_codigo() {
        let operation: OperationId = "01J9ZQ0000000000000000000A".parse().unwrap();
        let error = AppError::internal("falhou").in_operation(operation);
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "code": { "domain": "app", "code": "INTERNAL" },
                "params": {},
                "detail": "falhou",
                "retryable": false,
                "operationId": "01J9ZQ0000000000000000000A",
            })
        );
        assert_eq!(error.to_string(), "app.INTERNAL");
    }

    #[test]
    fn todos_os_dominios_da_arquitetura_tem_internal() {
        let domains: Vec<_> = ErrorCode::all_internal()
            .iter()
            .map(|code| serde_json::to_value(code).unwrap())
            .collect();
        let names: Vec<_> = domains
            .iter()
            .map(|json| {
                assert_eq!(json["code"], "INTERNAL");
                json["domain"].as_str().unwrap().to_owned()
            })
            .collect();
        assert_eq!(
            names,
            [
                "app",
                "core",
                "packwiz",
                "packwizCli",
                "project",
                "jarmeta",
                "modrinth",
                "curseforge",
                "catalog",
                "configs",
                "java",
                "launcher",
                "instance",
                "diagnostics",
                "ai",
                "versioning",
                "export",
                "secrets",
                "http",
                "mixin",
                "bisect",
                "server",
                "perf",
                "discovery",
                "import",
                "scripts",
                "security",
            ]
        );
        for code in ErrorCode::all_internal() {
            assert_eq!(code.to_string(), format!("{}.INTERNAL", code.domain()));
        }
    }

    #[test]
    fn converte_erro_de_dominio() {
        let error = AppError::from(SecretsError::InvalidValue {
            kind: SecretKind::Gemini,
            reason: "vazio",
        });
        assert_eq!(
            error.code,
            ErrorCode::Secrets(SecretsErrorCode::InvalidValue)
        );
        assert_eq!(error.params["secret"], "gemini");
        assert!(error.detail.unwrap().contains("vazio"));
        assert_eq!(error.operation_id, None);
    }

    #[test]
    fn converte_codigo_comum_de_outra_crate() {
        let error = AppError::from(warden_core::CoreError::Cancelled);
        assert!(error.is_cancelled());
        assert_eq!(error, AppError::cancelled());
        let io = AppError::from(SecretsError::Core(warden_core::CoreError::io(
            "gravar",
            "x",
            std::io::Error::other("disco"),
        )));
        assert_eq!(io.code, ErrorCode::Core(CoreErrorCode::Io));
        assert!(io.retryable);
    }

    #[tokio::test]
    async fn falha_do_packwiz_na_transacao_do_pack_chega_com_o_codigo_dela() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let manifest = warden_packwiz::PackManifest::new("Teste", "1.20.1").to_toml_string();
        std::fs::write(root.join("pack.toml"), manifest).unwrap();
        let binary = root.join("inexistente.exe");
        let cli = warden_packwiz_cli::Packwiz::new(
            binary.clone(),
            root.join("cache"),
            root.join("config.toml"),
        );
        let token = warden_core::CancellationToken::new();
        let commit = async || {
            warden_project::transaction::PackTransaction::new(root.to_path_buf())
                .commit(&cli, &token)
                .await
                .unwrap_err()
        };

        let error = AppError::from_domain(&commit().await);
        assert_eq!(
            error.code,
            ErrorCode::PackwizCli(warden_packwiz_cli::PackwizCliErrorCode::BinaryNotFound)
        );
        assert_eq!(error.params["path"], binary.display().to_string());

        // Sem o packwiz no meio, o erro do pack continua com o código dele.
        let other = AppError::from_domain(&warden_project::Error::new(
            warden_project::ProjectErrorCode::InvalidPack,
            "x",
        ));
        assert_eq!(
            other.code,
            ErrorCode::Project(warden_project::ProjectErrorCode::InvalidPack)
        );
    }

    #[test]
    fn detalhe_longo_e_truncado_sem_quebrar_caractere() {
        let long = "ção".repeat(MAX_DETAIL_BYTES);
        let error = AppError::internal(long);
        let detail = error.detail.unwrap();
        assert!(detail.len() <= MAX_DETAIL_BYTES);
        assert!(detail.ends_with("(detalhe truncado)"));
        let short = AppError::internal("curto");
        assert_eq!(short.detail.as_deref(), Some("curto"));
    }

    #[test]
    fn parametros_e_codigos_do_app() {
        let error = AppError::new(AppErrorCode::SettingsInvalid).with_param("field", "playerName");
        assert_eq!(error.params["field"], "playerName");
        assert_eq!(error.to_string(), "app.SETTINGS_INVALID");
        assert_eq!(
            AppError::new(AppErrorCode::OperationNotCancellable).to_string(),
            "app.OPERATION_NOT_CANCELLABLE"
        );
    }
}
