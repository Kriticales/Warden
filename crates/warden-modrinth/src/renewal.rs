//! Renovação dos projetos vencidos do cache, sem prender quem pediu (ADR-0130).
//!
//! Guarda em memória o que os clones de um [`crate::ModrinthClient`] precisam dividir: os IDs
//! que já estão sendo renovados (e até quando vale esperar por eles), a última falha de rede e
//! os IDs que a API disse não existir.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::{Instant, timeout_at};

use crate::cache::is_fresh;

/// Depois de uma falha de rede, por quanto tempo os vencidos e a lista de Mods saem do cache sem
/// nova consulta.
const OFFLINE_TTL: Duration = Duration::from_mins(1);

/// Por quanto tempo um ID omitido pela API não é pedido de novo (o mesmo prazo da busca).
const OMITTED_TTL: Duration = Duration::from_mins(5);

/// Estado das renovações, dividido entre os clones do cliente.
#[derive(Debug, Default)]
pub(crate) struct Renewals {
    state: Mutex<State>,
    /// Avisa quem espera que uma renovação terminou.
    finished: watch::Sender<()>,
}

/// Os instantes `i64` são do relógio do cache (segundos Unix).
#[derive(Debug, Default)]
struct State {
    /// ID em renovação → até quando quem pediu espera por ele.
    pending: HashMap<String, Instant>,
    failed_at: Option<i64>,
    /// ID → quando a API o omitiu.
    omitted: HashMap<String, i64>,
}

impl Renewals {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Cada mudança é uma operação só: um pânico em outra tarefa não deixa meio estado.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reserva os IDs que ninguém está renovando. `None`: não há o que renovar agora (todos já
    /// reservados, ou a rede falhou há pouco).
    pub(crate) fn claim(
        self: &Arc<Self>,
        ids: &[String],
        now: i64,
        deadline: Instant,
    ) -> Option<Claim> {
        if self.failed_recently(now) {
            return None;
        }
        let mut state = self.lock();
        let ids: Vec<String> = ids
            .iter()
            .filter(|id| !state.pending.contains_key(*id))
            .cloned()
            .collect();
        if ids.is_empty() {
            return None;
        }
        state
            .pending
            .extend(ids.iter().map(|id| (id.clone(), deadline)));
        Some(Claim {
            renewals: Arc::clone(self),
            ids,
        })
    }

    /// Espera as renovações em curso desses IDs, no máximo até o prazo de cada uma.
    pub(crate) async fn wait(&self, ids: &[String]) {
        let mut finished = self.finished.subscribe();
        loop {
            let deadline = {
                let state = self.lock();
                ids.iter()
                    .filter_map(|id| state.pending.get(id))
                    .max()
                    .copied()
            };
            let Some(deadline) = deadline else {
                return;
            };
            if !matches!(timeout_at(deadline, finished.changed()).await, Ok(Ok(()))) {
                return;
            }
        }
    }

    /// A API respondeu: a rede voltou.
    pub(crate) fn answered(&self) {
        self.lock().failed_at = None;
    }

    /// Estes IDs a API não conhece.
    pub(crate) fn omit(&self, omitted: impl IntoIterator<Item = String>, now: i64) {
        let mut state = self.lock();
        state
            .omitted
            .retain(|_, omitted_at| is_fresh(*omitted_at, now, OMITTED_TTL));
        state
            .omitted
            .extend(omitted.into_iter().map(|id| (id, now)));
    }

    /// A rede falhou.
    pub(crate) fn failed(&self, now: i64) {
        self.lock().failed_at = Some(now);
    }

    /// Se a rede falhou há menos de um minuto, sem resposta da API depois disso.
    pub(crate) fn failed_recently(&self, now: i64) -> bool {
        self.lock()
            .failed_at
            .is_some_and(|failed_at| is_fresh(failed_at, now, OFFLINE_TTL))
    }

    /// Tira os IDs que a API omitiu há pouco.
    pub(crate) fn retain_known(&self, ids: &mut Vec<String>, now: i64) {
        let state = self.lock();
        ids.retain(|id| {
            !state
                .omitted
                .get(id)
                .is_some_and(|omitted_at| is_fresh(*omitted_at, now, OMITTED_TTL))
        });
    }
}

/// IDs reservados por uma renovação. Ao sair de cena (no fim, num erro ou se a tarefa for
/// derrubada), libera os IDs e avisa quem espera.
#[derive(Debug)]
pub(crate) struct Claim {
    renewals: Arc<Renewals>,
    ids: Vec<String>,
}

impl Claim {
    pub(crate) fn ids(&self) -> &[String] {
        &self.ids
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        {
            let mut state = self.renewals.lock();
            for id in &self.ids {
                state.pending.remove(id);
            }
        }
        self.renewals.finished.send_replace(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    #[tokio::test]
    async fn um_id_so_e_renovado_por_uma_tarefa_de_cada_vez() {
        let renewals = Arc::new(Renewals::default());
        let deadline = Instant::now() + Duration::from_mins(1);
        let first = renewals.claim(&ids(&["A", "B"]), 0, deadline).unwrap();
        assert!(renewals.claim(&ids(&["A"]), 0, deadline).is_none());
        let second = renewals.claim(&ids(&["B", "C"]), 0, deadline).unwrap();
        assert_eq!(second.ids(), ids(&["C"]));
        drop(first);
        // `A` ficou livre: esperar por ele volta na hora, e ele pode ser renovado de novo.
        renewals.wait(&ids(&["A"])).await;
        assert!(renewals.claim(&ids(&["A"]), 0, deadline).is_some());
    }

    #[tokio::test]
    async fn a_espera_acaba_no_prazo_ou_quando_a_renovacao_termina() {
        let renewals = Arc::new(Renewals::default());
        let expired = renewals.claim(&ids(&["A"]), 0, Instant::now()).unwrap();
        renewals.wait(&ids(&["A"])).await;
        drop(expired);

        let deadline = Instant::now() + Duration::from_hours(1);
        let claim = renewals.claim(&ids(&["A"]), 0, deadline).unwrap();
        let asked = ids(&["A"]);
        tokio::join!(renewals.wait(&asked), async move { drop(claim) });
    }

    #[test]
    fn falha_de_rede_vale_um_minuto_ou_ate_a_proxima_resposta() {
        let renewals = Arc::new(Renewals::default());
        let deadline = Instant::now();
        renewals.failed(100);
        assert!(renewals.claim(&ids(&["A"]), 159, deadline).is_none());
        assert!(renewals.claim(&ids(&["A"]), 160, deadline).is_some());
        renewals.failed(200);
        renewals.answered();
        assert!(renewals.claim(&ids(&["A"]), 201, deadline).is_some());
    }

    #[test]
    fn omitidos_voltam_a_ser_pedidos_depois_de_cinco_minutos() {
        let renewals = Renewals::default();
        renewals.omit(ids(&["A"]), 100);
        let known = |now| {
            let mut asked = ids(&["A", "B"]);
            renewals.retain_known(&mut asked, now);
            asked
        };
        assert_eq!(known(399), ids(&["B"]));
        assert_eq!(known(400), ids(&["A", "B"]));
    }
}
