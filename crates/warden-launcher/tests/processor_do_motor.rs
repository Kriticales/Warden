//! Emenda do processor do Forge no `portablemc` (ADR-0110; `third_party/portablemc/WARDEN.md`): cada
//! passo do instalador tem um limite de tempo e roda sem as opções de Java do sistema.
//!
//! O instalador de verdade exige a rede; aqui a função que o motor usa para cada processor roda o
//! Java falso (`src/bin/java_fake.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Read as _;
use std::net::TcpListener;
use std::process::{Command, Output};
use std::sync::mpsc;
use std::time::Duration;

use portablemc::process::output_with_limit;

/// O Java falso no modo dado.
fn java(mode: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_java-fake"));
    command.arg(mode);
    command
}

/// Roda com o limite; reprova se nem depois de um minuto houver resposta.
fn run(mut command: Command, limit: Duration) -> Option<Output> {
    let (sender, result) = mpsc::channel();
    std::thread::spawn(move || sender.send(output_with_limit(&mut command, limit)));
    result
        .recv_timeout(Duration::from_mins(1))
        .expect("o motor ainda espera o processor travado")
        .unwrap()
}

#[test]
fn processor_travado_e_encerrado_no_limite() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    // A conexão só termina quando o processo morre.
    let (sender, ended) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0]);
        sender.send(()).unwrap();
    });

    let mut command = java("travar");
    command.arg(address);
    let output = run(command, Duration::from_secs(5));
    assert!(output.is_none(), "{output:?}");
    ended
        .recv_timeout(Duration::from_mins(1))
        .expect("o processor continua vivo");
}

#[test]
fn processor_que_termina_devolve_as_duas_saidas_inteiras() {
    // Bem mais do que cabe num pipe: ler uma saída só depois da outra travaria o processo.
    const BYTES: usize = 1024 * 1024;
    let mut command = java("falar");
    command.arg(BYTES.to_string());
    let output = run(command, Duration::from_mins(1)).unwrap();
    assert!(output.status.success());
    assert_eq!((output.stdout.len(), output.stderr.len()), (BYTES, BYTES));
}

#[test]
fn processor_nao_recebe_as_opcoes_de_java_do_sistema() {
    let mut command = java("ambiente");
    for name in warden_java::JAVA_ENV_OVERRIDES {
        command.env(name, "-Xmx1G");
    }
    let output = run(command, Duration::from_mins(1)).unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
}
