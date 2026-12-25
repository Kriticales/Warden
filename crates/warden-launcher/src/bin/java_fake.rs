//! Executável falso do Java, só para os testes das emendas do `portablemc` (ADR-0062,
//! ADR-0072, ADR-0110 e ADR-0140). Não entra no app.
//!
//! Modos:
//!
//! - `instalar <pasta> [jar]`: faz o papel do Warden. Monta uma versão mínima em `<pasta>` (só o JSON
//!   e o jar do cliente, sem nada a baixar) e roda o instalador do `portablemc` com o Java fixo
//!   (`JvmPolicy::Static`, como o `PortableMcEngine`) apontando para este mesmo executável. O
//!   motor então roda `<este executável> -version`, o mesmo spawn de toda instalação. Com o
//!   `jar`, a versão tem uma biblioteca nativa com esse conteúdo, que o motor extrai para
//!   `<pasta>/bin/`.
//! - `baixar <pasta> <url> [tamanho]`: a mesma instalação, com uma biblioteca que só tem o endereço do
//!   repositório Maven, sem tamanho nem SHA-1 (como as do Fabric e as do Forge antigo). Escreve
//!   `baixando` na saída quando chega o primeiro pedaço dela. Com o `tamanho`, a biblioteca vem
//!   com endereço próprio e esse tamanho (como as da Mojang).
//! - `lote <pasta> <url> <n>`: baixa de uma vez `<n>` arquivos do endereço, pelo lote do motor, e
//!   escreve `falhas=<n>` com quantos não vieram.
//! - `travar <endereço>`: faz o papel de um processor do Forge que não termina. Conecta no
//!   endereço e espera, sem fim, o outro lado fechar: enquanto este processo vive, a conexão vive.
//! - `falar <bytes>`: escreve essa quantidade na saída e nos erros, e termina.
//! - `ambiente`: escreve quais variáveis que mudam o Java por fora chegaram aqui.
//! - `-version` (o modo "Java"): grava em `WARDEN_JAVA_FAKE_REPORT` uma linha `console=<n>`,
//!   com o `GetConsoleWindow()` do processo (0: sem janela de console; no Linux, sempre 0) e
//!   imprime a versão como o Java imprime.
//!
//! Em `baixar` e `lote`, `WARDEN_JAVA_FAKE_READ_TIMEOUT_MS` encurta o tempo que o motor espera sem
//! receber dados: os testes não podem esperar o limite de verdade.

use std::error::Error;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::net::TcpStream;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use portablemc::base::{Event, Handler, Installer, JvmPolicy};
use portablemc::download::Batch;
use warden_core::error_chain;
use warden_java::JAVA_ENV_OVERRIDES;

/// Variável com o arquivo do relatório do modo "Java".
const REPORT_ENV: &str = "WARDEN_JAVA_FAKE_REPORT";

/// Variável com o tempo sem receber dados, em milissegundos.
const READ_TIMEOUT_ENV: &str = "WARDEN_JAVA_FAKE_READ_TIMEOUT_MS";

