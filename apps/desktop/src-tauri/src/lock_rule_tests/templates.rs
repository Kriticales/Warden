//! Os três moldes de caso. Recebem o comando como um futuro, rodam-no numa tarefa própria e
//! repassam o pânico dela:
//!
//! - [`uses_network`] (A): com a rede de uma fase presa, o pack continua livre
//!   ([`waits_unlocked`]: o mesmo para a espera de uma pessoa);
//! - [`no_network`] (B): o comando termina com o portão todo preso e sem nenhum pedido;
//! - [`to_the_end`] (C): só para comando que grava. Vai até o fim com todas as respostas, porque
//!   o molde A para antes da gravação e não veria uma consulta feita com a trava retomada.
//!
//! Um portão por caso: os pedidos do comando anterior contariam para o seguinte.
//!
//! Os limites de tempo só evitam que um defeito prenda o teste: o caso certo nunca espera um
//! deles.

use std::fmt::{self, Debug, Display};
use std::future::Future;
use std::time::Duration;

use tokio::task::{JoinError, JoinHandle};
use tokio::time::timeout;
use warden_core::PackId;
use warden_core::lock_watch::violations_of;

use super::gate::NetGate;
use crate::locks::PackLocks;

/// Para o comando chegar à rede.
const REACH_LIMIT: Duration = Duration::from_secs(60);
/// Para cada trava pedida com a rede presa. Menor que o tempo-limite do HTTP (30 s): a trava não
/// sai sozinha durante a espera.
const LOCK_LIMIT: Duration = Duration::from_secs(10);
/// Para o comando sem rede terminar.
const NO_NETWORK_LIMIT: Duration = Duration::from_secs(30);
/// Para o comando que grava terminar.
const END_LIMIT: Duration = Duration::from_secs(60);

/// Por que o caso reprovou.
pub(crate) enum Failure {
    /// O comando não chegou ao pedido da fase: o caso está errado e não prova nada.
    NotReached(String),
    /// A trava do pack não saiu com a rede presa.
    LockHeld(String),
    /// O detector acusou espera com a trava na mão.
    Violation(String),
    /// O comando que não usa rede fez um pedido, sem a trava na mão.
    UsedNetwork(String),
    /// O comando não terminou.
    NotFinished(String),
}

impl Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotReached(why) => write!(f, "o comando não chegou à rede: {why}"),
            Self::LockHeld(why) => write!(f, "a trava do pack está presa: {why}"),
            Self::Violation(why) => write!(f, "espera com a trava do pack na mão: {why}"),
            Self::UsedNetwork(why) => write!(f, "o comando usou a rede: {why}"),
            Self::NotFinished(why) => write!(f, "o comando não terminou: {why}"),
        }
    }
}

/// O texto inteiro: é o que o `unwrap` do teste mostra.
impl Debug for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(self, f)
    }
}

/// Molde A: espera o pedido desta rota ficar preso e exige uma escrita e, depois, uma leitura
/// nova do pack. Um caso por fase de rede; as fases anteriores são respondidas pelo portão.
pub(crate) async fn uses_network<T: Debug + Send + 'static>(
    locks: &PackLocks,
    gate: &NetGate,
    pack: PackId,
    (method, path): (&str, &str),
    command: impl Future<Output = T> + Send + 'static,
) -> Result<(), Failure> {
    let wait = (format!("{method} {path}"), gate.reached(method, path));
    // Na pilha, o comando ocuparia espaço nos dois futuros.
    Box::pin(waits_unlocked(locks, gate, pack, wait, command)).await
}

