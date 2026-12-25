//! Detector da regra "a rede nunca segura a trava do pack" (ADR-0078; ARCHITECTURE §15).
//!
//! Quem pega a trava de um pack registra isso com [`hold`]; quem vai esperar a rede (ou uma
//! pessoa) avisa antes, com [`waiting`]. Se é a mesma tarefa, a violação vai para o log, com o
//! código fixo [`LOCK_HELD_WHILE_WAITING`], para quem pediu com [`set_reporter`] e para a lista
//! de [`violations_of`]. O detector só observa: nunca muda o resultado de quem o chama nem entra
//! em pânico.
//!
//! Só funciona com `debug_assertions` (desenvolvimento e testes). Na versão final as funções não
//! fazem nada.
//!
//! O estado é global ao processo, exceção à QUALITY §11 registrada na ADR-0078: quem avisa (o
//! cliente HTTP, os clientes das lojas) não conhece o estado do app.
//!
//! O que ele não vê: uma tarefa filha tem outro dono, então quem cria tarefas que usam a rede
//! avisa **antes** do `spawn`; e o que roda em `spawn_blocking` ou fora da `warden-http`.

use std::panic::Location;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};

use tokio::task;

use crate::PackId;

/// Código da violação no log.
pub const LOCK_HELD_WHILE_WAITING: &str = "LOCK_HELD_WHILE_WAITING";

/// Como a trava do pack está na mão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Leitura.
    Read,
    /// Escrita.
    Write,
}

/// O que se espera com a trava na mão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// Algo de fora do computador: a rede, ou uma pessoa.
    Network,
    /// A mesma trava, que quem pede já tem: com uma escrita na fila, prende para sempre.
    Reentry,
}

/// Uma espera feita com a trava do pack na mão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// O pack preso.
    pub pack: PackId,
    /// Como a trava está na mão.
    pub access: Access,
    /// Onde a trava foi pega, no código.
    pub taken_at: &'static Location<'static>,
    /// O que se espera.
    pub wait: Wait,
    /// Servidor, nome da etapa ou lugar do código. Nunca URL, caminho do usuário nem segredo.
    pub what: String,
}

/// Registro de uma trava na mão. Ao ser largado, em qualquer tarefa, tira o registro.
#[derive(Debug)]
#[must_use = "o registro acaba quando este valor é largado"]
pub struct Hold {
    /// `None` na versão final.
    serial: Option<u64>,
}

/// Quem segura: a tarefa do Tokio ou, fora de tarefas (`block_on`, `#[tokio::test]`), a thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Task(task::Id),
    Thread(ThreadId),
}

impl Owner {
    fn current() -> Self {
        task::try_id().map_or_else(|| Self::Thread(thread::current().id()), Self::Task)
    }
}

#[derive(Debug)]
struct Held {
    serial: u64,
    owner: Owner,
    pack: PackId,
    access: Access,
    taken_at: &'static Location<'static>,
}

struct State {
    next_serial: u64,
    held: Vec<Held>,
    violations: Vec<Violation>,
    reporter: Option<fn(&Violation)>,
}

static STATE: Mutex<State> = Mutex::new(State {
    next_serial: 0,
    held: Vec::new(),
    violations: Vec::new(),
    reporter: None,
});

/// O estado. A guarda nunca atravessa `await`, o log nem o repórter.
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Registra que a tarefa atual está com a trava de `pack`, pega em `at`.
pub fn hold(pack: PackId, access: Access, at: &'static Location<'static>) -> Hold {
    if !cfg!(debug_assertions) {
        return Hold { serial: None };
    }
    let owner = Owner::current();
    let mut state = state();
    let serial = state.next_serial;
    state.next_serial += 1;
    state.held.push(Held {
        serial,
        owner,
        pack,
        access,
        taken_at: at,
    });
    Hold {
        serial: Some(serial),
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        // Pela série, e não pela tarefa atual: a guarda pode ser largada por outra tarefa.
        if let Some(serial) = self.serial {
            state().held.retain(|held| held.serial != serial);
        }
    }
}

/// Avisa que a tarefa atual vai esperar `what`. Chame antes do cache e antes de criar tarefas
/// filhas, para a violação aparecer mesmo quando a rede não chega a ser usada.
///
/// `what` é o servidor ou o nome da etapa: nunca URL, caminho nem segredo.
pub fn waiting(wait: Wait, what: &str) {
    if cfg!(debug_assertions) {
        report(wait, |_| true, || what.to_owned());
    }
}

/// Avisa que a tarefa atual vai pedir a trava de `pack` em `at`. Chame **antes** de esperar por
/// ela: se a trava já está na mão, depois pode não haver quem avise.
pub fn about_to_lock(pack: PackId, at: &'static Location<'static>) {
    if cfg!(debug_assertions) {
        report(Wait::Reentry, |held| held.pack == pack, || at.to_string());
    }
}

/// As violações do pack desde o começo do processo. Uma violação igual a outra aparece uma vez.
#[must_use]
pub fn violations_of(pack: PackId) -> Vec<Violation> {
    state()
        .violations
        .iter()
        .filter(|violation| violation.pack == pack)
        .cloned()
        .collect()
}

/// Troca quem é chamado a cada violação nova, na tarefa que a cometeu.
pub fn set_reporter(reporter: fn(&Violation)) {
    if cfg!(debug_assertions) {
        state().reporter = Some(reporter);
    }
}