/// Nome da versão mínima.
const VERSION: &str = "warden-java-fake";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "java-fake: {}", describe(error.as_ref()));
            ExitCode::from(99)
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("instalar") => {
            let dir = Path::new(args.get(1).ok_or("pasta ausente")?);
            // Uma biblioteca nativa sem endereço de download: o motor usa o jar que já está na
            // pasta.
            let library = if let Some(jar) = args.get(2) {
                let library_dir = dir.join("libraries/warden/nativas/1");
                fs::create_dir_all(&library_dir)?;
                fs::copy(jar, library_dir.join("nativas-1-natives.jar"))?;
                r#"{"name":"warden:nativas:1","natives":{"windows":"natives","linux":"natives"}}"#
                    .to_owned()
            } else {
                String::new()
            };
            install(dir, &library)
        }
        Some("baixar") => {
            shorten_read_timeout()?;
            let dir = Path::new(args.get(1).ok_or("pasta ausente")?);
            let url = args.get(2).ok_or("endereço ausente")?;
            let source = if let Some(size) = args.get(3) {
                format!(r#""downloads":{{"artifact":{{"url":"{url}","size":{size}}}}}"#)
            } else {
                format!(r#""url":"{url}""#)
            };
            install(dir, &format!(r#"{{"name":"warden:baixada:1",{source}}}"#))
        }
        Some("lote") => {
            shorten_read_timeout()?;
            let dir = Path::new(args.get(1).ok_or("pasta ausente")?);
            let url = args.get(2).ok_or("endereço ausente")?;
            let count: usize = args.get(3).ok_or("quantidade ausente")?.parse()?;
            let mut batch = Batch::new();
            for index in 0..count {
                batch.push(format!("{url}{index}"), dir.join(index.to_string()));
            }
            let result = batch.download(())?;
            writeln!(io::stdout(), "falhas={}", result.errors_count())?;
            Ok(())
        }
        Some("travar") => {
            let mut stream = TcpStream::connect(args.get(1).ok_or("endereço ausente")?)?;
            let _ = stream.read(&mut [0])?;
            Ok(())
        }
        Some("falar") => {
            let text = vec![b'x'; args.get(1).ok_or("quantidade ausente")?.parse()?];
            // Os erros primeiro: quem lesse só a saída travaria este processo.
            io::stderr().write_all(&text)?;
            io::stdout().write_all(&text)?;
            Ok(())
        }
        Some("ambiente") => {
            for name in JAVA_ENV_OVERRIDES {
                if std::env::var_os(name).is_some() {
                    writeln!(io::stdout(), "{name}")?;
                }
            }
            Ok(())
        }
        Some("-version") => {
            let report = std::env::var_os(REPORT_ENV).ok_or("relatório ausente")?;
            fs::write(report, format!("console={}\n", console_window()))?;
            writeln!(io::stderr(), "openjdk version \"1.8.0_402\"")?;
            Ok(())
        }
        _ => Err(
            "uso: java-fake instalar <pasta> [jar] | baixar <pasta> <url> [tamanho] | \
             lote <pasta> <url> <n> | travar <endereço> | falar <bytes> | ambiente | -version"
                .into(),
        ),
    }
}

/// Encurta o tempo do motor sem receber dados, se o teste pediu.
fn shorten_read_timeout() -> Result<(), Box<dyn Error>> {
    if let Ok(limit) = std::env::var(READ_TIMEOUT_ENV) {
        portablemc::shorten_read_timeout(Duration::from_millis(limit.parse()?));
    }
    Ok(())
}

/// O erro com a causa de cada arquivo que não veio, como o adaptador do Warden monta.
fn describe(error: &(dyn Error + 'static)) -> String {
    let mut text = error_chain(error);
    if let Some(portablemc::base::Error::Download { batch }) = error.downcast_ref() {
        for entry in batch.iter_errors() {
            text.push('\n');
            text.push_str(&error_chain(entry));
        }
    }
    text
}

/// Avisa na saída que um download começou, para o teste saber quando matar este processo.
#[derive(Default)]
struct AnnounceDownload {
    announced: bool,
}

impl Handler for AnnounceDownload {
    fn on_event(&mut self, event: Event<'_>) {
        if let Event::DownloadProgress { size: 1.., .. } = event
            && !self.announced
        {
            self.announced = true;
            let mut out = io::stdout();
            let _ = writeln!(out, "baixando").and_then(|()| out.flush());
        }
    }
}

/// Instala em `dir` a versão mínima com a biblioteca dada (JSON; vazio: nenhuma).
fn install(dir: &Path, library: &str) -> Result<(), Box<dyn Error>> {
    let version_dir = dir.join("versions").join(VERSION);
    fs::create_dir_all(&version_dir)?;
    fs::write(
        version_dir.join(format!("{VERSION}.json")),
        format!(
            r#"{{"id":"{VERSION}","mainClass":"warden.Fake","javaVersion":{{"component":"jre-legacy","majorVersion":8}},"libraries":[{library}]}}"#
        ),
    )?;
    fs::write(version_dir.join(format!("{VERSION}.jar")), b"")?;
    // Pastas que o motor espera existir no fim da instalação.
    for sub in ["libraries", "assets"] {
        fs::create_dir_all(dir.join(sub))?;
    }
    let java = std::env::current_exe()?;
    let mut installer = Installer::new(VERSION);
    installer
        .set_main_dir(dir)
        .set_jvm_policy(JvmPolicy::Static(java));
    installer.install(AnnounceDownload::default())?;
    Ok(())
}

/// O `GetConsoleWindow()` deste processo, como número.
#[cfg(windows)]
#[allow(unsafe_code)]
fn console_window() -> isize {
    // SAFETY: `GetConsoleWindow` não recebe argumentos nem toca memória do chamador; só devolve
    // a janela do console do processo (ou nula).
    let window = unsafe { windows::Win32::System::Console::GetConsoleWindow() };
    window.0 as isize
}

/// No Linux não há janela de console.
#[cfg(not(windows))]
fn console_window() -> isize {
    0
}
