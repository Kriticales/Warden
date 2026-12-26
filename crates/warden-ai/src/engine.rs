//! O laço sem estado (ARCHITECTURE §9.5 "Laço"; ADR-0055 e ADR-0060; S-R5-4 §16 itens 2 a 6),
//! a partir do `laco.rs` do spike. Fala só com o trait [`Provider`], no formato comum: não
//! conhece a API de nenhum provedor.
//!
//! - O histórico inteiro vai em cada requisição; o campo opaco de cada resposta (no Gemini, o
//!   `content` inteiro, com as *thought signatures*) é guardado e reenviado **intacto**
//!   (CA-T14-14).
//! - Quando o Warden é atualizado, as instruções e as ferramentas podem mudar no meio de uma
//!   conversa: a conversa guarda a partir de que mensagem valem as atuais
//!   ([`Conversation::bind_prefix`]), para o provedor que prende o raciocínio a elas.
//! - Declarações fixas por conversa; entre as rodadas muda só a lista de nomes permitidos
//!   ([`ToolRegistry::allowed`], [`ToolChoice::Required`]).
//! - Todos os resultados de uma rodada numa só mensagem, cada um com o `id` da chamada.
//! - Resposta final pela ferramenta `responder`. Reserva: quando o modelo responde em texto, ou
//!   ao passar de 8 rodadas ou do teto de tokens da pergunta, uma requisição sem ferramentas
//!   ([`ToolChoice::None`]) com a resposta em JSON pelo esquema (CA-T14-18).
//! - Novas tentativas (S-R5-4 §13), pela classificação comum ([`Failure`]): temporário
//!   (sobrecarga, falta de conexão, tempo esgotado sem modelo mais leve) até 4 vezes com espera
//!   exponencial (2, 4, 8, 16 s); resposta malformada, texto vazio e resposta final vazia até 2
//!   vezes, **sem mexer no histórico**; limite por minuto espera o tempo pedido (até 60 s), com a espera visível
//!   ([`LiveStatus::WaitingPerMinute`]); cota esgotada para na hora, sem horário; cobrança e
//!   chave recusada param tudo.
//! - Cota diária do modelo da conversa esgotada, ou tempo-limite estourado, com um modelo mais
//!   leve conhecido ([`Conversation::fallback_model`], no Gemini o Flash-Lite): a mesma
//!   requisição vai de novo com o mais leve, sem espera, só naquela pergunta, e a pergunta guarda
//!   a troca e o motivo ([`ConversationTurn::fallback_model`] e
//!   [`ConversationTurn::fallback_reason`]) para a tela avisar (ADR-0060, complemento de
//!   19/10/2026, e D-15b). O tempo-limite troca já na primeira vez, sem as novas tentativas no
//!   mesmo modelo. A próxima pergunta volta ao modelo da conversa.
//! - A mesma troca vale quando nenhuma requisição estoura, mas a soma das rodadas da pergunta
//!   passa de 3 min ([`Limits::strong_model_wait`]; ADR-0074).
//! - E vale quando a sobrecarga ou o limite por minuto do modelo da conversa continua depois das
//!   novas tentativas, ou quando a próxima só sairia depois desses 3 min (ADR-0090). Sem modelo
//!   mais leve, as novas tentativas vão até o fim e o erro sai como sempre.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use warden_core::{CancellationToken, DomainCode, DomainError};
use warden_http::Timer;

use crate::conversation::{
    AnswerLimit, AnswerVia, Conversation, ConversationTurn, FallbackReason, FinalAnswer, ToolStep,
    TurnFailure,
};
use crate::error::{Error, Result};
use crate::evidence::check_answer;
use crate::proposals;
use crate::providers::{
    ChatRequest, ChatResponse, Failure, Message, Provider, Role, SearchMode, StopReason, ToolCall,
    ToolChoice, ToolResult,
};
use crate::schema::{self, ROUND_LIMIT_MESSAGE, SYSTEM_PROMPT};
use crate::tools::{
    NOT_ALLOWED, RESPOND, ToolRegistry, ToolSource, error_response, permitted, response_of,
};

