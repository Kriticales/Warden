//! As ferramentas da IA sobre os dados do Warden (ARCHITECTURE §3 e §9.5 "Ferramentas"; ROADMAP
//! D-04): a `warden-ai` declara e conduz o laço; aqui fica quem lê o pack, os achados, as
//! sessões do Testar, os logs, as configs, o histórico e o grafo ([`PackTools`], o
//! [`warden_ai::tools::ToolSource`] do app) e o texto inicial do consentimento ([`initial`]).
//!
//! **Registro** ([`registry`]): as ferramentas de leitura da D-04. Registro acréscimo-apenas
//! (ROADMAP §1): a D-14 acrescenta as propostas e as consultas externas (`get_mod_changelog`,
//! `search_mod_issues`, `get_mixin_report`, `get_bisect_result`) com
//! [`warden_ai::tools::ToolRegistry::with_extra`], no mesmo esquema (declaradas desde o começo e
//! liberadas por `allowedFunctionNames`): [`external`], [`xray`], [`bisect`] e [`proposals`]
//! (que também prepara, aplica e descarta as propostas pelos fluxos normais). [`perf`] lê o
//! desempenho dos testes (`get_test_performance` e `get_performance_profile`).
//!
//! Tudo o que sai daqui passa pela redação (ARCHITECTURE §9.4): caminhos relativos à pasta do
//! pack ou com `<usuário>`, sem o nome do jogador, IPs, e-mails nem chaves. Nos ids, o nome de
//! arquivo com um dado desses vira um apelido ([`alias`]).

mod alias;
mod bisect;
pub(crate) mod external;
pub(crate) mod initial;
mod perf;
pub(crate) mod proposals;
mod read;
pub(crate) mod standalone;
mod xray;

use read::failed;
pub(crate) use read::{MAX_LOG_BYTES, read_log_text};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use async_trait::async_trait;
use serde_json::Value;
use warden_ai::external::{
    GET_BISECT_RESULT, GET_MIXIN_REPORT, GET_MOD_CHANGELOG, SEARCH_MOD_ISSUES,
};
use warden_ai::proposals::{ProposalKind, ProposalSummary};
use warden_ai::tools::{
    GET_PERFORMANCE_PROFILE, GET_TEST_PERFORMANCE, KnownMods, ToolOutput, ToolRegistry, ToolSource,
};
use warden_core::{CancellationToken, PackId};
use warden_diagnostics::{Placeholder, Redactor};
use warden_secrets::{SecretKind, SecretString};
use warden_versioning::publish::{scan_player_notes, unmarked};

use crate::state::AppState;

/// As ferramentas declaradas em toda conversa.
pub(crate) fn registry() -> ToolRegistry {
    ToolRegistry::new()
        // D-14: consultas externas, raio-x, busca do culpado e propostas.
        .with_extra(warden_ai::external::tools())
        .with_extra(warden_ai::proposals::tools())
}

/// Um argumento de texto (vazio se faltar).
fn text_arg(args: &Value, key: &str) -> String {
    args.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned()
}

/// A redação com o que o app sabe agora: o ambiente, o nome do jogador, as chaves e as versões do
/// pack em `root` (`None` numa conversa sem pack).
pub(crate) fn redactor_of(state: &AppState, root: Option<&Path>) -> Redactor {
    let redactor =
        crate::commands::report::redactor(&state.settings.get().player_name, &state.secrets);
    crate::commands::report::with_pack_versions(redactor, root)
}

/// Redige de novo uma linha de config, que já vem redigida com o arquivo inteiro: sozinha, ela ainda
/// esconde o que outra linha fez parecer uma versão. Os marcadores ficam como estão. O comentário de
/// uma chave sem valor (`token: <segredo> do bot`) vira outro segredo ao lado, e os dois são um só.
fn redacted_again(redactor: &Redactor, line: &str) -> String {
    let marker = Placeholder::Secret.text();
    redactor
        .redact_again(line)
        .replace(&marker.repeat(2), marker)
}

/// Os valores do cofre que dá para ler, um por um: o que falhar não tira os outros.
fn stored_values(state: &AppState) -> Vec<SecretString> {
    SecretKind::ALL
        .into_iter()
        .filter_map(|kind| state.secrets.get(kind).ok().flatten())
        .collect()
}

/// Id de sessão das ferramentas de log para o arquivo escolhido no computador.
pub(crate) const LOCAL_FILE_SESSION: &str = "arquivo";
/// Id de sessão das ferramentas de log para o log aberto por um link (conversa sem pack, D-19).
pub(crate) const LINK_SESSION: &str = "link";

/// Quem lê os dados de um pack para a IA, numa rodada do laço.
pub(crate) struct PackTools<'a> {
    pub(crate) state: &'a AppState,
    pub(crate) pack_id: PackId,
    pub(crate) root: PathBuf,
    pub(crate) redactor: Redactor,
    /// O log escolhido no computador, já redigido (conversas com essa origem).
    pub(crate) local_log: Option<PathBuf>,
    /// O cancelamento da conversa: as consultas de rede da D-14 param junto.
    pub(crate) cancel: CancellationToken,
    /// Logs já lidos e redigidos nesta rodada, por sessão.
    logs: Mutex<HashMap<String, Arc<Vec<String>>>>,
    /// `redactor` com as versões do loader que esses logs escrevem: as linhas saem uma por uma.
    log_redactor: Mutex<Redactor>,
    /// Os mods do pack (com os ids dos jars), lidos uma vez.
    mods: tokio::sync::OnceCell<read::PackMods>,
    /// Os valores do cofre, lidos uma vez, para conferir os textos do usuário.
    vault: OnceLock<Vec<SecretString>>,
}

