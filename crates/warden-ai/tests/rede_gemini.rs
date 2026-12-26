//! Teste contra a API real do Gemini (`cargo xtask test-network`; QUALITY §4.1; S-R5-4 §16 item
//! 11). Marcado `#[ignore = "rede"]`, com nome `rede_*`. A chave vem de `GEMINI_API_KEY` (o
//! `xtask` carrega o `.env` do repositório principal sem imprimir valores); sem ela, o teste se
//! declara pulado. Usa o modelo padrão resolvido pelo `models.list` e o pack fictício do spike.
//!
//! **O que falha e o que fica inconclusivo** (ADR-0074). O teste mede cada pedido e escreve o
//! tempo e os tokens no stderr, sem conteúdo nem chave. Quando a resposta não vem do modelo
//! padrão no tempo certo, ele procura a causa em dois passos.
//!
//! Primeiro, nas medidas que já tem ([`judge_rounds`]): se nenhum pedido estourou e as rodadas
//! rápidas somadas já dão o limite da pergunta, ou se nada demorou nem foi recusado, o tempo foi
//! gasto pelo nosso laço. Falha.
//!
//! Se houve pedido lento, manda mais dois ao mesmo modelo ([`judge`]): um **mínimo** ("Responda
//! só: ok") e **o mesmo pedido** que mais demorou, de novo:
//!
//! - o mínimo também demora ou é recusado, ou a demora do nosso passou (ver [`recovered`]): o
//!   Google estava lento. O teste passa e escreve [`INCONCLUSIVE`], que o `testes-longos.yml`
//!   transforma em aviso na página da execução;
//! - o mínimo responde logo e o nosso continua lento: o pedido do Warden é que demora. Falha.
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
/// segundos (S-R5-4 §14); com o Flash lento levou 78 s (21/12/2026). Um pedido da conversa que
/// passa disto conta como lento.
const HEALTHY: Duration = Duration::from_secs(20);

/// Tempo do pedido repetido: maior que o do app, para ver quanto ele levaria.
const REPLAY_TIMEOUT: Duration = Duration::from_secs(300);

/// A maior espera que o laço soma ao tempo gasto antes de desistir do modelo forte: a da quinta
/// falha seguida, calculada antes de olhar o limite de tentativas. É o `backoff_wait` de
/// `src/engine.rs` com [`Limits::transient_retries`] + 1 (2^5 s): mudou lá, mude aqui.
const LONGEST_BACKOFF: Duration = Duration::from_secs(32);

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

/// O que as medidas da conversa já dizem, sem pedir mais nada (`wait`: quanto uma pergunta espera
/// pelo modelo forte). `None`: houve pedido lento, e só a comparação diz de quem é a demora.
fn judge_rounds(rounds: &[Round], wait: Duration) -> Option<Verdict> {
    if rounds
        .iter()
        .any(|round| round.outcome == Outcome::TimedOut)
    {
        return None;
    }
    let quick_time = |model: &str| -> Duration {
        rounds
            .iter()
            .filter(|round| round.model == model && round.outcome != Outcome::Refused)
            .map(|round| round.took)
            .filter(|took| *took <= HEALTHY)
            .sum()
    };
    if rounds.iter().any(|round| quick_time(&round.model) >= wait) {
        return Some(Verdict::Warden(format!(
            "as rodadas rápidas, sozinhas, já somam o limite da pergunta: {rounds:?}"
        )));
    }
    if rounds.iter().any(|round| round.took > HEALTHY) {
        return None;
    }
    Some(
        if rounds.iter().any(|round| round.outcome == Outcome::Refused) {
            Verdict::Google("o tempo foi embora em recusas e nas esperas entre elas".into())
        } else {
            Verdict::Warden(format!(
                "nenhum pedido demorou nem foi recusado; o tempo é do laço: {rounds:?}"
            ))
        },
    )
}

/// Se a demora do pedido `original` passou na repetição (`limit`: o tempo-limite do app).
///
/// - O original estourou o tempo-limite ou foi recusado: não se sabe quanto a resposta levaria,
///   então basta a repetição caber no limite.
/// - O original respondeu: a repetição tem de levar **no máximo metade** do tempo original. Só chega aqui
///   um pedido de mais de [`HEALTHY`] (20 s), cuja metade passa de 10 s, e com o Google bem o
///   Flash nunca passou de 8,8 s (S-R5-4, 17 respostas): se a fila era do Google e acabou, a
///   repetição fica abaixo da metade. Já um pedido lento por culpa nossa teria de variar mais de
///   duas vezes para escapar; os quatro da conversa medida em 21/12/2026 variaram 1,4 vez (25,2
///   a 35,0 s).
fn recovered(original: &Round, replay: &Round, limit: Duration) -> bool {
    if original.outcome == Outcome::Answered {
        replay.took * 2 <= original.took
    } else {
        replay.took <= limit
    }
}

