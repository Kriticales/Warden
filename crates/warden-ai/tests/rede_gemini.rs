//! Teste contra a API real do Gemini (`cargo xtask test-network`; QUALITY §4.1; S-R5-4 §16 item
//! 11). Marcado `#[ignore = "rede"]`, com nome `rede_*`. A chave vem de `GEMINI_API_KEY` (o
//! `xtask` carrega o `.env` do repositório principal sem imprimir valores); sem ela, o teste se
//! declara pulado. Usa o modelo padrão resolvido pelo `models.list` e o pack fictício do spike.
//!
//! **O que falha e o que fica inconclusivo** (ADR-0074). O teste mede cada pedido e escreve o
//! tempo e os tokens no stderr, sem conteúdo nem chave. Quando a resposta não vem do modelo
//! padrão no tempo certo, ele separa duas causas com mais dois pedidos ao mesmo modelo: um
//! **mínimo** ("Responda só: ok") e **o mesmo pedido** que mais demorou, de novo:
//!
//! - o pedido mínimo também demora ou é recusado, ou o repetido agora cabe no tempo-limite: o
//!   Google está lento. O teste passa e escreve [`INCONCLUSIVE`], que o `testes-longos.yml`
//!   transforma em aviso na página da execução;
//! - o mínimo responde logo e o nosso volta a estourar: o pedido do Warden é que demora. Falha.
//!
//! Falham sempre: a troca de modelo ou o erro sem uma demora ou recusa medida que os explique, a
//! resposta que não vem pela `responder`, a fora do esquema e a sem consultas, venha ela do
//! modelo que vier.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr
)]

mod support;

use std::sync::Arc;
use std::time::Duration;

use secrecy::SecretString;
use serde_json::Value;
use support::ValeSombrio;
use support::measured::{Measured, Outcome, Round, measure};
use warden_ai::conversation::{AnswerVia, ConversationTurn, FallbackReason};
use warden_ai::engine::{Engine, Limits, NoObserver};
use warden_ai::providers::gemini::models::fetch_choices;
use warden_ai::providers::gemini::{GeminiClient, REQUEST_TIMEOUT};
use warden_ai::providers::{ChatRequest, Message, SearchMode, ToolChoice, http_config};
use warden_ai::schema::answer_schema;
use warden_ai::tools::{AiPermissions, ToolRegistry};
use warden_ai::{AiErrorCode, Error};
use warden_core::{CancellationToken, DomainCode, DomainError};
use warden_http::{HttpClient, HttpConfig, SystemTimer};

/// Começo da linha que diz que o Google não deixou o teste concluir. O
/// `testes-longos.yml` procura este texto: mudou aqui, mude lá.
const INCONCLUSIVE: &str = "rede_d04: INCONCLUSIVO";

/// Tempo da conversa inteira. Acima do que o laço permite no modelo forte (3 min somados mais um
/// pedido de até 2 min), com sobra para o mais leve terminar.
const CONVERSATION_DEADLINE: Duration = Duration::from_mins(8);

/// Até aqui o pedido mínimo conta como "o Google está atendendo bem". Sem fila ele leva poucos
/// segundos (S-R5-4 §14); com o Flash lento levou 78 s (21/12/2026).
const HEALTHY: Duration = Duration::from_secs(20);

/// Tempo do pedido repetido: maior que o do app, para ver quanto ele levaria.
const REPLAY_TIMEOUT: Duration = Duration::from_secs(300);

fn client(key: SecretString, timeout: Duration) -> GeminiClient {
    let mut config = http_config(HttpConfig::for_version("0.0.0"));
    config.read_timeout = config.read_timeout.max(timeout);
    GeminiClient::new(HttpClient::new(config).unwrap(), key)
        .unwrap()
        .with_timeout(timeout)
}

/// De quem é a demora.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Do Google, agora.
    Google(String),
    /// Do pedido que o Warden manda.
    Warden(String),
}

/// Compara o pedido mínimo com a repetição do pedido que demorou (`limit`: o tempo-limite do
/// app).
fn judge(minimal: &Round, replay: &Round, limit: Duration) -> Verdict {
    let numbers = format!("pedido mínimo: {minimal}; o mesmo pedido de novo: {replay}");
    if minimal.outcome != Outcome::Answered || minimal.took > HEALTHY {
        return Verdict::Google(format!(
            "até o pedido mínimo demora ou é recusado ({numbers})"
        ));
    }
    match replay.outcome {
        Outcome::Answered if replay.took <= limit => Verdict::Google(format!(
            "o mesmo pedido, repetido, coube no tempo-limite ({numbers})"
        )),
        Outcome::Refused => Verdict::Google(format!("a repetição foi recusada ({numbers})")),
        Outcome::Answered | Outcome::TimedOut | Outcome::Failed => Verdict::Warden(format!(
            "o Google responde logo a um pedido mínimo, mas não ao do Warden ({numbers})"
        )),
    }
}