/// Limites do laço.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Rodadas de ferramenta por pergunta (ARCHITECTURE §9.5: 8).
    pub max_rounds: u32,
    /// Novas tentativas por requisição em 503, 500, rede e tempo esgotado.
    pub transient_retries: u32,
    /// Novas tentativas por rodada em respostas do modelo com problema.
    pub model_retries: u32,
    /// Esperas do limite por minuto por requisição.
    pub rate_waits: u32,
    /// Teto de tokens processados por pergunta (ARCHITECTURE §9.5 "Laço"; ADR-0100): passando
    /// dele, a pergunta vai para a reserva, sem mais consultas, como no estouro das rodadas. A
    /// pergunta seguinte conta de novo.
    pub max_tokens: u64,
    /// Quanto uma pergunta espera o modelo da conversa, somando as rodadas, antes de seguir no
    /// mais leve (ADR-0074). O tempo-limite de cada requisição não cobre a lentidão espalhada:
    /// 8 rodadas de até 120 s passariam de 15 min. Sem modelo mais leve, não vale.
    pub strong_model_wait: Duration,
}

impl Limits {
    /// Os limites de uma pergunta no modo dado (ADR-0064): "Procurar rápido" faz menos
    /// consultas; sem modo (Gemini e conversas antigas), as 8 de sempre.
    #[must_use]
    pub fn for_mode(mode: Option<SearchMode>) -> Self {
        Self {
            max_rounds: mode.map_or(Self::default().max_rounds, SearchMode::max_rounds),
            ..Self::default()
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_rounds: 8,
            transient_retries: 4,
            model_retries: 2,
            rate_waits: 4,
            // Uma conversa típica processa de 10 a 100 mil (S-R5-4 §14); o teto só pega a pergunta
            // que fugiu do normal (cerca de US$ 0,15 no Flash-Lite).
            max_tokens: 400_000,
            // As 22 conversas do Noturno que passaram entre 20/10 e 21/12/2026 levaram de 32 a
            // 144 s: 3 min não corta nenhuma delas.
            strong_model_wait: Duration::from_secs(180),
        }
    }
}

/// O que a conversa está fazendo agora (para a tela).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum LiveStatus {
    /// Esperando a IA.
    Thinking,
    /// "Aguardando o limite por minuto do plano gratuito…".
    #[serde(rename_all = "camelCase")]
    WaitingPerMinute {
        /// Segundos de espera.
        #[specta(type = specta_typescript::Number)]
        seconds: u64,
    },
    /// O provedor ficou sobrecarregado ou não respondeu; nova tentativa.
    #[serde(rename_all = "camelCase")]
    Retrying {
        /// Qual tentativa (1 a 4).
        attempt: u32,
        /// De quantas.
        of: u32,
    },
}

/// Quem acompanha o laço (a `warden-app`: grava a conversa, avisa a interface).
#[async_trait]
pub trait Observer: Send + Sync {
    /// A conversa mudou (pergunta, rodada, resposta ou erro): gravar e avisar.
    async fn changed(&self, conversation: &Conversation);
    /// O estado de agora mudou (esperas visíveis).
    fn live(&self, live: LiveStatus);
}

/// Observador que não faz nada (testes, contagem de tokens).
#[derive(Debug, Default)]
pub struct NoObserver;

#[async_trait]
impl Observer for NoObserver {
    async fn changed(&self, _conversation: &Conversation) {}
    fn live(&self, _live: LiveStatus) {}
}

/// O laço de uma conversa.
pub struct Engine<'a> {
    /// O provedor da conversa.
    pub provider: &'a dyn Provider,
    /// As ferramentas declaradas.
    pub registry: &'a ToolRegistry,
    /// Quem lê os dados.
    pub source: &'a dyn ToolSource,
    /// Quem acompanha.
    pub observer: &'a dyn Observer,
    /// O relógio das esperas.
    pub timer: Arc<dyn Timer>,
    /// Cancelamento (conversa apagada).
    pub cancel: CancellationToken,
    /// Os limites.
    pub limits: Limits,
}

