//! Travas por pack (ARCHITECTURE §15; ADR-0019 e ADR-0078).
//!
//! Um `RwLock` por [`PackId`]: leituras (inventário, detalhes, diagnóstico rápido) rodam em
//! paralelo; mutações são exclusivas e entram em fila, na ordem de chegada (o `RwLock` do Tokio
//! é justo). Packs diferentes nunca esperam um pelo outro. Enquanto espera, a operação aparece
//! em Tarefas como "Aguardando outra operação neste pack".
//!
//! A publicação no GitHub tem uma trava à parte ([`PackLocks::publishing`]), sempre pega antes
//! da do pack.

use std::collections::HashMap;
use std::panic::Location;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{OwnedMutexGuard, OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};
use warden_core::PackId;
use warden_core::lock_watch::{self, Access, Hold};
use warden_project::watch::{WriteLedger, WriteScope};

use crate::error::AppError;
use crate::operations::OperationHandle;

/// Trava de leitura de um pack (solta ao sair de escopo).
#[derive(Debug)]
pub struct PackReadGuard {
    // O Rust larga os campos na ordem em que são declarados: o registro no detector sai antes da
    // trava, para nunca acusar quem já a soltou.
    _hold: Hold,
    _lock: OwnedRwLockReadGuard<()>,
}

/// Trava de escrita de um pack (solta ao sair de escopo). Enquanto existe, o vigia de mudanças
/// externas (A-05) trata os eventos do pack como escritas do próprio Warden.
#[derive(Debug)]
pub struct PackWriteGuard {
    // Primeiro campo pelo mesmo motivo de [`PackReadGuard`].
    _hold: Hold,
    _lock: OwnedRwLockWriteGuard<()>,
    _scope: WriteScope,
}

/// Trava de publicação de um pack (solta ao sair de escopo). Não prende o pack: só quem também
/// a pede.
#[derive(Debug)]
pub struct PublishingGuard {
    _lock: OwnedMutexGuard<()>,
}

/// As travas de um tipo, por pack.
type LockMap<L> = Mutex<HashMap<PackId, Arc<L>>>;

/// A trava de um pack. Esquece as que ninguém usa (só o mapa as guarda), para o mapa não crescer
/// com packs fechados.
fn lock_of<L: Default>(map: &LockMap<L>, pack: PackId) -> Arc<L> {
    let mut locks = map.lock().unwrap_or_else(PoisonError::into_inner);
    locks.retain(|id, lock| *id == pack || Arc::strong_count(lock) > 1);
    Arc::clone(locks.entry(pack).or_default())
}

/// As travas de todos os packs.
///
/// Com uma guarda na mão, nada de rede nem de espera por uma pessoa (ADR-0078). As cinco formas
/// de pegar a trava não são `async fn` porque o `#[track_caller]` não funciona nelas: assim o
/// detector ([`lock_watch`]) sabe em que linha do comando a trava foi pega. Para quem chama não
/// muda nada: `state.locks.read(pack_id).await`.
#[derive(Debug, Default)]
pub struct PackLocks {
    locks: LockMap<RwLock<()>>,
    publishing: LockMap<tokio::sync::Mutex<()>>,
    ledger: WriteLedger,
}

impl PackLocks {
    /// Travas vazias.
    #[must_use]
    pub fn new() -> Self {
        // Em qualquer teste do app, a rede com a trava na mão é defeito.
        #[cfg(test)]
        lock_watch::set_reporter(tests::panic_on_network);
        Self::default()
    }

    /// Registro das escritas do Warden, lido pelo vigia de mudanças externas.
    #[must_use]
    pub fn ledger(&self) -> &WriteLedger {
        &self.ledger
    }

    fn read_guard(
        pack: PackId,
        lock: OwnedRwLockReadGuard<()>,
        at: &'static Location<'static>,
    ) -> PackReadGuard {
        PackReadGuard {
            _hold: lock_watch::hold(pack, Access::Read, at),
            _lock: lock,
        }
    }

