//! Emenda do download do `portablemc` (ADR-0140; `third_party/portablemc/WARDEN.md`): o motor
//! grava em `<arquivo>.part` e só renomeia para o nome final o arquivo inteiro. Fechar o Warden
//! no meio da instalação não deixa uma biblioteca pela metade com nome de pronta.
//!
//! O caso crítico é a biblioteca que só tem o endereço do repositório (Fabric e Forge antigo):
//! sem tamanho nem SHA-1, o motor aceita qualquer arquivo que já exista com o nome dela.
//!
//! A instalação roda no Java falso (`src/bin/java_fake.rs`), com um servidor local.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;

/// Conteúdo da biblioteca. Maior que um pedaço de rede, para a metade chegar ao disco.
fn library() -> Vec<u8> {
    (0..200_000_u32).flat_map(u32::to_le_bytes).collect()
}

/// Conteúdo da biblioteca pequena: um pedaço só, que cabe no buffer de escrita do motor.
const SMALL_LIBRARY: &[u8] = b"biblioteca pequena";

/// O que o servidor faz com cada pedido.
#[derive(Clone, Copy)]
enum Reply {
    /// O corpo inteiro.
    Whole,
    /// O corpo inteiro da biblioteca pequena.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Small,
    /// Metade do corpo, e a conexão fica aberta.
    HalfAndHold,
    /// Metade do corpo, e a conexão cai.
    HalfAndDrop,
}

/// Sobe o servidor e devolve o endereço dele.
fn serve(reply: Reply) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        // As conexões seguras ficam aqui: soltar a variável fecharia a conexão.
        let mut held = Vec::new();
        for stream in listener.incoming() {
            held.extend(answer(stream.unwrap(), reply));
        }
    });
    url
}

/// Responde um pedido; devolve a conexão que deve continuar aberta.
fn answer(mut stream: TcpStream, reply: Reply) -> Option<TcpStream> {
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).ok()?;
        head.push(byte[0]);
    }
    let body = match reply {
        Reply::Small => SMALL_LIBRARY.to_vec(),
        Reply::Whole | Reply::HalfAndHold | Reply::HalfAndDrop => library(),
    };
    let sent = match reply {
        Reply::Whole | Reply::Small => &body[..],
        Reply::HalfAndHold | Reply::HalfAndDrop => &body[..body.len() / 2],
    };
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).ok()?;
    stream.write_all(sent).ok()?;
    matches!(reply, Reply::HalfAndHold).then_some(stream)
}

/// O comando que instala, em `dir`, a versão mínima com a biblioteca servida em `url`.
fn install(dir: &Path, url: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_java-fake"));
    command
        .arg("baixar")
        .arg(dir.join("jogo"))
        .arg(url)
        .env("WARDEN_JAVA_FAKE_REPORT", dir.join("java-relatorio.txt"))
        // Um proxy da máquina não pode ficar no caminho do servidor local.
        .env("NO_PROXY", "127.0.0.1");
    command
}

/// A pasta da biblioteca.
fn library_dir(dir: &Path) -> PathBuf {
    dir.join("jogo/libraries/warden/baixada/1")
}

/// Os nomes na pasta da biblioteca.
fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(library_dir(dir))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

/// Instala com o servidor bom e confere que ficou só a biblioteca, inteira.
fn install_whole(dir: &Path) {
    let output = install(dir, &serve(Reply::Whole)).output().unwrap();
    assert!(
        output.status.success(),
        "instalação falhou: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = std::fs::read(library_dir(dir).join("baixada-1.jar")).unwrap();
    assert!(
        bytes == library(),
        "a biblioteca ficou com {} de {} bytes",
        bytes.len(),
        library().len()
    );
    assert_eq!(names(dir), ["baixada-1.jar"]);
}

#[test]
fn processo_morto_no_meio_do_download_nao_deixa_biblioteca_truncada() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = install(dir.path(), &serve(Reply::HalfAndHold))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // A linha sai quando o motor recebeu o primeiro pedaço e já abriu o arquivo.
    let stdout = child.stdout.take().unwrap();
    let (sender, first_line) = mpsc::channel();
    std::thread::spawn(move || sender.send(BufReader::new(stdout).lines().next()));
    let line = first_line.recv_timeout(std::time::Duration::from_secs(60));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(line.unwrap().unwrap().unwrap(), "baixando");

    // A instalação seguinte baixa a biblioteca de novo.
    install_whole(dir.path());
}

#[test]
fn sobra_de_um_download_interrompido_e_reaproveitada_sem_estragar_o_arquivo() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(library_dir(dir.path())).unwrap();
    // Maior que o arquivo de verdade: o que sobrar no fim apareceria no jar.
    std::fs::write(
        library_dir(dir.path()).join("baixada-1.jar.part"),
        vec![b'x'; library().len() + 1_000],
    )
    .unwrap();
    install_whole(dir.path());
}

#[test]
fn conexao_que_cai_no_meio_e_erro_e_nao_deixa_arquivo() {
    let dir = tempfile::tempdir().unwrap();
    let output = install(dir.path(), &serve(Reply::HalfAndDrop))
        .output()
        .unwrap();
    // 99 é o erro tratado do Java falso.
    assert_eq!(
        output.status.code(),
        Some(99),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(names(dir.path()), Vec::<String>::new());
}

/// O motor escreve por um buffer: o erro da última escrita só aparece quando ele é esvaziado, no
/// fim do download. A biblioteca tem tamanho, para o `sync_all` das que não têm (que também
/// falharia aqui) não esconder a perda desse erro.
#[cfg(target_os = "linux")]
#[test]
fn disco_cheio_na_ultima_escrita_e_erro_e_nao_deixa_arquivo() {
    let install_small = |dir: &Path| {
        install(dir, &serve(Reply::Small))
            .arg(SMALL_LIBRARY.len().to_string())
            .output()
            .unwrap()
    };

    // Com espaço no disco, a mesma instalação termina bem.
    let dir = tempfile::tempdir().unwrap();
    let output = install_small(dir.path());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = std::fs::read(library_dir(dir.path()).join("baixada-1.jar")).unwrap();
    assert_eq!(bytes, SMALL_LIBRARY);

    // `/dev/full` aceita abrir e responde "sem espaço" a toda escrita.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(library_dir(dir.path())).unwrap();
    std::os::unix::fs::symlink(
        "/dev/full",
        library_dir(dir.path()).join("baixada-1.jar.part"),
    )
    .unwrap();
    let output = install_small(dir.path());
    // 99 é o erro tratado do Java falso.
    assert_eq!(
        output.status.code(),
        Some(99),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(names(dir.path()), Vec::<String>::new());
}