/// Agora, em milissegundos desde 1970.
#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Acrescenta uma pergunta (novo turno) sem mandar nada: [`Engine::run`] manda depois.
pub fn push_question(conversation: &mut Conversation, question: String) {
    let tokens_before = conversation.usage.total();
    conversation.messages.push(Message::user(question.clone()));
    conversation.turns.push(ConversationTurn {
        question,
        asked_at_ms: now_ms(),
        steps: Vec::new(),
        answer: None,
        failure: None,
        fallback_model: None,
        fallback_reason: None,
        mode: None,
        model: None,
        tokens_before,
    });
    conversation.updated_at_ms = now_ms();
}

/// A última pergunta ainda não tem resposta final (esperando a IA ou parada por um erro).
#[must_use]
pub fn pending(conversation: &Conversation) -> bool {
    conversation
        .turns
        .last()
        .is_some_and(|turn| turn.answer.is_none())
}

/// O que a requisição pede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Rodada de ferramentas (só os nomes liberados nesta etapa).
    Tools {
        /// A IA já abriu um suspeito.
        opened: bool,
    },
    /// Reserva: sem ferramentas, resposta em JSON pelo esquema.
    Final,
}

/// O que voltou de uma requisição que o laço não repete sozinho.
enum Sent {
    /// Uma resposta que dá para usar.
    Reply(ChatResponse),
    /// Uma resposta malformada (o laço decide repetir, sem mexer no histórico).
    Malformed(String),
}