impl<'a> PackTools<'a> {
    pub(crate) fn new(
        state: &'a AppState,
        pack_id: PackId,
        root: PathBuf,
        local_log: Option<PathBuf>,
    ) -> Self {
        let redactor = redactor_of(state, Some(&root));
        Self::with_redactor(state, pack_id, root, local_log, redactor)
    }

    fn with_redactor(
        state: &'a AppState,
        pack_id: PackId,
        root: PathBuf,
        local_log: Option<PathBuf>,
        redactor: Redactor,
    ) -> Self {
        Self {
            state,
            pack_id,
            root,
            log_redactor: Mutex::new(redactor.clone()),
            redactor,
            local_log,
            cancel: CancellationToken::new(),
            logs: Mutex::new(HashMap::new()),
            mods: tokio::sync::OnceCell::new(),
            vault: OnceLock::new(),
        }
    }

    /// Um texto que o usuário escreveu em Markdown (a nota de um mod, a mensagem de uma versão)
    /// como pode ir para a IA. A redação o lê sem os escapes e as entidades, que escondem uma
    /// chave (`ghp\_…`); a linha em que a marcação ainda parte uma chave não vai. A conferência é
    /// a mesma de Publicar (ADR-0348).
    pub(crate) fn written_by_user(&self, text: &str) -> String {
        let stored = self.vault.get_or_init(|| stored_values(self.state));
        let redacted = self.redactor.redact(&unmarked(text)).text;
        let lines: Vec<&str> = redacted
            .split('\n')
            .map(|line| {
                if scan_player_notes(line, stored).is_some() {
                    Placeholder::Secret.text()
                } else {
                    line
                }
            })
            .collect();
        lines.join("\n")
    }

    /// O começo da mensagem de uma versão, como vai para a IA. A mensagem guarda as notas dos
    /// mods com o escape do Markdown: ele sai antes, para o texto voltar a ser o escrito.
    pub(crate) fn version_summary(&self, message: &str) -> String {
        let shown = self.written_by_user(&unmarked(message));
        shown.lines().take(12).collect::<Vec<_>>().join("\n")
    }

    /// Os apelidos dos ids deste pack.
    fn aliases(&self) -> alias::Aliases<'_> {
        alias::Aliases {
            redactor: &self.redactor,
            pack_id: self.pack_id,
        }
    }

    /// O resultado da ferramenta `name` como pode sair: nada escapa da redação, nem os ids nem as
    /// mensagens de erro (que podem ter caminhos).
    fn redacted(
        &self,
        name: &str,
        output: Result<ToolOutput, String>,
    ) -> Result<ToolOutput, String> {
        let mut output = output.map_err(|message| self.redactor.redact(&message).text)?;
        let redactor = match name {
            "search_log" | "read_log" => self
                .log_redactor
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            "get_crash_report" | "read_config" => self
                .redactor
                .learning_versions_from(output.items.iter().map(|item| item.text.as_str())),
            _ => self.redactor.clone(),
        };
        for item in &mut output.items {
            item.text = if read::brings_versions(name, &item.id) {
                redactor.redact_keeping_versions(&item.text).text
            } else if matches!(name, "read_config" | "search_configs") {
                redacted_again(&redactor, &item.text)
            } else {
                redactor.redact(&item.text).text
            };
        }
        self.aliases().hide_ids(&mut output.items);
        Ok(output)
    }

    /// As consultas de rede param quando `cancel` for cancelado (o da conversa).
    pub(crate) fn with_cancel(mut self, cancel: CancellationToken) -> Self {
        self.cancel = cancel;
        self
    }

    fn cached_log(&self, session: &str) -> Option<Arc<Vec<String>>> {
        self.logs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(session)
            .cloned()
    }

    fn store_log(&self, session: &str, lines: Vec<String>) -> Arc<Vec<String>> {
        let lines = Arc::new(lines);
        let mut redactor = self
            .log_redactor
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *redactor = redactor.learning_versions_from(lines.iter().map(String::as_str));
        drop(redactor);
        self.logs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(session.to_owned(), Arc::clone(&lines));
        lines
    }

    /// A lista de mods da rodada. Pede a trava do pack na primeira vez: quem chama não pode estar
    /// com ela. O erro não fica guardado, e a próxima ferramenta tenta de novo.
    async fn pack_mods(&self) -> Result<&read::PackMods, String> {
        self.mods
            .get_or_try_init(|| read::PackMods::load(self))
            .await
    }
}

#[async_trait]
impl ToolSource for PackTools<'_> {
    async fn call(&self, name: &str, args: &Value) -> Result<ToolOutput, String> {
        let output = match name {
            SEARCH_MOD_ISSUES => external::search_mod_issues(self, args).await,
            GET_MOD_CHANGELOG => external::mod_changelog(self, args).await,
            GET_MIXIN_REPORT => xray::mixin_report(self, args).await,
            GET_BISECT_RESULT => bisect::bisect_result(self),
            GET_TEST_PERFORMANCE => perf::test_performance(self, args).await,
            GET_PERFORMANCE_PROFILE => {
                perf::performance_profile(self, &text_arg(args, "session_id")).await
            }
            _ => return read::call(self, name, args).await,
        };
        self.redacted(name, output)
    }

    async fn known_mods(&self) -> KnownMods {
        match self.pack_mods().await {
            Ok(mods) => mods.known(),
            Err(error) => {
                tracing::warn!(pack_id = %self.pack_id, %error, "a IA ficou sem a lista de mods");
                KnownMods::default()
            }
        }
    }

    async fn check_proposal(&self, change: &ProposalKind) -> Result<ProposalSummary, String> {
        proposals::check(self, change)
            .await
            .map_err(|message| self.redactor.redact(&message).text)
    }
}

#[cfg(test)]
mod tests;