/// Manda os dois pedidos de comparação e escreve os tempos.
async fn diagnose(key: SecretString, slow: &ChatRequest) -> Verdict {
    let cancel = CancellationToken::new();
    let minimal = ChatRequest {
        model: slow.model.clone(),
        messages: vec![Message::user("Responda só: ok")],
        tools: Vec::new(),
        choice: ToolChoice::Auto,
        response_schema: None,
    };
    let (minimal, _) = measure(&client(key.clone(), REQUEST_TIMEOUT), &minimal, &cancel).await;
    eprintln!("rede_d04: comparação, pedido mínimo | {minimal}");
    let (replay, _) = measure(&client(key, REPLAY_TIMEOUT), slow, &cancel).await;
    eprintln!("rede_d04: comparação, o mesmo pedido de novo | {replay}");
    judge(&minimal, &replay, REQUEST_TIMEOUT)
}

/// Se a demora medida explica a troca do laço por tempo: um pedido que estourou ou a soma do
/// modelo forte acima do limite da pergunta.
fn slowness_explains_switch(rounds: &[Round], strong: &str, waited: Duration) -> bool {
    rounds
        .iter()
        .any(|round| round.model == strong && round.outcome == Outcome::TimedOut)
        || waited >= Limits::default().strong_model_wait
}

/// A resposta tem de estar certa venha de que modelo vier: com consultas, pela `responder` e no
/// esquema.
fn assert_answer(turn: &ConversationTurn) {
    assert!(!turn.steps.is_empty(), "a IA não chamou nenhuma ferramenta");
    let answer = turn.answer.as_ref().unwrap();
    // As rodadas usam `ANY` (D-15b): o modelo não tem como responder em texto, então a resposta
    // vem pela `responder`. A reserva só vale no caminho que a ADR-0055 prevê para ela: o
    // limite de 8 rodadas ou o teto de tokens da conversa (`round_limit`).
    assert!(
        answer.via == AnswerVia::Respond || answer.round_limit,
        "a resposta não veio pela responder nem pelo limite de rodadas: {:?}",
        answer.via
    );
    // Válida no esquema: os campos obrigatórios com os tipos certos.
    let raw: Value = serde_json::from_str(&answer.raw).unwrap();
    let schema = answer_schema();
    for field in schema["required"].as_array().unwrap() {
        let field = field.as_str().unwrap();
        let kind = schema["properties"][field]["type"].as_str().unwrap();
        let ok = match kind {
            "string" => raw[field].is_string(),
            "array" => raw[field].is_array(),
            "boolean" => raw[field].is_boolean(),
            _ => true,
        };
        assert!(ok, "campo {field} fora do esquema: {raw}");
    }
}