impl Engine<'_> {
    /// O SHA-256 do que vai antes do histórico em todo pedido: as instruções e as ferramentas.
    fn prefix_hash(&self) -> Result<String> {
        let prefix = serde_json::to_vec(&(SYSTEM_PROMPT, self.registry.declarations()))
            .map_err(|error| Error::Internal(format!("resumir as ferramentas: {error}")))?;
        Ok(format!("{:x}", Sha256::digest(prefix)))
    }

    /// O pedido com o histórico dado, como ele sai agora. O raciocínio vale a partir de
    /// `prefix_from` ([`Conversation::prefix_from`]).
    fn request(
        &self,
        model: &str,
        messages: &[Message],
        prefix_from: usize,
        mode: Mode,
    ) -> ChatRequest {
        let (choice, response_schema) = match mode {
            Mode::Tools { opened } => (
                ToolChoice::Required(
                    self.registry
                        .allowed(opened)
                        .into_iter()
                        .map(ToOwned::to_owned)
                        .collect(),
                ),
                None,
            ),
            Mode::Final => (ToolChoice::None, Some(schema::answer_schema())),
        };
        let mut all = Vec::with_capacity(messages.len() + 1);
        all.push(Message::system(SYSTEM_PROMPT));
        let reasoning_from = all.len() + prefix_from;
        all.extend(messages.iter().cloned());
        ChatRequest {
            model: model.to_owned(),
            messages: all,
            reasoning_from,
            tools: self.registry.declarations(),
            choice,
            response_schema,
        }
    }

    /// O tamanho do pedido inteiro como ele sairia agora (sistema, ferramentas e conversa),
    /// contado pelo provedor (`None`: o provedor não conta). Só para uma conversa ainda sem
    /// respostas: conta o raciocínio do histórico como válido.
    pub async fn count_tokens(&self, model: &str, messages: &[Message]) -> Result<Option<u64>> {
        let request = self.request(model, messages, 0, Mode::Tools { opened: false });
        self.provider
            .count_tokens(&request, &self.cancel)
            .await
            .map_err(|failure| failure.into_error(model))
    }

    /// Faz uma pergunta (novo turno) e roda o laço até a resposta final conferida.
    pub async fn ask(&self, conversation: &mut Conversation, question: String) -> Result<()> {
        push_question(conversation, question);
        self.observer.changed(conversation).await;
        self.run(conversation).await
    }

    /// Roda (ou retoma, depois de um erro) a última pergunta. O erro fica gravado na pergunta
    /// e também volta para quem chamou.
    pub async fn run(&self, conversation: &mut Conversation) -> Result<()> {
        if let Some(turn) = conversation.turns.last_mut() {
            turn.failure = None;
        }
        let result = match self.prefix_hash() {
            Ok(hash) => {
                conversation.bind_prefix(hash);
                self.run_turn(conversation).await
            }
            Err(error) => Err(error),
        };
        if let Err(error) = &result {
            if let Some(turn) = conversation.turns.last_mut() {
                turn.failure = Some(failure_of(error));
            }
            conversation.updated_at_ms = now_ms();
            self.observer.changed(conversation).await;
        }
        result
    }

    /// Rodadas de ferramenta já feitas nesta pergunta e se a reserva já foi pedida.
    fn progress(conversation: &Conversation) -> (u32, bool) {
        let question = conversation
            .turns
            .last()
            .map_or("", |turn| turn.question.as_str());
        let start = conversation
            .messages
            .iter()
            .rposition(|message| message.user_text() == Some(question))
            .unwrap_or(0);
        let rounds = conversation.messages[start..]
            .iter()
            .filter(|message| message.role == Role::Assistant && !message.calls.is_empty())
            .count();
        let limit_sent = conversation
            .messages
            .last()
            .and_then(Message::user_text)
            .is_some_and(|text| text == ROUND_LIMIT_MESSAGE);
        (u32::try_from(rounds).unwrap_or(u32::MAX), limit_sent)
    }

    /// O limite que a última pergunta já atingiu, com `rounds` rodadas feitas. O teto de tokens
    /// conta só o que ela processou, somando as retomadas depois de um erro (ADR-0100).
    fn limit_reached(&self, conversation: &Conversation, rounds: u32) -> Option<AnswerLimit> {
        let before = conversation
            .turns
            .last()
            .map_or(0, |turn| turn.tokens_before);
        let used = conversation.usage.total().saturating_sub(before);
        if rounds >= self.limits.max_rounds {
            Some(AnswerLimit::Rounds)
        } else if used >= self.limits.max_tokens {
            Some(AnswerLimit::Tokens)
        } else {
            None
        }
    }

    fn opened(&self, conversation: &Conversation) -> bool {
        conversation
            .turns
            .iter()
            .flat_map(|turn| &turn.steps)
            .any(|step| self.registry.opens_suspects(&step.name))
    }

    #[allow(clippy::too_many_lines)] // o laço inteiro num lugar só, como no spike
    async fn run_turn(&self, conversation: &mut Conversation) -> Result<()> {
        let (mut rounds, mut fallback) = Self::progress(conversation);
        let mut model_retries = 0;
        // Retomada depois do aviso do limite: o motivo sai da mesma conta de antes.
        let mut limit = if fallback {
            self.limit_reached(conversation, rounds)
        } else {
            None
        };
        // A pergunta que já trocou para o modelo mais leve (retomada depois de um erro) continua
        // nele;
        // e a do modo escolhido (ADR-0064), no modelo do modo.
        let mut model = conversation.turns.last().map_or_else(
            || conversation.model.clone(),
            |turn| turn.model_or(&conversation.model).to_owned(),
        );
        let started = self.timer.now();
        loop {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if self.timer.now().saturating_sub(started) >= self.limits.strong_model_wait
                && let Some(lighter) = lighter_than(conversation, &model)
            {
                // Nenhuma rodada estourou sozinha, mas a soma delas já passou do que a pessoa
                // espera: o resto da pergunta segue no mais leve.
                self.switch_model(conversation, &mut model, lighter, FallbackReason::Timeout)
                    .await;
            }
            if !fallback && let Some(reached) = self.limit_reached(conversation, rounds) {
                // Estourou as rodadas ou o teto de tokens: o Warden avisa e pede a resposta sem
                // ferramentas.
                conversation
                    .messages
                    .push(Message::user(ROUND_LIMIT_MESSAGE));
                fallback = true;
                limit = Some(reached);
            }
            let mode = if fallback {
                Mode::Final
            } else {
                Mode::Tools {
                    opened: self.opened(conversation),
                }
            };
            let request = self.request(
                &model,
                &conversation.messages,
                conversation.prefix_from,
                mode,
            );
            let sent = match self.send(conversation, &request, started).await {
                Ok(sent) => sent,
                Err(error) => {
                    let (Some(reason), Some(lighter)) =
                        (switch_reason(&error), lighter_than(conversation, &model))
                    else {
                        return Err(error);
                    };
                    // O modelo da conversa não atende agora: esta pergunta segue no mais leve.
                    self.switch_model(conversation, &mut model, lighter, reason)
                        .await;
                    continue;
                }
            };
            // Uma resposta cortada ou recusada chega com cara de inteira: vale como malformada.
            let sent = match sent {
                Sent::Reply(reply) => match unusable(&reply, mode) {
                    Some(reason) => Sent::Malformed(reason),
                    None => Sent::Reply(reply),
                },
                malformed @ Sent::Malformed(_) => malformed,
            };
            let content = match sent {
                Sent::Reply(reply) => reply.message,
                Sent::Malformed(reason) => {
                    // Erro recuperável do modelo: nova tentativa sem tocar no histórico.
                    model_retries += 1;
                    if model_retries > self.limits.model_retries {
                        return Err(Error::BadResponse { reason });
                    }
                    tracing::info!(reason, "resposta do modelo com problema; nova tentativa");
                    continue;
                }
            };
            let calls = content.calls.clone();

            if fallback {
                // Reserva: o JSON vem no texto.
                let parsed = parse_json_text(&content.text);
                let proposed = proposals::made_in_last_turn(conversation);
                match parsed {
                    Some(answer)
                        if calls.is_empty() && !schema::degenerate_given(&answer, proposed) =>
                    {
                        conversation.messages.push(content);
                        self.finish(conversation, &answer, AnswerVia::Fallback, limit)
                            .await;
                        return Ok(());
                    }
                    _ => {
                        model_retries += 1;
                        if model_retries > self.limits.model_retries {
                            return Err(match limit {
                                Some(limit) => Error::ToolLimit {
                                    limit,
                                    rounds: self.limits.max_rounds,
                                },
                                None => Error::BadResponse {
                                    reason: "a resposta final não veio em JSON válido".into(),
                                },
                            });
                        }
                        continue;
                    }
                }
            }

            if let Some(respond) = calls.iter().find(|call| call.name == RESPOND) {
                let answer = respond.args.clone();
                // As propostas do mesmo lote valem, mas só com uma resposta que será aceita:
                // a repetida não deixa cartão nem passo. A que ficar vazia mesmo com elas (resumo
                // de reticências) nem as confere.
                let closing = if schema::degenerate_given(&answer, true) {
                    None
                } else {
                    let closing = self.close(conversation, &calls).await;
                    let proposed = proposals::made_in_last_turn(conversation);
                    (!schema::degenerate_given(&answer, proposed)).then_some(closing)
                };
                let Some((responses, steps)) = closing else {
                    model_retries += 1;
                    if model_retries > self.limits.model_retries {
                        return Err(Error::BadResponse {
                            reason: "resposta final vazia".into(),
                        });
                    }
                    continue;
                };
                if let Some(turn) = conversation.turns.last_mut() {
                    turn.steps.extend(steps);
                }
                // A chamada e uma resposta curta entram no histórico, para a conversa poder
                // continuar com outra pergunta.
                conversation.messages.push(content);
                conversation.messages.push(Message::tool_results(responses));
                self.finish(conversation, &answer, AnswerVia::Respond, limit)
                    .await;
                return Ok(());
            }

            if calls.is_empty() {
                if content.text.trim().is_empty() {
                    // Visto no gemini-3.5-flash: STOP com texto vazio.
                    model_retries += 1;
                    if model_retries > self.limits.model_retries {
                        return Err(Error::BadResponse {
                            reason: "resposta vazia".into(),
                        });
                    }
                    continue;
                }
                // Respondeu em texto: a reserva pede o JSON sem ferramentas (o texto não entra
                // no histórico).
                fallback = true;
                continue;
            }

            // Rodada de ferramentas: a resposta do modelo volta exatamente como veio.
            conversation.messages.push(content);
            let mut responses = Vec::with_capacity(calls.len());
            for call in &calls {
                let (part, step) = self.execute(conversation, call).await;
                responses.push(part);
                if let Some(turn) = conversation.turns.last_mut() {
                    turn.steps.push(step);
                }
            }
            // Todas as respostas numa só mensagem, depois de todas as chamadas.
            conversation.messages.push(Message::tool_results(responses));
            conversation.updated_at_ms = now_ms();
            self.observer.changed(conversation).await;
            rounds += 1;
            model_retries = 0;
        }
    }

    /// As respostas às chamadas da rodada que trouxe a `responder`: as propostas são conferidas e
    /// viram cartão, com o passo de cada uma; as consultas não são feitas, porque a resposta já
    /// não as usaria.
    async fn close(
        &self,
        conversation: &mut Conversation,
        calls: &[ToolCall],
    ) -> (Vec<ToolResult>, Vec<ToolStep>) {
        let mut responses = Vec::with_capacity(calls.len());
        let mut steps = Vec::new();
        for call in calls {
            if proposals::is_proposal(&call.name) {
                let (response, step) = self.execute(conversation, call).await;
                responses.push(response);
                steps.push(step);
            } else if call.name == RESPOND {
                responses.push(tool_result(call, json!({ "ok": true })));
            } else {
                let unused = error_response("não executada: a resposta final já foi dada");
                responses.push(tool_result(call, unused));
            }
        }
        (responses, steps)
    }

    /// Passa a pergunta para o modelo mais leve e guarda a troca e o motivo, para a tela avisar.
    async fn switch_model(
        &self,
        conversation: &mut Conversation,
        model: &mut String,
        lighter: String,
        reason: FallbackReason,
    ) {
        tracing::info!(%model, %lighter, ?reason, "troca para o modelo mais leve");
        if let Some(turn) = conversation.turns.last_mut() {
            turn.fallback_model = Some(lighter.clone());
            turn.fallback_reason = Some(reason);
        }
        *model = lighter;
        conversation.updated_at_ms = now_ms();
        self.observer.changed(conversation).await;
    }

    /// Executa uma chamada e devolve o resultado e o bloco "Enviado à IA". Uma proposta
    /// (`propose_*`, D-14) não tem efeito: vira um cartão pendente na conversa.
    async fn execute(
        &self,
        conversation: &mut Conversation,
        call: &ToolCall,
    ) -> (ToolResult, ToolStep) {
        let name = call.name.clone();
        let args = call.args.clone();
        let mut ok = false;
        let mut denied = false;
        let mut external = None;
        let response = match self.registry.get(&name) {
            None => error_response(&format!("Ferramenta desconhecida: {name}")),
            Some(spec) if !permitted(spec, conversation.permissions) => {
                denied = true;
                error_response(NOT_ALLOWED)
            }
            Some(_) if proposals::is_proposal(&name) => {
                match proposals::record(conversation, &name, &args, self.source).await {
                    Ok(response) => {
                        ok = true;
                        response
                    }
                    Err(message) => error_response(&message),
                }
            }
            Some(_) => match self.source.call(&name, &args).await {
                Ok(output) => {
                    ok = true;
                    conversation.sent.extend(output.items.iter().cloned());
                    external.clone_from(&output.external);
                    response_of(&output)
                }
                Err(message) => error_response(&message),
            },
        };
        let result = tool_result(call, response);
        let step = ToolStep {
            call_id: call.id.clone(),
            name,
            args: args.to_string(),
            sent: self.provider.tool_result_text(&result),
            ok,
            denied,
            external,
        };
        (result, step)
    }

    async fn finish(
        &self,
        conversation: &mut Conversation,
        answer: &Value,
        via: AnswerVia,
        limit: Option<AnswerLimit>,
    ) {
        let mods = self.source.known_mods().await;
        let checked = check_answer(answer, &conversation.sent, &mods);
        if let Some(turn) = conversation.turns.last_mut() {
            turn.answer = Some(FinalAnswer {
                via,
                round_limit: limit.is_some(),
                limit,
                checked,
                raw: answer.to_string(),
                at_ms: now_ms(),
            });
        }
        conversation.updated_at_ms = now_ms();
        self.observer.changed(conversation).await;
    }

    /// Manda uma requisição com as novas tentativas dos erros temporários e as esperas do
    /// limite por minuto. Devolve as respostas que o provedor leu (usáveis ou malformadas).
    /// `started` é quando a pergunta começou: com um modelo mais leve conhecido, não há nova
    /// tentativa que só sairia depois de [`Limits::strong_model_wait`] (ADR-0090).
    async fn send(
        &self,
        conversation: &mut Conversation,
        request: &ChatRequest,
        started: Duration,
    ) -> Result<Sent> {
        let model = request.model.clone();
        let has_lighter = lighter_than(conversation, &model).is_some();
        let too_late = |wait: Duration| {
            has_lighter
                && (self.timer.now() + wait).saturating_sub(started)
                    >= self.limits.strong_model_wait
        };
        let mut transient = 0;
        let mut waits = 0;
        loop {
            self.observer.live(LiveStatus::Thinking);
            conversation.requests += 1;
            let asked = self.timer.now();
            let result = self.provider.generate(request, &self.cancel).await;
            // Só números: nem o conteúdo da conversa nem a mensagem da API vão para o log.
            tracing::info!(
                %model,
                ms = self.timer.now().saturating_sub(asked).as_millis(),
                answered = result.is_ok(),
                thoughts = result.as_ref().map_or(0, |reply| reply.usage.thoughts),
                "pedido à IA"
            );
            match result {
                Ok(reply) => {
                    conversation.usage.add(reply.usage);
                    conversation.record_round(now_ms(), &reply.sent);
                    return Ok(Sent::Reply(reply));
                }
                Err(Failure::Malformed { reason, usage }) => {
                    conversation.usage.add(usage);
                    return Ok(Sent::Malformed(reason));
                }
                Err(Failure::Network(warden_http::Error::Timeout { .. })) if has_lighter => {
                    // Tempo-limite com um modelo mais leve conhecido: sem novas tentativas no
                    // mesmo modelo, o laço troca de modelo (D-15b).
                    return Err(Error::Timeout {
                        seconds: self.provider.timeout().as_secs(),
                    });
                }
                Err(failure) if failure.is_temporary() => {
                    let late = too_late(backoff_wait(transient + 1));
                    if late || transient >= self.limits.transient_retries {
                        return Err(match failure {
                            Failure::Network(warden_http::Error::Timeout { .. }) => {
                                Error::Timeout {
                                    seconds: self.provider.timeout().as_secs(),
                                }
                            }
                            // Conexões que caem até acabar a espera da pergunta: para o laço é
                            // demora, e ele troca de modelo. Sem ela, é falta de internet, que
                            // também pararia o mais leve.
                            Failure::Network(_) if late => Error::Timeout {
                                seconds: self.limits.strong_model_wait.as_secs(),
                            },
                            other => other.into_error(&model),
                        });
                    }
                    transient += 1;
                    self.backoff(transient).await?;
                }
                Err(Failure::PerMinute { wait }) => {
                    let wait = wait + Duration::from_secs(1);
                    if waits >= self.limits.rate_waits || too_late(wait) {
                        return Err(Error::RateLimited { waits });
                    }
                    waits += 1;
                    self.observer.live(LiveStatus::WaitingPerMinute {
                        seconds: wait.as_secs(),
                    });
                    self.sleep(wait).await?;
                }
                Err(failure) => return Err(failure.into_error(&model)),
            }
        }
    }

    /// Espera a nova tentativa, com o aviso na tela.
    async fn backoff(&self, attempt: u32) -> Result<()> {
        self.observer.live(LiveStatus::Retrying {
            attempt,
            of: self.limits.transient_retries,
        });
        self.sleep(backoff_wait(attempt)).await
    }

    async fn sleep(&self, duration: Duration) -> Result<()> {
        tokio::select! {
            () = self.cancel.cancelled() => Err(Error::Cancelled),
            () = self.timer.sleep(duration) => Ok(()),
        }
    }
}

