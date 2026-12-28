//! Crate `warden-security`.
//!
//! A parte local da segurança dos mods (SPEC T28; ADR-0040, ADR-0041 e ADR-0300; ARCHITECTURE
//! §21.1): abre cada jar **sem executar nada** e procura, nele e nos jars embutidos, o que está em
//! `data/signatures.toml`:
//!
//! - **sinais conhecidos** ([`Level::KnownSignal`]): código, endereços e arquivos de programas
//!   maliciosos já identificados em mods. Valem para qualquer jar;
//! - **pontos de atenção** ([`Level::Attention`]): o que mods maliciosos fazem e mods legítimos
//!   também podem fazer (executar programas, webhook do Discord, IP fixo). Só contam para jars
//!   que não conferem com um arquivo oficial.
//!
//! A leitura guarda os dois; quem sabe se o jar é oficial (a conferência da W-02) diz isso em
//! [`JarReport::outcome`], que separa "não achei nada" de "não consegui olhar tudo". Assim a leitura
//! só depende dos bytes do jar e da lista, e pode ficar em cache pelo hash.
//!
//! - [`rules`]: a lista de sinais ([`SignatureList`]), o formato das regras e a conferência delas.
//! - [`scan`]: a leitura de um jar.
//! - [`pack`]: os jars de um pack, em paralelo e com cache.
//! - [`cache`]: um arquivo por jar em `cache/security/`, com a versão da lista.
//!
//! Limites: a crate não acessa a rede, não grava nada além do cache e não diz que um jar é seguro.
//! Um código malicioso novo, ofuscado ou baixado com o jogo aberto passa sem ser notado. Entrada
//! não confiável: o que não dá para ler vira um [`ScanIssue`], nunca um pânico, e a leitura de um jar
//! tem teto de tempo e de memória ([`ScanLimits`]).
//!
//! ```no_run
//! use warden_core::CancellationToken;
//! use warden_security::{Origin, Outcome, ScanLimits, SignatureList, scan_jar_bytes};
//!
//! let list = SignatureList::builtin()?;
//! let jar = std::fs::read("mods/exemplo.jar")?;
//! let limits = ScanLimits::default();
//! let report = scan_jar_bytes(&jar, list, &limits, &CancellationToken::new())?;
//! match report.outcome(Origin::Unofficial) {
//!     Outcome::NothingFound => println!("nada da lista"),
//!     Outcome::NotFullyRead => println!("não deu para ler tudo: {:?}", report.reading.issues()),
//!     Outcome::Found { findings, .. } => println!("{} achados", findings.len()),
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod archive;
mod budget;
mod bytecode;
pub mod cache;
mod coverage;
mod error;
mod hidden;
mod huffman;
mod inflate;
mod model;
pub mod pack;
mod pool;
pub mod rules;
pub mod scan;

pub use error::{Error, SecurityErrorCode};
pub use model::{
    Finding, IssueKind, JarHashes, JarReport, Level, Origin, Outcome, Reading, ScanIssue,
};
pub use rules::SignatureList;
pub use scan::{ScanLimits, scan_jar_bytes};
