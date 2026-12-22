//! Medida do tempo de cada pedido a um provedor (testes de rede): um [`Provider`] que repassa
//! tudo ao de verdade e anota quanto cada pedido levou, como terminou e quantos tokens gastou.
//! Nunca guarda nem escreve o conteúdo da conversa em log, nem a chave.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use warden_ai::Result;
use warden_ai::conversation::TokenUsage;
use warden_ai::providers::{
    AiProvider, ChatRequest, ChatResponse, Failure, ModelChoices, Provider, ToolResult,
};
use warden_core::CancellationToken;

/// Como um pedido terminou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Resposta 200 que o laço pode usar.
    Answered,
    /// Passou do tempo-limite.
    TimedOut,
    /// O provedor não atendeu: sobrecarga, limite por minuto, cota ou falta de conexão.
    Refused,
    /// Qualquer outro erro (pedido recusado, resposta malformada, chave…).
    Failed,
}

/// Um pedido medido.
#[derive(Debug, Clone)]
pub struct Round {
    pub model: String,
    pub took: Duration,
    pub outcome: Outcome,
    pub usage: TokenUsage,
    /// Chamadas de ferramenta da resposta.
    pub calls: usize,
    /// O nome da falha, sem o texto dela.
    pub failure: Option<String>,
}

impl std::fmt::Display for Round {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} | {:.1} s | ", self.model, self.took.as_secs_f64())?;
        match &self.failure {
            Some(failure) => write!(f, "{failure}"),
            None => write!(
                f,
                "respondeu | entrada {} (cache {}), pensamento {}, saída {} | {} chamada(s)",
                self.usage.prompt,
                self.usage.cached,
                self.usage.thoughts,
                self.usage.output,
                self.calls
            ),
        }
    }
}

/// A falha como categoria e código, sem o texto da API.
fn failure_name(failure: &Failure) -> (Outcome, String) {
    match failure {
        Failure::Network(warden_http::Error::Timeout { .. }) => {
            (Outcome::TimedOut, "tempo-limite".into())
        }
        Failure::Network(_) => (Outcome::Refused, "sem conexão".into()),
        Failure::Overloaded { status } => (Outcome::Refused, format!("HTTP {status}, sobrecarga")),
        Failure::PerMinute { wait } => (
            Outcome::Refused,
            format!("limite por minuto, esperar {} s", wait.as_secs()),
        ),
        Failure::Quota { .. } => (Outcome::Refused, "cota diária".into()),
        Failure::Malformed { reason, .. } => (Outcome::Failed, format!("malformada ({reason})")),
        Failure::Billing { .. } => (Outcome::Failed, "cobrança".into()),
        Failure::KeyInvalid { status } => (Outcome::Failed, format!("HTTP {status}, chave")),
        Failure::Rejected { status, .. } => (Outcome::Failed, format!("HTTP {status}, recusado")),
        Failure::Fatal(_) => (Outcome::Failed, "erro fatal".into()),
    }
}

/// Manda um pedido e mede.
pub async fn measure(
    provider: &dyn Provider,
    request: &ChatRequest,
    cancel: &CancellationToken,
) -> (Round, std::result::Result<ChatResponse, Failure>) {
    let start = Instant::now();
    let result = provider.generate(request, cancel).await;
    let took = start.elapsed();
    let model = request.model.clone();
    let round = match &result {
        Ok(reply) => Round {
            model,
            took,
            outcome: Outcome::Answered,
            usage: reply.usage,
            calls: reply.message.calls.len(),
            failure: None,
        },
        Err(failure) => {
            let (outcome, name) = failure_name(failure);
            Round {
                model,
                took,
                outcome,
                usage: TokenUsage::default(),
                calls: 0,
                failure: Some(name),
            }
        }
    };
    (round, result)
}

/// O provedor medido.
pub struct Measured<'a> {
    inner: &'a dyn Provider,
    label: &'static str,
    rounds: Mutex<Vec<Round>>,
    /// O pedido que mais demorou, para repetir depois.
    slowest: Mutex<Option<(Round, ChatRequest)>>,
}

impl<'a> Measured<'a> {
    pub fn new(inner: &'a dyn Provider, label: &'static str) -> Self {
        Self {
            inner,
            label,
            rounds: Mutex::default(),
            slowest: Mutex::default(),
        }
    }

    pub fn rounds(&self) -> Vec<Round> {
        self.rounds.lock().unwrap().clone()
    }

    /// O pedido que mais demorou, com a medida dele.
    pub fn slowest(&self) -> Option<(Round, ChatRequest)> {
        self.slowest.lock().unwrap().clone()
    }
}

#[async_trait]
impl Provider for Measured<'_> {
    fn id(&self) -> AiProvider {
        self.inner.id()
    }

    fn timeout(&self) -> Duration {
        self.inner.timeout()
    }

    async fn generate(
        &self,
        request: &ChatRequest,
        cancel: &CancellationToken,
    ) -> std::result::Result<ChatResponse, Failure> {
        let (round, result) = measure(self.inner, request, cancel).await;
        {
            let mut slowest = self.slowest.lock().unwrap();
            if slowest
                .as_ref()
                .is_none_or(|(worst, _)| round.took > worst.took)
            {
                *slowest = Some((round.clone(), request.clone()));
            }
        }
        let mut rounds = self.rounds.lock().unwrap();
        rounds.push(round.clone());
        // Na hora, e não no fim: se o nextest encerrar o teste, o que já foi medido fica no log.
        eprintln!("{}: pedido {} | {round}", self.label, rounds.len());
        result
    }

    async fn count_tokens(
        &self,
        request: &ChatRequest,
        cancel: &CancellationToken,
    ) -> std::result::Result<Option<u64>, Failure> {
        self.inner.count_tokens(request, cancel).await
    }

    async fn models(&self) -> Result<ModelChoices> {
        self.inner.models().await
    }

    fn tool_result_text(&self, result: &ToolResult) -> String {
        self.inner.tool_result_text(result)
    }
}