/// Molde A para outra espera, como a de uma pessoa: `reached` termina quando o comando chega a
/// ela, e `what` a descreve.
pub(crate) async fn waits_unlocked<T: Debug + Send + 'static>(
    locks: &PackLocks,
    gate: &NetGate,
    pack: PackId,
    (what, reached): (String, impl Future<Output = ()>),
    command: impl Future<Output = T> + Send + 'static,
) -> Result<(), Failure> {
    let reached = timeout(REACH_LIMIT, reached);
    let not_reached = |why: String| {
        let summary = gate.summary();
        Failure::NotReached(format!("esperava {what}; {why}; {summary}"))
    };
    let running = match run_until(command, reached).await {
        Ok(output) => return Err(not_reached(format!("terminou antes com {output:?}"))),
        Err((Err(_), running)) => {
            stop(running).await;
            return Err(not_reached(format!("{} s", REACH_LIMIT.as_secs())));
        }
        Err((Ok(()), running)) => running,
    };

    let freed = pack_is_free(locks, pack).await;
    let output = stop(running).await;
    if let Err(access) = freed {
        return Err(Failure::LockHeld(format!(
            "a {access} não entrou em {} s com o comando esperando {what}; {}",
            LOCK_LIMIT.as_secs(),
            accused(pack)
        )));
    }
    if let Some(output) = output {
        // A trava pode ter saído porque o comando acabou, e não porque ele a soltou antes.
        return Err(not_reached(format!(
            "não esperou a resposta: terminou com {output:?}"
        )));
    }
    no_violations(pack)
}

/// Molde A para uma espera que não é um pedido ao portão (uma pessoa, o servidor aberto): `waiting`
/// termina quando o comando está nela, e ela não pode acabar sozinha.
pub(crate) async fn waits_without_lock<T: Debug + Send + 'static>(
    locks: &PackLocks,
    pack: PackId,
    what: &str,
    waiting: impl Future<Output = ()>,
    command: impl Future<Output = T> + Send + 'static,
) -> Result<(), Failure> {
    let running = match run_until(command, timeout(REACH_LIMIT, waiting)).await {
        Ok(output) => {
            return Err(Failure::NotReached(format!(
                "esperava {what}; terminou antes com {output:?}"
            )));
        }
        Err((Err(_), running)) => {
            stop(running).await;
            return Err(Failure::NotReached(format!(
                "esperava {what}; {} s",
                REACH_LIMIT.as_secs()
            )));
        }
        Err((Ok(()), running)) => running,
    };
    let freed = pack_is_free(locks, pack).await;
    let output = stop(running).await;
    if let Err(access) = freed {
        return Err(Failure::LockHeld(format!(
            "a {access} não entrou em {} s durante {what}; {}",
            LOCK_LIMIT.as_secs(),
            accused(pack)
        )));
    }
    if let Some(output) = output {
        return Err(Failure::NotReached(format!(
            "{what} acabou sozinha: terminou com {output:?}"
        )));
    }
    no_violations(pack)
}

/// Molde B: devolve o resultado do comando, para o caso conferir que ele fez o seu trabalho.
pub(crate) async fn no_network<T: Send + 'static>(
    gate: &NetGate,
    pack: PackId,
    command: impl Future<Output = T> + Send + 'static,
) -> Result<T, Failure> {
    // O pedido ficaria preso até o tempo-limite: o primeiro já reprova.
    let requested = timeout(NO_NETWORK_LIMIT, gate.any_request());
    let output = match run_until(command, requested).await {
        Ok(output) => Some(output),
        Err((_, running)) => stop(running).await,
    };
    no_violations(pack)?;
    if !gate.requests().is_empty() {
        return Err(Failure::UsedNetwork(gate.summary()));
    }
    output.ok_or_else(|| Failure::NotFinished(format!("{} s", NO_NETWORK_LIMIT.as_secs())))
}

/// Molde C: o comando que grava, até o fim. O caso registra antes as respostas de todas as
/// fases e confere o resultado e o disco.
pub(crate) async fn to_the_end<T: Send + 'static>(
    gate: &NetGate,
    pack: PackId,
    command: impl Future<Output = T> + Send + 'static,
) -> Result<T, Failure> {
    let output = match run_until(command, tokio::time::sleep(END_LIMIT)).await {
        Ok(output) => Some(output),
        Err(((), running)) => stop(running).await,
    };
    no_violations(pack)?;
    output.ok_or_else(|| {
        Failure::NotFinished(format!("{} s; {}", END_LIMIT.as_secs(), gate.summary()))
    })
}