/// Compara o pedido mínimo e a repetição do pedido que demorou com o tempo original dele.
fn judge(original: &Round, minimal: &Round, replay: &Round, limit: Duration) -> Verdict {
    let numbers = format!(
        "pedido mínimo: {minimal}; o pedido que demorou: {original}; ele de novo: {replay}"
    );
    if minimal.outcome != Outcome::Answered || minimal.took > HEALTHY {
        return Verdict::Google(format!(
            "até o pedido mínimo demora ou é recusado ({numbers})"
        ));
    }
    match replay.outcome {
        Outcome::Answered if recovered(original, replay, limit) => Verdict::Google(format!(
            "a demora passou quando o mesmo pedido foi repetido ({numbers})"
        )),
        Outcome::Refused => Verdict::Google(format!("a repetição foi recusada ({numbers})")),
        Outcome::Answered | Outcome::TimedOut | Outcome::Failed => Verdict::Warden(format!(
            "o Google responde logo a um pedido mínimo, mas não ao do Warden ({numbers})"
        )),
    }
}

/// Manda os dois pedidos de comparação e escreve os tempos.
async fn diagnose(key: SecretString, original: &Round, slow: &ChatRequest) -> Verdict {
    let cancel = CancellationToken::new();
    let minimal = ChatRequest {
        model: slow.model.clone(),
        messages: vec![Message::user("Responda só: ok")],
        reasoning_from: 0,
        tools: Vec::new(),
        choice: ToolChoice::Auto,
        response_schema: None,
    };
    let (minimal, _) = measure(&client(key.clone(), REQUEST_TIMEOUT), &minimal, &cancel).await;
    eprintln!("rede_d04: comparação, pedido mínimo | {minimal}");
    let (replay, _) = measure(&client(key, REPLAY_TIMEOUT), slow, &cancel).await;
    eprintln!("rede_d04: comparação, o mesmo pedido de novo | {replay}");
    judge(original, &minimal, &replay, REQUEST_TIMEOUT)
}