/// A espera antes da nova tentativa `attempt`: 2, 4, 8, 16 s.
fn backoff_wait(attempt: u32) -> Duration {
    Duration::from_secs(1u64 << attempt.min(6))
}

/// O motivo da troca para o mais leve quando o modelo da conversa falha com `error` (`None`: a
/// troca não ajudaria, a pergunta para com o erro).
fn switch_reason(error: &Error) -> Option<FallbackReason> {
    match error {
        Error::QuotaExceeded { .. } => Some(FallbackReason::Quota),
        Error::Timeout { .. } => Some(FallbackReason::Timeout),
        Error::Unavailable { .. } => Some(FallbackReason::Overloaded),
        Error::RateLimited { .. } => Some(FallbackReason::PerMinute),
        _ => None,
    }
}

/// O motivo de parada que impede de usar uma resposta que veio bem formada (`None`: dá para usar).
///
/// Cortada pelo limite de tamanho, uma chamada pode chegar como objeto parcial válido, e o JSON da
/// reserva, incompleto; o texto de uma rodada de ferramentas segue para a reserva de qualquer jeito.
/// `refusal` e `schema_enforcement_failed` são da API da Anthropic, que manda não usar o conteúdo.
/// Os outros motivos não são erro: o Gemini usa vários.
fn unusable(reply: &ChatResponse, mode: Mode) -> Option<String> {
    match &reply.stop {
        StopReason::Length if mode == Mode::Final || !reply.message.calls.is_empty() => {
            Some("resposta cortada pelo limite de tamanho".to_owned())
        }
        StopReason::Other(stop)
            if matches!(stop.as_str(), "refusal" | "schema_enforcement_failed") =>
        {
            Some(format!("o provedor parou a resposta: {stop}"))
        }
        _ => None,
    }
}

