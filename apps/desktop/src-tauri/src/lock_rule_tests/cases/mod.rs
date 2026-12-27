//! Os casos da regra, um arquivo por assunto. Um caso é uma função que devolve
//! `Result<(), Failure>`; o teste dela só confere o resultado.
//!
//! O teste fica no `mod tests` do arquivo, um `#[tokio::test]` só com esta linha:
//! `super::funcao().await.unwrap();`. O teste da tabela ([`super::rules`]) confere que ele existe
//! e não está desligado.
//!
//! O caso cujo comando usa o packwiz começa por `support::packwiz(&state)`: sem o binário, falha
//! dizendo como preparar, e não com "não chegou à rede".
//!
//! Só existe uma busca do culpado por processo: um teste só pode iniciar uma.

pub(super) mod add_mods;
pub(super) mod ai_reads;
pub(super) mod already_compliant;
pub(super) mod change_version;
pub(super) mod exports;
pub(super) mod graph;
pub(super) mod initial_mods_and_link;
pub(super) mod list_and_details;
pub(super) mod maintenance;
pub(super) mod no_network;
pub(super) mod publish;
pub(super) mod server_pack;
pub(super) mod test_session;
pub(super) mod updates;

use std::sync::Arc;

use tempfile::TempDir;
use warden_ai::conversation::{
    AiSymptom, ConversationOrigin, ConversationStore, PackSnapshot, new_conversation,
};
use warden_ai::proposals::{Proposal, ProposalKind, ProposalState, ProposalSummary};
use warden_ai::providers::AiProvider;
use warden_ai::tools::AiPermissions;
use warden_core::PackId;

use super::gate::NetGate;
use super::support::{case_state, pack_with_mods};
use crate::state::AppState;

/// Um portão, um estado novo e um pack com `mods` mods do Modrinth sem jar.
async fn setup(mods: usize) -> (TempDir, NetGate, Arc<AppState>, PackId) {
    let dir = tempfile::tempdir().unwrap();
    let gate = NetGate::start().await;
    let state = case_state(dir.path(), &gate);
    let pack = pack_with_mods(&state, dir.path(), mods);
    (dir, gate, Arc::new(state), pack)
}

const CONVERSATION: &str = "01K7Q000000000000000000000";
const PROPOSAL: &str = "p1";

/// Grava a conversa [`CONVERSATION`] com a proposta [`PROPOSAL`] pendente.
fn save_proposal(state: &AppState, pack: PackId, change: ProposalKind) {
    let mut conversation = new_conversation(
        CONVERSATION.into(),
        0,
        AiProvider::Gemini,
        "modelo-de-teste".into(),
        AiPermissions::default(),
        AiSymptom::Other,
        ConversationOrigin::PackOnly,
        None,
        PackSnapshot::default(),
    );
    conversation.proposals.push(Proposal {
        id: PROPOSAL.into(),
        turn: 0,
        change,
        reason: "teste".into(),
        evidence: Vec::new(),
        summary: ProposalSummary::default(),
        state: ProposalState::Pending,
        created_at_ms: 0,
    });
    ConversationStore::new(state.paths.ai_dir(pack))
        .save(&conversation)
        .unwrap();
}