    fn write_guard(
        &self,
        pack: PackId,
        lock: OwnedRwLockWriteGuard<()>,
        at: &'static Location<'static>,
    ) -> PackWriteGuard {
        PackWriteGuard {
            _hold: lock_watch::hold(pack, Access::Write, at),
            _lock: lock,
            _scope: self.ledger.begin(pack),
        }
    }

    fn lock_for(&self, pack: PackId) -> Arc<RwLock<()>> {
        lock_of(&self.locks, pack)
    }

    /// Trava de leitura.
    #[track_caller]
    pub fn read(&self, pack: PackId) -> impl Future<Output = PackReadGuard> {
        let at = Location::caller();
        async move {
            lock_watch::about_to_lock(pack, at);
            let lock = self.lock_for(pack).read_owned().await;
            Self::read_guard(pack, lock, at)
        }
    }

    /// Trava de escrita.
    #[track_caller]
    pub fn write(&self, pack: PackId) -> impl Future<Output = PackWriteGuard> {
        let at = Location::caller();
        async move {
            lock_watch::about_to_lock(pack, at);
            let lock = self.lock_for(pack).write_owned().await;
            self.write_guard(pack, lock, at)
        }
    }

    /// Trava de leitura para uma operação: se precisar esperar, a operação aparece como
    /// aguardando.
    #[track_caller]
    pub fn read_for(
        &self,
        pack: PackId,
        operation: &OperationHandle,
    ) -> impl Future<Output = PackReadGuard> {
        let at = Location::caller();
        async move {
            lock_watch::about_to_lock(pack, at);
            let lock = self.lock_for(pack);
            if let Ok(guard) = Arc::clone(&lock).try_read_owned() {
                return Self::read_guard(pack, guard, at);
            }
            operation.set_waiting_for_lock(true);
            let guard = lock.read_owned().await;
            operation.set_waiting_for_lock(false);
            Self::read_guard(pack, guard, at)
        }
    }

    /// Trava de leitura para uma operação que pode ser cancelada: como [`Self::read_for`], mas
    /// cancelar a operação encerra a espera na hora, com `CANCELLED`, e tira o pedido da fila.
    ///
    /// O erro precisa chegar a [`OperationHandle::finish`]: use `?` só dentro do bloco cujo
    /// resultado vai para ele. Fora dali, a operação aparece em Tarefas como falha interna em
    /// vez de cancelada.
    #[track_caller]
    pub fn read_cancellable(
        &self,
        pack: PackId,
        operation: &OperationHandle,
    ) -> impl Future<Output = Result<PackReadGuard, AppError>> {
        let at = Location::caller();
        async move {
            lock_watch::about_to_lock(pack, at);
            let lock = self.lock_for(pack);
            if let Ok(guard) = Arc::clone(&lock).try_read_owned() {
                return Ok(Self::read_guard(pack, guard, at));
            }
            operation.set_waiting_for_lock(true);
            let guard = operation
                .run_cancellable(async { Ok(lock.read_owned().await) })
                .await;
            operation.set_waiting_for_lock(false);
            // O `?` só depois de desfazer a marca de espera, que vale também para o cancelamento.
            Ok(Self::read_guard(pack, guard?, at))
        }
    }

    /// Trava de escrita para uma operação: se precisar esperar, a operação aparece como
    /// aguardando.
    #[track_caller]
    pub fn write_for(
        &self,
        pack: PackId,
        operation: &OperationHandle,
    ) -> impl Future<Output = PackWriteGuard> {
        let at = Location::caller();
        async move {
            lock_watch::about_to_lock(pack, at);
            let lock = self.lock_for(pack);
            if let Ok(guard) = Arc::clone(&lock).try_write_owned() {
                return self.write_guard(pack, guard, at);
            }
            operation.set_waiting_for_lock(true);
            let guard = lock.write_owned().await;
            operation.set_waiting_for_lock(false);
            self.write_guard(pack, guard, at)
        }
    }

