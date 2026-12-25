//! Redação de textos de uma linha com o mesmo perfil, como a leitura de uma config pela IA (até
//! 400 linhas por resposta) e os trechos dos achados.
//!
//! `cargo bench -p warden-diagnostics --bench redacao`

#![allow(missing_docs)]

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use warden_diagnostics::{RedactionProfile, Redactor};

fn redacao(c: &mut Criterion) {
    let profile = RedactionProfile::new()
        .with_username("Maria Silva")
        .with_player("Steve_BR")
        .with_computer_name("PC-DA-SALA");
    let mut group = c.benchmark_group("redação linha por linha");
    group.sample_size(10);
    for lines in [400_u32, 2000] {
        let texts: Vec<String> = (0..lines)
            .map(|line| format!("L{line}: spawnWeight{line} = {line} # de 0 a 100"))
            .collect();
        group.bench_function(format!("{lines} linhas"), |b| {
            b.iter(|| {
                // O redator nasce a cada pedido, como no app.
                let redactor = Redactor::new(profile.clone());
                for text in &texts {
                    black_box(redactor.redact(text));
                }
            });
        });
    }
    group.finish();
}

criterion_group!(benches, redacao);
criterion_main!(benches);