/// Roda o comando numa tarefa até ele terminar (`Ok`) ou até o sinal, que vem com a tarefa ainda
/// correndo.
async fn run_until<T: Send + 'static, S>(
    command: impl Future<Output = T> + Send + 'static,
    signal: impl Future<Output = S>,
) -> Result<T, (S, JoinHandle<T>)> {
    let mut running = tokio::spawn(command);
    tokio::select! {
        biased;
        signal = signal => Err((signal, running)),
        ended = &mut running => Ok(finished(ended).expect("ninguém cancelou o comando")),
    }
}

/// Aborta o comando e espera a tarefa acabar. `Some`: ele já tinha terminado.
async fn stop<T>(running: JoinHandle<T>) -> Option<T> {
    running.abort();
    finished(running.await)
}

/// O resultado da tarefa (`None`: abortada), repassando o pânico dela.
fn finished<T>(ended: Result<T, JoinError>) -> Option<T> {
    match ended {
        Ok(output) => Some(output),
        Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
        Err(_) => None,
    }
}

/// Uma escrita e, depois, uma leitura nova entram no pack. Senão, o nome da que ficou presa.
async fn pack_is_free(locks: &PackLocks, pack: PackId) -> Result<(), &'static str> {
    drop(
        timeout(LOCK_LIMIT, locks.write(pack))
            .await
            .map_err(|_| "escrita")?,
    );
    drop(
        timeout(LOCK_LIMIT, locks.read(pack))
            .await
            .map_err(|_| "leitura")?,
    );
    Ok(())
}

fn no_violations(pack: PackId) -> Result<(), Failure> {
    if violations_of(pack).is_empty() {
        return Ok(());
    }
    Err(Failure::Violation(accused(pack)))
}

/// O que o detector acusou no pack, em texto.
fn accused(pack: PackId) -> String {
    let list: Vec<String> = violations_of(pack)
        .iter()
        .map(|violation| {
            format!(
                "{:?} de {} com {:?} pega em {}",
                violation.wait, violation.what, violation.access, violation.taken_at
            )
        })
        .collect();
    format!("detector: [{}]", list.join("; "))
}

mod tests {
    use std::sync::Arc;

    use tempfile::TempDir;
    use warden_core::CancellationToken;
    use warden_project::transaction::PackTransaction;

    use super::super::gate::Answer;
    use super::super::support::{case_state, pack_with_mods, packwiz};
    use super::*;
    use crate::commands::inventory::pack_root;
    use crate::locks::tests::break_the_rule_on_purpose;
    use crate::state::AppState;

    const VERSIONS: (&str, &str) = ("GET", "/v2/versions");

    async fn setup() -> (TempDir, NetGate, Arc<AppState>, PackId) {
        let dir = tempfile::tempdir().unwrap();
        let gate = NetGate::start().await;
        let state = case_state(dir.path(), &gate);
        let pack = pack_with_mods(&state, dir.path(), 1);
        (dir, gate, Arc::new(state), pack)
    }

    /// O pedido de versões ao Modrinth. Falha se a resposta não vier.
    async fn ask(state: &AppState) -> usize {
        let ids = ["VERS0000".to_owned()];
        state.modrinth.versions(&ids, None).await.unwrap().len()
    }

    /// O comando com o defeito: consulta com a trava de leitura na mão.
    async fn ask_holding(state: Arc<AppState>, pack: PackId) -> usize {
        break_the_rule_on_purpose(pack);
        let _lock = state.locks.read(pack).await;
        ask(&state).await
    }

    /// O comando certo: lê, solta e consulta.
    async fn ask_after_reading(state: Arc<AppState>, pack: PackId) -> usize {
        drop(state.locks.read(pack).await);
        ask(&state).await
    }