/// Se a demora medida explica a troca do laço por tempo: um pedido do modelo forte que estourou,
/// a pergunta acima do limite ou uma queda de conexão perto dele. Na queda, o laço troca na hora
/// se a próxima tentativa só sairia depois do limite (ADR-0090), por isso até
/// [`LONGEST_BACKOFF`] antes dele.
fn slowness_explains_switch(rounds: &[Round], strong: &str, waited: Duration) -> bool {
    let limit = Limits::default().strong_model_wait;
    let mut strong_rounds = rounds.iter().filter(|round| round.model == strong);
    let gave_up_refused = strong_rounds
        .clone()
        .next_back()
        .is_some_and(|round| round.outcome == Outcome::Refused);
    strong_rounds.any(|round| round.outcome == Outcome::TimedOut)
        || waited >= limit
        || (gave_up_refused && waited + LONGEST_BACKOFF >= limit)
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
                // O modelo padrão respondeu, ou o Google não o atendeu: cota diária (D-15b),
                // sobrecarga ou limite por minuto (ADR-0090). A troca é aceita.
                if let Some(reason) = turn.fallback_reason {
                    eprintln!(
                        "{INCONCLUSIVE}: o Google não atendeu o {model} ({reason:?}); quem respondeu foi o mais leve"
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

    let (original, request) = measured.slowest().expect("nenhum pedido medido");
    let verdict = match judge_rounds(&rounds, Limits::default().strong_model_wait) {
        Some(verdict) => verdict,
        None => diagnose(key, &original, &request).await,
    };
    match verdict {
        Verdict::Google(why) => {
            eprintln!(
                "{INCONCLUSIVE}: o Google não atendeu o {model} a tempo; no app, a resposta levou {:.0} s; {why}",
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

    /// O Google responde logo ao pedido mínimo.
    fn healthy() -> Round {
        round(2, Outcome::Answered)
    }

    fn blames_google(original: &Round, minimal: &Round, replay: &Round) -> bool {
        matches!(
            judge(original, minimal, replay, REQUEST_TIMEOUT),
            Verdict::Google(_)
        )
    }

    #[test]
    fn google_lento_e_inconclusivo() {
        for original in [
            round(120, Outcome::TimedOut),
            // Sem estouro: a troca foi pela soma das rodadas.
            round(70, Outcome::Answered),
        ] {
            // Medido em 21/12/2026: 78 s para "Responda só: ok".
            for minimal in [round(78, Outcome::Answered), round(1, Outcome::Refused)] {
                let replay = round(300, Outcome::TimedOut);
                assert!(blames_google(&original, &minimal, &replay));
            }
            // A demora passou, ou a cota acabou na repetição.
            for replay in [round(35, Outcome::Answered), round(1, Outcome::Refused)] {
                assert!(blames_google(&original, &healthy(), &replay));
            }
        }
    }

    #[test]
    fn pedido_que_estoura_com_o_google_bem_e_defeito_do_warden() {
        let original = round(120, Outcome::TimedOut);
        for replay in [
            round(150, Outcome::Answered),
            round(300, Outcome::TimedOut),
            round(1, Outcome::Failed),
        ] {
            assert!(!blames_google(&original, &healthy(), &replay));
        }
    }

    #[test]
    fn sem_estouro_a_repeticao_e_comparada_com_o_tempo_original() {
        let original = round(70, Outcome::Answered);
        // Continua lento: cabe nos 120 s, mas o Google está rápido, então a demora é nossa.
        for seconds in [36, 60, 70, 90] {
            let replay = round(seconds, Outcome::Answered);
            assert!(!blames_google(&original, &healthy(), &replay), "{seconds}");
        }
        for seconds in [3, 9, 35] {
            let replay = round(seconds, Outcome::Answered);
            assert!(blames_google(&original, &healthy(), &replay), "{seconds}");
        }
        // Uma recusa demorada não diz quanto a resposta levaria: não há tempo a comparar.
        assert!(blames_google(
            &round(60, Outcome::Refused),
            &healthy(),
            &round(40, Outcome::Answered)
        ));
        // O menor pedido que conta como lento, repetido no pior tempo do Google bem (8,8 s).
        let slow = round(HEALTHY.as_secs() + 1, Outcome::Answered);
        assert!(blames_google(
            &slow,
            &healthy(),
            &round(9, Outcome::Answered)
        ));
    }

    #[test]
    fn muitas_rodadas_rapidas_sao_do_laco_e_nao_do_google() {
        let wait = Limits::default().strong_model_wait;
        let warden =
            |rounds: &[Round]| matches!(judge_rounds(rounds, wait), Some(Verdict::Warden(_)));
        let mut rounds = vec![round(9, Outcome::Answered); 20];
        assert!(warden(&rounds));
        // Nem uma rodada lenta ou recusada no meio desculpa as outras.
        rounds.push(round(25, Outcome::Answered));
        rounds.push(round(1, Outcome::Refused));
        assert!(warden(&rounds));
        // Poucas e rápidas, sem recusa: o tempo passou fora dos pedidos.
        assert!(warden(&[round(3, Outcome::Answered)]));
        assert!(warden(&[]));
    }

    #[test]
    fn pedido_lento_vai_para_a_comparacao_e_recusa_e_do_google() {
        let wait = Limits::default().strong_model_wait;
        let slow = vec![round(70, Outcome::Answered); 3];
        assert_eq!(judge_rounds(&slow, wait), None);
        let timed_out = [round(3, Outcome::Answered), round(120, Outcome::TimedOut)];
        assert_eq!(judge_rounds(&timed_out, wait), None);
        // O mais leve, depois da troca, não soma com o forte.
        let mut switched = vec![round(18, Outcome::Answered); 8];
        switched.push(round(50, Outcome::Answered));
        switched.extend((0..3).map(|_| Round {
            model: "gemini-flash-lite".into(),
            ..round(15, Outcome::Answered)
        }));
        assert_eq!(judge_rounds(&switched, wait), None);
        let refused = [round(3, Outcome::Answered), round(1, Outcome::Refused)];
        assert!(matches!(
            judge_rounds(&refused, wait),
            Some(Verdict::Google(_))
        ));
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

    /// Achado acab-24: na queda de conexão, o laço soma a espera da próxima tentativa e troca
    /// sem esperar, então a pergunta pode terminar antes dos 3 minutos.
    #[test]
    fn queda_de_conexao_explica_a_troca_um_pouco_antes_do_limite() {
        let strong = "gemini-3.8-flash";
        let explains = |rounds: &[Round], seconds: u64| {
            slowness_explains_switch(rounds, strong, Duration::from_secs(seconds))
        };
        let lighter = |outcome: Outcome| Round {
            model: "gemini-flash-lite".into(),
            ..round(5, outcome)
        };
        let refused = [
            round(3, Outcome::Answered),
            round(25, Outcome::Refused),
            lighter(Outcome::Answered),
        ];
        assert!(explains(&refused, 150));
        assert!(explains(&refused, 148));
        // Cedo demais: nem a maior espera chegaria ao limite.
        assert!(!explains(&refused, 147));
        assert!(!explains(&refused, 100));
        // Sem recusa do modelo forte logo antes da troca, a margem não vale.
        assert!(!explains(&[round(70, Outcome::Answered)], 170));
        let recovered = [round(25, Outcome::Refused), round(3, Outcome::Answered)];
        assert!(!explains(&recovered, 170));
        let only_lighter = [round(3, Outcome::Answered), lighter(Outcome::Refused)];
        assert!(!explains(&only_lighter, 170));
    }
}