    /// Trava de publicação: duas publicações do mesmo pack nunca correm juntas, e o que muda o
    /// estado publicado ou a pasta do pack espera a publicação em curso.
    ///
    /// **Ordem fixa: esta antes da trava do pack, nunca o contrário.** Só publicar e "Tentar de
    /// novo" a Release a seguram durante a rede; o detector não a vigia (ADR-0078, item 3).
    pub async fn publishing(&self, pack: PackId) -> PublishingGuard {
        PublishingGuard {
            _lock: lock_of(&self.publishing, pack).lock_owned().await,
        }
    }

    /// [`Self::publishing`] para uma operação: se precisar esperar, a operação aparece como
    /// aguardando.
    pub async fn publishing_for(
        &self,
        pack: PackId,
        operation: &OperationHandle,
    ) -> PublishingGuard {
        let lock = lock_of(&self.publishing, pack);
        if let Ok(guard) = Arc::clone(&lock).try_lock_owned() {
            return PublishingGuard { _lock: guard };
        }
        operation.set_waiting_for_lock(true);
        let guard = lock.lock_owned().await;
        operation.set_waiting_for_lock(false);
        PublishingGuard { _lock: guard }
    }

    /// Se alguém grava ou publica em algum pack agora, ou espera a vez de gravar atrás de uma
    /// leitura (o `RwLock` do Tokio barra as leituras novas nos dois casos). Só olha: não entra
    /// em fila nenhuma nem guarda trava.
    pub(crate) fn writing(&self) -> bool {
        let written = self
            .locks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .any(|lock| lock.try_read().is_err());
        written
            || self
                .publishing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values()
                .any(|lock| lock.try_lock().is_err())
    }

    /// Termina quando há alguém esperando a trava de publicação deste pack (testes).
    #[cfg(test)]
    pub(crate) async fn publishing_awaited(&self, pack: PackId) {
        // O mapa, quem está com a trava e quem a espera: um `Arc` cada.
        let awaited = || {
            let locks = self
                .publishing
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            locks
                .get(&pack)
                .is_some_and(|lock| Arc::strong_count(lock) > 2)
        };
        while !awaited() {
            tokio::task::yield_now().await;
        }
    }