    #[tokio::test]
    async fn molde_a_separa_quem_solta_de_quem_segura_a_trava() {
        let (_dir, gate, state, pack) = setup().await;
        let command = ask_after_reading(Arc::clone(&state), pack);
        uses_network(&state.locks, &gate, pack, VERSIONS, command)
            .await
            .unwrap();

        let (_dir, gate, state, pack) = setup().await;
        let command = ask_holding(Arc::clone(&state), pack);
        let failure = uses_network(&state.locks, &gate, pack, VERSIONS, command)
            .await
            .unwrap_err();
        assert!(matches!(failure, Failure::LockHeld(_)), "{failure}");
        assert!(failure.to_string().contains("modrinth.versions"));
    }

    /// Outro pedido preso não vale, nem comando que termina antes: o caso não provaria nada.
    #[tokio::test]
    async fn molde_a_exige_o_pedido_da_fase() {
        let (_dir, gate, state, pack) = setup().await;
        gate.answer("GET", "/v2/versions", Answer::json(&serde_json::json!([])));
        let command = ask_after_reading(Arc::clone(&state), pack);
        let failure = uses_network(&state.locks, &gate, pack, ("GET", "/v2/projects"), command)
            .await
            .unwrap_err();
        assert!(matches!(failure, Failure::NotReached(_)), "{failure}");
        let text = failure.to_string();
        assert!(text.contains("terminou antes com 0"), "{text}");
        assert!(text.contains("pedidos: [GET /v2/versions]"), "{text}");
    }

    #[tokio::test]
    async fn molde_b_reprova_qualquer_pedido() {
        let (_dir, gate, state, pack) = setup().await;
        let read = {
            let state = Arc::clone(&state);
            async move {
                let _lock = state.locks.read(pack).await;
                7
            }
        };
        assert_eq!(no_network(&gate, pack, read).await.unwrap(), 7);

        let command = ask_after_reading(Arc::clone(&state), pack);
        let failure = no_network(&gate, pack, command).await.unwrap_err();
        assert!(matches!(failure, Failure::UsedNetwork(_)), "{failure}");

        let (_dir, gate, state, pack) = setup().await;
        let command = ask_holding(Arc::clone(&state), pack);
        let failure = no_network(&gate, pack, command).await.unwrap_err();
        assert!(matches!(failure, Failure::Violation(_)), "{failure}");
    }

    /// Com a resposta pronta o comando termina e grava; a consulta com a escrita na mão reprova
    /// mesmo assim.
    #[tokio::test]
    async fn molde_c_vai_ate_o_disco_e_ve_a_consulta_com_a_escrita() {
        let (_dir, gate, state, pack) = setup().await;
        gate.answer("GET", "/v2/versions", Answer::json(&serde_json::json!([])));
        let root = pack_root(&state, pack).unwrap();
        let write = |ask_again: bool| {
            let state = Arc::clone(&state);
            let root = root.clone();
            async move {
                ask(&state).await;
                let _lock = state.locks.write(pack).await;
                if ask_again {
                    break_the_rule_on_purpose(pack);
                    ask(&state).await;
                }
                let mut tx = PackTransaction::new(root);
                tx.write("config/jogo.toml", b"x = 1\n".to_vec()).unwrap();
                tx.commit(&packwiz(&state), &CancellationToken::new())
                    .await
                    .unwrap();
            }
        };
        to_the_end(&gate, pack, write(false)).await.unwrap();
        assert_eq!(
            std::fs::read(root.join("config/jogo.toml")).unwrap(),
            b"x = 1\n"
        );
        let failure = to_the_end(&gate, pack, write(true)).await.unwrap_err();
        assert!(matches!(failure, Failure::Violation(_)), "{failure}");
    }

    #[tokio::test]
    #[should_panic(expected = "pânico do comando")]
    async fn o_panico_do_comando_chega_ao_teste() {
        let gate = NetGate::start().await;
        let _ = no_network(&gate, PackId::new(), async { panic!("pânico do comando") }).await;
    }
}