#[tokio::test]
#[ignore = "rede"]
async fn rede_d04_conversa_completa_com_o_modelo_padrao() {
    let Some(key) = std::env::var("GEMINI_API_KEY")
        .ok()
        .filter(|key| !key.trim().is_empty())
    else {
        eprintln!("rede_d04: pulado (GEMINI_API_KEY ausente)");
        return;
    };
    let key = SecretString::from(key);
    let client = client(key.clone(), REQUEST_TIMEOUT);
    let choices = fetch_choices(&client).await.unwrap();
    let (model, mode) = choices.pick(SearchMode::Quick).expect("nenhum modelo");
    eprintln!("rede_d04: modelo {model} ({mode:?})");

    let registry = ToolRegistry::new();
    let source = ValeSombrio::default();
    let measured = Measured::new(&client, "rede_d04");
    let engine = Engine {
        provider: &measured,
        registry: &registry,
        source: &source,
        observer: &NoObserver,
        timer: Arc::new(SystemTimer::new()),
        cancel: CancellationToken::new(),
        limits: Limits::default(),
    };
    let mut conversation = support::conversation(AiPermissions::default());
    conversation.model = model.to_owned();
    conversation.fallback_model = choices.lighter.clone();
    let start = std::time::Instant::now();
    let result = tokio::time::timeout(
        CONVERSATION_DEADLINE,
        engine.ask(
            &mut conversation,
            "O pack travou no último teste (sessão s3). Por que travou e como resolvo?".into(),
        ),
    )
    .await;
    let waited = start.elapsed();
    let rounds = measured.rounds();
    let turn = &conversation.turns[0];
    eprintln!(
        "rede_d04: {:.1} s no total, {} pedidos, {} consultas, {} tokens, resposta por {:?}, troca {:?} ({:?})",
        waited.as_secs_f64(),
        rounds.len(),
        turn.steps.len(),
        conversation.usage.total(),
        turn.answer.as_ref().map(|answer| answer.via),
        turn.fallback_model,
        turn.fallback_reason
    );

    // Terminou: a resposta é conferida antes de qualquer conversa sobre tempo.
    match result {
        Ok(Ok(())) => {
            assert_answer(turn);
            if turn.fallback_reason != Some(FallbackReason::Timeout) {
                // O modelo padrão respondeu, ou a cota diária dele acabou (troca aceita, D-15b).
                if turn.fallback_reason == Some(FallbackReason::Quota) {
                    eprintln!(
                        "{INCONCLUSIVE}: a cota diária do {model} acabou; quem respondeu foi o mais leve"
                    );
                }
                return;
            }
            assert!(
                slowness_explains_switch(&rounds, model, waited),
                "o laço trocou de modelo por tempo sem demora que explique: {rounds:?}"
            );
        }
        Ok(Err(error)) => {
            let refused = matches!(
                error.code(),
                DomainCode::Domain(
                    AiErrorCode::Unavailable
                        | AiErrorCode::RateLimited
                        | AiErrorCode::QuotaExceeded
                )
            );
            let last = rounds.last().map(|round| round.outcome);
            if refused {
                assert_eq!(last, Some(Outcome::Refused), "{error}: {rounds:?}");
                eprintln!("{INCONCLUSIVE}: o Google não atendeu agora ({error})");
                return;
            }
            let timed_out =
                matches!(error, Error::Timeout { .. }) && last == Some(Outcome::TimedOut);
            assert!(timed_out, "{error}: {rounds:?}");
        }
        // Nem o mais leve terminou no prazo: a comparação diz de quem é a demora.
        Err(_) => {}
    }

    let request = measured.slowest().expect("nenhum pedido medido");
    match diagnose(key, &request).await {
        Verdict::Google(why) => {
            eprintln!(
                "{INCONCLUSIVE}: o {model} está lento no Google; no app, a resposta levou {:.0} s; {why}",
                waited.as_secs_f64()
            );
        }
        Verdict::Warden(why) => panic!("{why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warden_ai::conversation::TokenUsage;

    fn round(seconds: u64, outcome: Outcome) -> Round {
        Round {
            model: "gemini-3.8-flash".into(),
            took: Duration::from_secs(seconds),
            outcome,
            usage: TokenUsage::default(),
            calls: 0,
            failure: None,
        }
    }

    fn blames_google(minimal: &Round, replay: &Round) -> bool {
        matches!(judge(minimal, replay, REQUEST_TIMEOUT), Verdict::Google(_))
    }

    #[test]
    fn google_lento_e_inconclusivo() {
        // Medido em 21/12/2026: 78 s para "Responda só: ok".
        assert!(blames_google(
            &round(78, Outcome::Answered),
            &round(300, Outcome::TimedOut)
        ));
        assert!(blames_google(
            &round(1, Outcome::Refused),
            &round(300, Outcome::TimedOut)
        ));
        // A demora passou, ou a cota acabou na repetição.
        assert!(blames_google(
            &round(2, Outcome::Answered),
            &round(35, Outcome::Answered)
        ));
        assert!(blames_google(
            &round(2, Outcome::Answered),
            &round(1, Outcome::Refused)
        ));
    }

    #[test]
    fn pedido_do_warden_que_estoura_com_o_google_bem_e_falha() {
        for replay in [
            round(150, Outcome::Answered),
            round(300, Outcome::TimedOut),
            round(1, Outcome::Failed),
        ] {
            assert!(!blames_google(&round(2, Outcome::Answered), &replay));
        }
    }

    #[test]
    fn troca_por_tempo_precisa_de_demora_medida() {
        let strong = "gemini-3.8-flash";
        let quick = [round(3, Outcome::Answered)];
        assert!(!slowness_explains_switch(
            &quick,
            strong,
            Duration::from_secs(10)
        ));
        assert!(slowness_explains_switch(
            &quick,
            strong,
            Duration::from_secs(200)
        ));
        assert!(slowness_explains_switch(
            &[round(120, Outcome::TimedOut)],
            strong,
            Duration::from_secs(125)
        ));
    }
}
