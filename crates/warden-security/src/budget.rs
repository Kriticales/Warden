//! Quanto a leitura de um jar pode custar, e o cancelamento.
//!
//! Tudo o que a leitura faz passa por aqui antes, dê certo ou não: assim o tempo de um jar tem
//! teto mesmo quando ele foi feito para travar quem o lê. A memória também: os jars que ocupam muita
//! esperam a vez ([`Turn`]).

use std::sync::{Mutex, MutexGuard, PoisonError};

use warden_core::CancellationToken;

use crate::model::IssueKind;
use crate::scan::ScanLimits;

/// De quanto em quanto trabalho o cancelamento é conferido.
const CHECK_EVERY: u64 = 1024 * 1024;

/// Um jar que ocupa mais do que isto na memória espera a vez: vários ao mesmo tempo derrubariam o
/// app.
const HEAVY: usize = 64 * 1024 * 1024;

/// A vez de ocupar muita memória, comum às leituras que rodam ao mesmo tempo. Quem a pega fica com
/// ela até o fim do jar.
pub(crate) struct Turn<'a> {
    heavy: &'a Mutex<()>,
    held: Option<MutexGuard<'a, ()>>,
}

impl<'a> Turn<'a> {
    pub(crate) fn new(heavy: &'a Mutex<()>) -> Self {
        Self { heavy, held: None }
    }

    /// Espera a vez, se o jar passou a ocupar muito.
    pub(crate) fn wait_if_heavy(&mut self, bytes: usize) {
        if bytes > HEAVY && self.held.is_none() {
            self.held = Some(self.heavy.lock().unwrap_or_else(PoisonError::into_inner));
        }
    }
}

/// Por que a leitura do jar para de vez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// Um limite foi atingido; ainda não está no relatório.
    Limit(IssueKind),
    /// O limite já está no relatório.
    Reported,
    Cancelled,
}

pub(crate) struct Budget<'a> {
    unpacked: u64,
    entries: usize,
    work: u64,
    /// Trabalho feito desde a última olhada no cancelamento.
    unchecked: u64,
    cancel: &'a CancellationToken,
    /// Bytes na memória agora: o que foi descompactado e o que se sabe de cada arquivo.
    held: usize,
    turn: Turn<'a>,
}

impl<'a> Budget<'a> {
    /// O orçamento de um jar de `size` bytes.
    pub(crate) fn new(
        limits: &ScanLimits,
        size: usize,
        cancel: &'a CancellationToken,
        turn: Turn<'a>,
    ) -> Self {
        Self {
            unpacked: limits.max_unpacked_bytes,
            entries: limits.max_entries,
            work: limits.work_for(size),
            // A primeira despesa já confere.
            unchecked: CHECK_EVERY,
            cancel,
            held: 0,
            turn,
        }
    }

    /// Gasta trabalho: mais ou menos um por byte olhado.
    pub(crate) fn work(&mut self, amount: usize) -> Result<(), Stop> {
        let amount = u64::try_from(amount).unwrap_or(u64::MAX);
        self.unchecked = self.unchecked.saturating_add(amount);
        if self.unchecked >= CHECK_EVERY {
            self.unchecked = 0;
            if self.cancel.is_cancelled() {
                return Err(Stop::Cancelled);
            }
        }
        self.work = self
            .work
            .checked_sub(amount)
            .ok_or(Stop::Limit(IssueKind::WorkLimit))?;
        Ok(())
    }

    /// Uma classe ou um jar embutido a mais.
    pub(crate) fn entry(&mut self) -> Result<(), Stop> {
        self.entries = self
            .entries
            .checked_sub(1)
            .ok_or(Stop::Limit(IssueKind::EntryLimit))?;
        Ok(())
    }

    /// Quantos dos `wanted` bytes ainda podem ser descompactados. Já desconta.
    pub(crate) fn unpack(&mut self, wanted: usize) -> usize {
        let allowed = usize::try_from(self.unpacked).map_or(wanted, |left| left.min(wanted));
        self.unpacked -= u64::try_from(allowed).unwrap_or(self.unpacked);
        self.hold(allowed);
        allowed
    }

    /// Mais `bytes` ficam na memória.
    pub(crate) fn hold(&mut self, bytes: usize) {
        self.held += bytes;
        self.turn.wait_if_heavy(self.held);
    }

    pub(crate) fn held(&self) -> usize {
        self.held
    }

    /// O que foi descompactado depois de `held` já saiu da memória.
    pub(crate) fn release_to(&mut self, held: usize) {
        self.held = held;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_limite_para_no_seu() {
        let cancel = CancellationToken::new();
        let limits = ScanLimits {
            max_unpacked_bytes: 10,
            max_entries: 1,
            max_work: 100,
            ..ScanLimits::default()
        };
        let heavy = Mutex::new(());
        let mut budget = Budget::new(&limits, 0, &cancel, Turn::new(&heavy));
        assert_eq!(
            [budget.unpack(6), budget.unpack(6), budget.unpack(6)],
            [6, 4, 0]
        );
        assert_eq!(budget.entry(), Ok(()));
        assert_eq!(budget.entry(), Err(Stop::Limit(IssueKind::EntryLimit)));
        assert_eq!(budget.work(100), Ok(()));
        assert_eq!(budget.work(1), Err(Stop::Limit(IssueKind::WorkLimit)));
    }

    #[test]
    fn cancelamento_e_visto_no_meio() {
        let cancel = CancellationToken::new();
        let heavy = Mutex::new(());
        let new = || Budget::new(&ScanLimits::default(), 0, &cancel, Turn::new(&heavy));
        let mut budget = new();
        assert_eq!(budget.work(1), Ok(()));
        cancel.cancel();
        assert_eq!(budget.work(1), Ok(()), "ainda não é hora de olhar");
        assert_eq!(budget.work(2 * 1024 * 1024), Err(Stop::Cancelled));
        assert_eq!(new().work(0), Err(Stop::Cancelled));
    }

    #[test]
    fn so_um_jar_pesado_por_vez() {
        let heavy = Mutex::new(());
        let cancel = CancellationToken::new();
        let limits = ScanLimits::default();
        let mut budget = Budget::new(&limits, 0, &cancel, Turn::new(&heavy));
        budget.unpack(HEAVY);
        assert!(heavy.try_lock().is_ok());
        budget.release_to(0);
        budget.unpack(HEAVY);
        assert!(heavy.try_lock().is_ok(), "o que saiu da memória não conta");
        budget.unpack(1);
        assert!(heavy.try_lock().is_err());
        budget.unpack(1);
        drop(budget);
        assert!(heavy.try_lock().is_ok());
    }
}