    /// Quantos packs têm trava em uso (testes).
    #[cfg(test)]
    fn tracked(&self) -> usize {
        self.locks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::operations::tests::channel_registry;
    use crate::operations::{OperationKind, OperationSnapshot, OperationState};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tokio::sync::{Barrier, mpsc, oneshot};
    use warden_core::OperationId;
    use warden_core::lock_watch::{Violation, Wait};

    const KIND: OperationKind = OperationKind::new("teste.escrita");
    const LIMIT: Duration = Duration::from_secs(10);

    /// Os packs dos testes que quebram a regra de propósito.
    static BROKEN_ON_PURPOSE: Mutex<Vec<PackId>> = Mutex::new(Vec::new());

    /// O teste vai usar a rede com a trava deste pack na mão para provar que o detector acusa.
    /// Só para testes do detector e dos moldes: num teste de comando, o pânico é o defeito.
    pub(crate) fn break_the_rule_on_purpose(pack: PackId) {
        BROKEN_ON_PURPOSE.lock().unwrap().push(pack);
    }

    /// Repórter do detector nos testes do app: a rede com a trava do pack na mão derruba o teste,
    /// seja qual for o assunto dele (ADR-0078, item 5). A reentrada fica só no registro: há teste
    /// que segura duas leituras de propósito.
    pub(super) fn panic_on_network(violation: &Violation) {
        let on_purpose = BROKEN_ON_PURPOSE.lock().unwrap().contains(&violation.pack);
        assert!(
            on_purpose || violation.wait != Wait::Network,
            "a rede ({}) segura a trava do pack (ADR-0078): {:?} pega em {}",
            violation.what,
            violation.access,
            violation.taken_at
        );
    }

    /// Critério 4 da F0-05: duas escritas no mesmo pack são serializadas; a segunda espera
    /// (aparecendo como aguardando) e só entra depois que a primeira sai.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn f0_05_ca4_escritas_no_mesmo_pack_sao_serializadas() {
        let locks = Arc::new(PackLocks::new());
        let (registry, mut notices) = channel_registry();
        let pack = PackId::new();
        let inside = Arc::new(AtomicUsize::new(0));
        let max_inside = Arc::new(AtomicUsize::new(0));

        let first = registry.start(KIND, Some(pack), true);
        let first_guard = locks.write_for(pack, &first).await;
        inside.fetch_add(1, Ordering::SeqCst);
        max_inside.fetch_max(1, Ordering::SeqCst);

        let second = registry.start(KIND, Some(pack), true);
        let second_id = second.id();
        let (entered_tx, entered_rx) = oneshot::channel();
        let task = {
            let locks = Arc::clone(&locks);
            let inside = Arc::clone(&inside);
            let max_inside = Arc::clone(&max_inside);
            tokio::spawn(async move {
                let guard = locks.write_for(pack, &second).await;
                let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                max_inside.fetch_max(now, Ordering::SeqCst);
                let _ = entered_tx.send(());
                inside.fetch_sub(1, Ordering::SeqCst);
                drop(guard);
                second.finish(Ok(()))
            })
        };

        // A segunda operação passa a aguardar a trava.
        tokio::time::timeout(LIMIT, async {
            while let Some(snapshot) = notices.recv().await {
                if snapshot.id == second_id && snapshot.state == OperationState::WaitingForLock {
                    break;
                }
            }
        })
        .await
        .expect("a segunda escrita não ficou aguardando");

        // A primeira ainda está dentro; a segunda não entrou.
        assert_eq!(inside.load(Ordering::SeqCst), 1);
        inside.fetch_sub(1, Ordering::SeqCst);
        drop(first_guard);
        first.finish(Ok(())).unwrap();

        tokio::time::timeout(LIMIT, entered_rx)
            .await
            .expect("a segunda escrita não entrou depois da primeira")
            .unwrap();
        task.await.unwrap().unwrap();
        assert_eq!(
            max_inside.load(Ordering::SeqCst),
            1,
            "duas escritas ao mesmo tempo"
        );
        assert_eq!(
            registry.get(second_id).unwrap().state,
            OperationState::Succeeded
        );
    }

