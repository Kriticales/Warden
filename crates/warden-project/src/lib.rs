//! Crate `warden-project`.
//!
//! Serviço de domínio do pack: registro, criar e abrir, inventário, busca combinada,
//! adicionar, remover e atualizar.
//!
//! Esqueleto criado pela tarefa F0-01. O conteúdo vem das tarefas que o `docs/ROADMAP.md`
//! atribui a esta crate; a responsabilidade e os limites estão na ARCHITECTURE §3.

pub mod add;
pub mod annotations;
pub mod change_version;
pub mod config_places;
pub mod configs;
pub mod create;
pub mod dedup;
pub mod deps;
pub mod details;
mod error;
pub mod hygiene;
pub mod initial_mods;
pub mod inventory;
pub mod kits;
pub mod loader_version;
pub mod meta;
pub mod open;
pub mod optional;
pub mod orphans;
pub mod pin;
pub mod player_tools;
pub mod preserve;
pub mod registry;
pub mod remove;
pub mod search;
pub mod side;
pub mod transaction;
pub mod trash;
pub mod updates;
pub mod watch;

pub use error::{Error, ProjectErrorCode, Result};