/// O modelo mais leve da conversa, se ele não é o que está em uso.
fn lighter_than(conversation: &Conversation, model: &str) -> Option<String> {
    conversation
        .fallback_model
        .clone()
        .filter(|lighter| lighter != model)
}

/// O resultado de uma chamada, com o `id` dela.
fn tool_result(call: &ToolCall, content: Value) -> ToolResult {
    ToolResult {
        id: call.id.clone(),
        name: call.name.clone(),
        content,
    }
}

/// O JSON da resposta de reserva (aceita a cerca de código `json` de alguns modelos).
fn parse_json_text(text: &str) -> Option<Value> {
    let trimmed = text.trim();
    let inner = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .unwrap_or(trimmed)
        .trim();
    serde_json::from_str::<Value>(inner)
        .ok()
        .filter(Value::is_object)
}

/// O erro como fica gravado na pergunta (o mesmo formato do `AppError`).
#[must_use]
pub fn failure_of(error: &Error) -> TurnFailure {
    let (domain, code) = match error.code() {
        DomainCode::Core(code) => ("core", serde_json::to_value(code)),
        DomainCode::Domain(code) => ("ai", serde_json::to_value(code)),
    };
    TurnFailure {
        domain: domain.to_owned(),
        code: code
            .ok()
            .and_then(|value| value.as_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "INTERNAL".to_owned()),
        params: error.params(),
        detail: error.detail(),
        retryable: error.retryable(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_da_reserva() {
        assert!(parse_json_text("```json\n{\"a\":1}\n```").is_some());
        assert!(parse_json_text(" {\"a\":1} ").is_some());
        assert!(parse_json_text("Aqui está: {\"a\":1}").is_none());
        assert!(parse_json_text("[1]").is_none());
    }

    #[test]
    fn erro_gravado_como_o_app_error() {
        let failure = failure_of(&Error::QuotaExceeded {
            model: "m".into(),
            free_tier: true,
        });
        assert_eq!(failure.domain, "ai");
        assert_eq!(failure.code, "QUOTA_EXCEEDED");
        assert_eq!(failure.params["model"], "m");
        let cancelled = failure_of(&Error::Cancelled);
        assert_eq!(
            (cancelled.domain.as_str(), cancelled.code.as_str()),
            ("core", "CANCELLED")
        );
    }
}