    /// Muitas escritas concorrentes no mesmo pack: nunca duas ao mesmo tempo.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn f0_05_ca4_muitas_escritas_nunca_se_sobrepoem() {
        let locks = Arc::new(PackLocks::new());
        let pack = PackId::new();
        let inside = Arc::new(AtomicUsize::new(0));
        let max_inside = Arc::new(AtomicUsize::new(0));
        let tasks: Vec<_> = (0..32)
            .map(|_| {
                let locks = Arc::clone(&locks);
                let inside = Arc::clone(&inside);
                let max_inside = Arc::clone(&max_inside);
                tokio::spawn(async move {
                    let _guard = locks.write(pack).await;
                    let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                    max_inside.fetch_max(now, Ordering::SeqCst);
                    for _ in 0..10 {
                        tokio::task::yield_now().await;
                    }
                    inside.fetch_sub(1, Ordering::SeqCst);
                })
            })
            .collect();
        for task in tasks {
            tokio::time::timeout(LIMIT, task).await.unwrap().unwrap();
        }
        assert_eq!(max_inside.load(Ordering::SeqCst), 1);
    }

    /// Critério 4 da F0-05: escritas em packs diferentes rodam em paralelo. As duas seguram a
    /// trava e esperam uma pela outra numa barreira: se fossem serializadas, travariam.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn f0_05_ca4_escritas_em_packs_diferentes_rodam_em_paralelo() {
        let locks = Arc::new(PackLocks::new());
        let (registry, _notices) = channel_registry();
        let barrier = Arc::new(Barrier::new(2));
        let tasks: Vec<_> = [PackId::new(), PackId::new()]
            .into_iter()
            .map(|pack| {
                let locks = Arc::clone(&locks);
                let barrier = Arc::clone(&barrier);
                let handle = registry.start(KIND, Some(pack), true);
                tokio::spawn(async move {
                    let _guard = locks.write_for(pack, &handle).await;
                    barrier.wait().await;
                    handle.finish(Ok(()))
                })
            })
            .collect();
        for task in tasks {
            tokio::time::timeout(LIMIT, task)
                .await
                .expect("packs diferentes esperaram um pelo outro")
                .unwrap()
                .unwrap();
        }
    }

    /// Leituras no mesmo pack rodam juntas; a escrita espera as leituras.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn leituras_em_paralelo_e_escrita_exclusiva() {
        let locks = Arc::new(PackLocks::new());
        let (registry, _notices) = channel_registry();
        let pack = PackId::new();
        let reader = registry.start(KIND, Some(pack), true);
        let first = locks.read_for(pack, &reader).await;
        let second = tokio::time::timeout(LIMIT, locks.read(pack))
            .await
            .expect("duas leituras deveriam rodar juntas");
        let mut write = Box::pin(locks.write(pack));
        assert!(
            futures_poll_once(&mut write).await.is_none(),
            "escrita entrou com leituras em andamento"
        );
        drop(first);
        drop(second);
        let _write = tokio::time::timeout(LIMIT, write).await.unwrap();
        reader.finish(Ok(())).unwrap();
    }

    /// Espera a operação aparecer como aguardando a trava.
    async fn until_waiting(
        notices: &mut mpsc::UnboundedReceiver<OperationSnapshot>,
        id: OperationId,
    ) {
        tokio::time::timeout(LIMIT, async {
            while let Some(snapshot) = notices.recv().await {
                if snapshot.id == id && snapshot.state == OperationState::WaitingForLock {
                    return;
                }
            }
            panic!("os avisos acabaram antes da espera");
        })
        .await
        .expect("a operação não ficou aguardando a trava");
    }

    /// app-nucleo-4: cancelar uma leitura que espera a trava a encerra na hora, com a outra
    /// operação ainda dentro do pack, e ela termina como cancelada em Tarefas.
    #[tokio::test]
    async fn cancelar_encerra_a_espera_pela_trava() {
        let locks = PackLocks::new();
        let (registry, mut notices) = channel_registry();
        let pack = PackId::new();
        let held = locks.write(pack).await;
        let operation = registry.start(KIND, Some(pack), true);
        let id = operation.id();

        let read = async {
            let result = locks.read_cancellable(pack, &operation).await.map(drop);
            operation.finish(result)
        };
        let cancel = async {
            until_waiting(&mut notices, id).await;
            registry.cancel(id).unwrap();
        };
        let (result, ()) = tokio::time::timeout(LIMIT, async { tokio::join!(read, cancel) })
            .await
            .expect("a leitura cancelada continuou esperando a trava");

        let error = result.unwrap_err();
        assert!(error.is_cancelled(), "{error:?}");
        assert_eq!(registry.get(id).unwrap().state, OperationState::Cancelled);
        drop(held);
    }

    /// app-nucleo-4: a espera cancelada sai da fila; a escrita que vinha atrás dela entra assim
    /// que a trava é solta.
    #[tokio::test]
    async fn espera_cancelada_sai_da_fila_da_trava() {
        let locks = PackLocks::new();
        let (registry, mut notices) = channel_registry();
        let pack = PackId::new();
        let held = locks.write(pack).await;
        let operation = registry.start(KIND, Some(pack), true);

        // O futuro da espera continua vivo até o fim do teste: quem tira o pedido da fila é o
        // cancelamento, não o descarte dele.
        let mut read = Box::pin(locks.read_cancellable(pack, &operation));
        assert!(futures_poll_once(&mut read).await.is_none());
        until_waiting(&mut notices, operation.id()).await;
        let mut write = Box::pin(locks.write(pack));
        assert!(futures_poll_once(&mut write).await.is_none());

        registry.cancel(operation.id()).unwrap();
        let cancelled = futures_poll_once(&mut read)
            .await
            .expect("a leitura cancelada continuou esperando a trava");
        assert!(cancelled.unwrap_err().is_cancelled());

        drop(held);
        let _write = futures_poll_once(&mut write)
            .await
            .expect("a leitura cancelada continuou na frente da escrita");
        drop(read);
        operation.finish(Ok(())).unwrap();
    }

    /// Sem cancelamento, a leitura cancelável espera a vez, como a comum, e entra.
    #[tokio::test]
    async fn leitura_cancelavel_entra_quando_a_escrita_sai() {
        let locks = PackLocks::new();
        let (registry, _notices) = channel_registry();
        let pack = PackId::new();
        let held = locks.write(pack).await;
        let operation = registry.start(KIND, Some(pack), true);
        let state = || registry.get(operation.id()).unwrap().state;

        let mut read = Box::pin(locks.read_cancellable(pack, &operation));
        assert!(futures_poll_once(&mut read).await.is_none());
        assert_eq!(state(), OperationState::WaitingForLock);
        drop(held);
        let guard = futures_poll_once(&mut read)
            .await
            .expect("a leitura não entrou depois da escrita")
            .unwrap();
        assert_eq!(state(), OperationState::Running);
        drop(guard);
        drop(read);
        operation.finish(Ok(())).unwrap();
    }

    /// Faz um único `poll` do futuro.
    async fn futures_poll_once<F: std::future::Future + Unpin>(
        future: &mut F,
    ) -> Option<F::Output> {
        std::future::poll_fn(|context| {
            std::task::Poll::Ready(match std::pin::Pin::new(&mut *future).poll(context) {
                std::task::Poll::Ready(output) => Some(output),
                std::task::Poll::Pending => None,
            })
        })
        .await
    }

    #[tokio::test]
    async fn travas_sem_uso_sao_esquecidas() {
        let locks = PackLocks::new();
        for _ in 0..10 {
            drop(locks.write(PackId::new()).await);
        }
        let held = locks.read(PackId::new()).await;
        assert!(locks.tracked() <= 2, "{} travas guardadas", locks.tracked());
        drop(held);
    }

    /// f-versoes-exportar-2: duas publicações do mesmo pack não correm juntas; o pack e os outros
    /// packs continuam livres, e quem espera aparece como aguardando.
    #[tokio::test]
    async fn publicacao_e_uma_por_pack_e_nao_prende_o_pack() {
        let locks = PackLocks::new();
        let (registry, _notices) = channel_registry();
        let pack = PackId::new();
        let held = locks.publishing(pack).await;
        drop(
            futures_poll_once(&mut Box::pin(locks.write(pack)))
                .await
                .unwrap(),
        );
        drop(
            futures_poll_once(&mut Box::pin(locks.publishing(PackId::new())))
                .await
                .unwrap(),
        );

        let operation = registry.start(KIND, Some(pack), false);
        let state = || registry.get(operation.id()).unwrap().state;
        let mut second = Box::pin(locks.publishing_for(pack, &operation));
        assert!(futures_poll_once(&mut second).await.is_none());
        assert_eq!(state(), OperationState::WaitingForLock);
        drop(held);
        let guard = futures_poll_once(&mut second)
            .await
            .expect("a segunda publicação não entrou depois da primeira");
        assert_eq!(state(), OperationState::Running);
        drop(guard);
        drop(second);
        operation.finish(Ok(())).unwrap();
    }

    #[tokio::test]
    async fn travas_de_publicacao_sem_uso_sao_esquecidas() {
        let locks = PackLocks::new();
        for _ in 0..10 {
            drop(locks.publishing(PackId::new()).await);
        }
        assert_eq!(locks.publishing.lock().unwrap().len(), 1);
    }

    /// A-05: enquanto a trava de escrita existe, o vigia trata o pack como em escrita do
    /// Warden; leituras e outros packs não.
    #[tokio::test]
    async fn a05_trava_de_escrita_marca_o_pack_no_registro_de_escritas() {
        let locks = PackLocks::new();
        let pack = PackId::new();
        let now = std::time::Instant::now;
        assert!(!locks.ledger().covers(pack, now()));
        drop(locks.read(pack).await);
        assert!(!locks.ledger().covers(pack, now()));
        let guard = locks.write(pack).await;
        assert!(locks.ledger().covers(pack, now()));
        assert!(!locks.ledger().covers(PackId::new(), now()));
        drop(guard);
        // Logo depois ainda vale (folga para os eventos atrasados do sistema).
        assert!(locks.ledger().covers(pack, now()));
    }

    /// As violações do pack: a trava, onde foi pega (só a linha) e o que se esperava.
    #[cfg(debug_assertions)]
    fn accused(pack: PackId) -> Vec<(Access, u32, Wait)> {
        lock_watch::violations_of(pack)
            .into_iter()
            .map(|violation| {
                assert!(violation.taken_at.file().ends_with("locks.rs"));
                (violation.access, violation.taken_at.line(), violation.wait)
            })
            .collect()
    }

    /// t-concorrencia-1 (ADR-0078): quem usa a rede com a trava na mão é acusado, com o lugar do
    /// comando que a pegou, nas cinco formas de pegá-la; depois de soltar, não.
    #[cfg(debug_assertions)]
    #[tokio::test]
    async fn rede_com_a_trava_na_mao_e_acusada() {
        let locks = PackLocks::new();
        let (registry, _notices) = channel_registry();
        let pack = PackId::new();
        break_the_rule_on_purpose(pack);
        let operation = registry.start(KIND, Some(pack), true);
        let network = || lock_watch::waiting(Wait::Network, "api.exemplo.test");
        let mut expected = Vec::new();

        let guard = locks.read(pack).await;
        expected.push((Access::Read, line!() - 1, Wait::Network));
        network();
        drop(guard);
        let guard = locks.read_for(pack, &operation).await;
        expected.push((Access::Read, line!() - 1, Wait::Network));
        network();
        drop(guard);
        let guard = locks.read_cancellable(pack, &operation).await.unwrap();
        expected.push((Access::Read, line!() - 1, Wait::Network));
        network();
        drop(guard);
        let guard = locks.write(pack).await;
        expected.push((Access::Write, line!() - 1, Wait::Network));
        network();
        drop(guard);
        let guard = locks.write_for(pack, &operation).await;
        expected.push((Access::Write, line!() - 1, Wait::Network));
        network();
        drop(guard);
        lock_watch::waiting(Wait::Network, "depois-de-soltar.test");

        assert_eq!(accused(pack), expected);
        operation.finish(Ok(())).unwrap();
    }

    /// t-concorrencia-1 (ADR-0078): qualquer teste do app que use a rede com a trava na mão
    /// reprova, sem precisar conferir a lista do detector.
    #[cfg(debug_assertions)]
    #[tokio::test]
    #[should_panic(expected = "a rede (api.exemplo.test) segura a trava do pack")]
    async fn rede_com_a_trava_na_mao_derruba_o_teste() {
        let locks = PackLocks::new();
        let _guard = locks.read(PackId::new()).await;
        lock_watch::waiting(Wait::Network, "api.exemplo.test");
    }

    /// ADR-0078: pedir a trava com ela na mão prende para sempre; o aviso sai antes da espera.
    #[cfg(debug_assertions)]
    #[tokio::test]
    async fn pedir_a_trava_com_ela_na_mao_e_acusado_antes_de_esperar() {
        let locks = PackLocks::new();
        let pack = PackId::new();
        let _guard = locks.read(pack).await;
        let line = line!() - 1;
        let mut again = Box::pin(locks.write(pack));
        assert!(futures_poll_once(&mut again).await.is_none());
        assert_eq!(accused(pack), [(Access::Read, line, Wait::Reentry)]);
    }
}
