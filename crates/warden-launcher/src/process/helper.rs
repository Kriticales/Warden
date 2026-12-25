//! Processo auxiliar: os Javas dos instaladores, que não são o jogo nem o servidor.

use std::io;
use std::process::ExitStatus;

use tokio::process::{Child, ChildStderr, ChildStdout, Command};

use super::Tree;

/// Um processo auxiliar (o instalador do servidor, o packwiz-installer) na mesma árvore
/// protegida do jogo: ele e o que ele abrir morrem quando o Warden fecha (no Windows, pelo Job
/// Object; no Linux a morte abrupta do Warden não é coberta, ADR-0057), quando
/// [`HelperProcess::kill`] é chamado e quando este valor é descartado.
///
/// Ambiente, argumentos e pipes ficam por conta de quem chama.
#[derive(Debug)]
pub struct HelperProcess {
    child: Child,
    tree: Tree,
}

impl HelperProcess {
    /// Abre o processo, sem janela de console.
    ///
    /// Erros: o programa não abriu, ou o Windows recusou o Job Object (o processo é encerrado).
    pub fn spawn(mut command: Command) -> io::Result<Self> {
        let mut tree = Tree::new()?;
        Tree::configure(&mut command);
        let mut child = command.spawn()?;
        if let Err(error) = tree.attach(&child) {
            // O Windows recusa um processo que já saiu, e aí não há o que proteger: a saída e o
            // código dele dizem a quem chamou o que houve.
            if child.try_wait()?.is_none() {
                let _ = child.start_kill();
                return Err(error);
            }
        }
        Ok(Self { child, tree })
    }

    /// O pid, enquanto a saída do processo não foi recolhida.
    #[must_use]
    pub fn id(&self) -> Option<u32> {
        self.child.id()
    }

    /// A saída e a saída de erro, se foram pedidas com pipes (uma vez só).
    pub fn take_output(&mut self) -> (Option<ChildStdout>, Option<ChildStderr>) {
        (self.child.stdout.take(), self.child.stderr.take())
    }

    /// Espera o processo sair e encerra o que ele tiver deixado aberto. Pode ser descartado
    /// antes do fim e chamado de novo.
    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        let running = self.is_running();
        let status = self.child.wait().await;
        if running {
            self.tree.kill();
        }
        status
    }

    /// Encerra o processo e tudo o que ele abriu, e espera ele sair.
    pub async fn kill(&mut self) -> io::Result<()> {
        if self.is_running() {
            self.tree.kill();
            // Reforço para o processo principal. O Windows recusa (acesso negado) quem o Job
            // Object já está encerrando, então o erro não diz nada; quem confirma é a espera.
            let _ = self.child.start_kill();
        }
        self.child.wait().await.map(drop)
    }

    /// Se a saída do processo ainda não foi recolhida. Depois disso o número dele pode ser de
    /// outro processo, e o grupo (Linux) não pode mais receber sinais.
    fn is_running(&self) -> bool {
        self.child.id().is_some()
    }
}

impl Drop for HelperProcess {
    fn drop(&mut self) {
        if self.is_running() {
            self.tree.kill();
        }
    }
}
