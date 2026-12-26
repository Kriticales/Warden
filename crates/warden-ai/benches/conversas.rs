//! A lista de conversas do Sensor Sculk, relida a cada passo da IA: 30 conversas de 2 MB.
//!
//! `cargo bench -p warden-ai`

#![allow(missing_docs, clippy::expect_used, clippy::unwrap_used)]

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use serde_json::json;
use warden_ai::conversation::{
    AiSymptom, ConversationOrigin, ConversationStore, PackSnapshot, new_conversation, new_id,
};
use warden_ai::providers::AiProvider;
use warden_ai::tools::AiPermissions;

const CONVERSATIONS: u64 = 30;
const BYTES: usize = 2_000_000;
/// Uma pergunta "a fundo".
const ROUNDS: usize = 8;

/// Um corpo como o que sai para o provedor: cada rodada repete o histórico, com trechos de log.
fn body(bytes: usize) -> String {
    let line =
        "[21:14:07] [Render thread/ERROR] [minecraft/Main]: Failed to load \"create:train\"\n";
    let text = line.repeat(20);
    let mut contents = Vec::new();
    while contents.len() * (text.len() + 200) < bytes {
        contents.push(json!({ "role": "user", "parts": [{ "functionResponse": {
            "name": "read_log", "response": { "itens": [{ "id": "log:1#L1", "texto": text }] }
        } }] }));
    }
    json!({ "contents": contents }).to_string()
}

fn conversas(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let store = ConversationStore::new(dir.path().to_path_buf());
    // As rodadas crescem (1, 2, … 8 partes) e somam o tamanho da conversa.
    let part = BYTES / (ROUNDS * (ROUNDS + 1) / 2);
    let bodies: Vec<String> = (1..=ROUNDS).map(|round| body(round * part)).collect();
    for at in 0..CONVERSATIONS {
        let mut conversation = new_conversation(
            new_id(),
            at,
            AiProvider::Gemini,
            "modelo".into(),
            AiPermissions::default(),
            AiSymptom::CrashInWorld,
            ConversationOrigin::PackOnly,
            None,
            PackSnapshot::default(),
        );
        for body in &bodies {
            conversation.record_round(at, body);
        }
        store.save(&conversation).unwrap();
    }
    let bytes: u64 = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .sum();

    let mut group = c.benchmark_group("conversas");
    group.sample_size(10);
    group.bench_function(
        format!("lista de {CONVERSATIONS} ({} MB)", bytes / 1_000_000),
        |b| {
            b.iter(|| black_box(store.list().unwrap()));
        },
    );
    group.finish();
}

criterion_group!(benches, conversas);
criterion_main!(benches);