/// Guarda e conta as violações das travas na mão da tarefa atual que passam em `applies`.
fn report(wait: Wait, applies: impl Fn(&Held) -> bool, what: impl FnOnce() -> String) {
    let owner = Owner::current();
    let (new, reporter) = {
        let mut state = state();
        let mut found = state
            .held
            .iter()
            .filter(|held| held.owner == owner && applies(held))
            .peekable();
        if found.peek().is_none() {
            return;
        }
        let what = what();
        let mut new: Vec<Violation> = found
            .map(|held| Violation {
                pack: held.pack,
                access: held.access,
                taken_at: held.taken_at,
                wait,
                what: what.clone(),
            })
            .collect();
        // As repetidas ficam de fora: a lista não cresce com o uso, nem o log se enche.
        new.retain(|violation| !state.violations.contains(violation));
        state.violations.extend(new.iter().cloned());
        (new, state.reporter)
    };
    for violation in &new {
        tracing::error!(
            code = LOCK_HELD_WHILE_WAITING,
            pack = %violation.pack,
            access = ?violation.access,
            taken_at = %violation.taken_at,
            wait = ?violation.wait,
            what = %violation.what,
            "espera com a trava do pack na mão"
        );
        if let Some(reporter) = reporter {
            reporter(violation);
        }
    }
}

// Os testes provam o que o detector acusa: só existe com `debug_assertions`.
#[cfg(all(test, debug_assertions))]
mod tests {
    use tokio::task::JoinSet;

    use super::*;

    const HERE: &Location<'static> = Location::caller();

    fn whats(pack: PackId) -> Vec<String> {
        violations_of(pack)
            .into_iter()
            .map(|violation| violation.what)
            .collect()
    }

    #[tokio::test]
    async fn acusa_a_rede_com_a_trava_de_leitura_ou_de_escrita() {
        for access in [Access::Read, Access::Write] {
            let pack = PackId::new();
            let _hold = hold(pack, access, HERE);
            waiting(Wait::Network, "api.exemplo.test");
            assert_eq!(
                violations_of(pack),
                [Violation {
                    pack,
                    access,
                    taken_at: HERE,
                    wait: Wait::Network,
                    what: "api.exemplo.test".to_owned(),
                }]
            );
        }
    }

    #[tokio::test]
    async fn nao_acusa_depois_de_soltar() {
        let pack = PackId::new();
        drop(hold(pack, Access::Read, HERE));
        waiting(Wait::Network, "api.exemplo.test");
        assert_eq!(violations_of(pack), []);
    }

    /// A trava é de quem a pegou: outra tarefa pode usar a rede. A tarefa roda na mesma thread
    /// (`#[tokio::test]` tem uma só), então a thread não serve para reconhecer o dono.
    #[tokio::test]
    async fn nao_acusa_outra_tarefa_na_mesma_thread() {
        let pack = PackId::new();
        let _hold = hold(pack, Access::Write, HERE);
        tokio::spawn(async { waiting(Wait::Network, "api.exemplo.test") })
            .await
            .unwrap();
        assert_eq!(violations_of(pack), []);
    }

    /// Quem baixa em paralelo avisa antes de criar as tarefas: dentro delas a trava do pai não
    /// aparece.
    #[tokio::test]
    async fn acusa_o_joinset_avisado_antes_do_spawn() {
        let pack = PackId::new();
        let _hold = hold(pack, Access::Read, HERE);
        let mut tasks = JoinSet::new();
        waiting(Wait::Network, "downloads");
        tasks.spawn(async { waiting(Wait::Network, "dentro da filha") });
        tasks.join_all().await;
        assert_eq!(whats(pack), ["downloads"]);
    }

    /// A guarda largada por outra tarefa sai do registro de quem a pegou, e só ela.
    #[tokio::test]
    async fn guarda_largada_em_outra_tarefa_sai_do_dono_guardado() {
        let (mine, other) = (PackId::new(), PackId::new());
        let moved = hold(mine, Access::Write, HERE);
        tokio::spawn(async move {
            let _hold = hold(other, Access::Read, HERE);
            drop(moved);
            waiting(Wait::Network, "na outra tarefa");
        })
        .await
        .unwrap();
        waiting(Wait::Network, "de volta");
        assert_eq!(whats(other), ["na outra tarefa"]);
        assert_eq!(whats(mine), Vec::<String>::new());
    }

    #[tokio::test]
    async fn acusa_pedir_a_mesma_trava_com_ela_na_mao() {
        let (pack, other) = (PackId::new(), PackId::new());
        about_to_lock(pack, HERE);
        let _hold = hold(pack, Access::Read, HERE);
        about_to_lock(other, HERE);
        assert_eq!(violations_of(pack), []);
        about_to_lock(pack, HERE);
        let found = violations_of(pack);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].wait, Wait::Reentry);
        assert_eq!(found[0].what, HERE.to_string());
        assert_eq!(violations_of(other), []);
    }

    /// Repetir a mesma violação não faz a lista crescer nem chama o repórter de novo; e o
    /// repórter pode consultar o detector sem travar.
    #[tokio::test]
    async fn violacao_repetida_conta_uma_vez() {
        static REPORTED: Mutex<Vec<(PackId, usize)>> = Mutex::new(Vec::new());
        set_reporter(|violation| {
            let known = violations_of(violation.pack).len();
            REPORTED.lock().unwrap().push((violation.pack, known));
        });
        let pack = PackId::new();
        let _hold = hold(pack, Access::Read, HERE);
        for what in ["um", "um", "dois", "um"] {
            waiting(Wait::Network, what);
        }
        assert_eq!(whats(pack), ["um", "dois"]);
        let mut reported = REPORTED.lock().unwrap().clone();
        reported.retain(|(reported, _)| *reported == pack);
        assert_eq!(reported, [(pack, 1), (pack, 2)]);
    }
}
