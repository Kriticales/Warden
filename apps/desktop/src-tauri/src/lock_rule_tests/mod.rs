//! Testes da regra "a rede nunca segura a trava do pack" (ADR-0078; ARCHITECTURE §15).
//!
//! Medem a trava, e não o detector: a rede de um comando fica presa num servidor local
//! ([`gate::NetGate`]) e o pack tem de continuar livre para outra escrita e outra leitura.
//!
//! - [`gate`]: o servidor que prende, responde e conta os pedidos;
//! - [`templates`]: os três moldes de caso (usa rede, não usa rede, vai até o fim);
//! - [`support`]: o estado do app apontado para o portão e os packs dos casos;
//! - [`cases`]: um arquivo de casos por assunto.
//!
//! Cada caso usa um `AppState` novo, com os caches vazios: com cache vencido o Modrinth devolve
//! o guardado em até 1 s (ADR-0130), a trava sai sozinha e o caso passaria mesmo com o defeito.
//! Nenhum caso pula: sem o packwiz ou sem o Java, falha dizendo como preparar.

mod cases;
pub(crate) mod gate;
pub(crate) mod support;
mod templates;
