//! Leitura de `perf/<pack-id>.jsonl`, gravado pelo gancho da L-10. Cada linha é lida sozinha: a
//! estragada é pulada sem levar as outras (depois de uma gravação interrompida, o gancho começa
//! a seguinte numa linha nova). Linha com modo ou resultado que o app não conhece também é
//! pulada: nunca vale como teste normal.

use serde::Deserialize;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) enum Mode {
    Normal,
    Performance,
    AsPlayer,
    Server,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(super) enum Outcome {
    StoppedByUser,
    Crashed,
    ClosedNormally,
}

#[derive(Debug, Deserialize)]
pub(super) struct Profile {
    pub(super) id: String,
    pub(super) nome: Option<String>,
    pub(super) assinatura: Option<String>,
}

/// Parte da linha local usada na comparação. A v1 omitia o nome e os ticks.
#[derive(Debug, Deserialize)]
pub struct Line {
    pub(super) sessao: String,
    pub(super) modo: Mode,
    pub(super) carregou_ms: Option<u32>,
    pub(super) ram_pico_mb: Option<u32>,
    pub(super) tick_medio_ms: Option<f64>,
    pub(super) perfil: Profile,
    pub(super) computador: Option<String>,
    pub(super) arvore: Option<String>,
    pub(super) primeira_abertura: bool,
    pub(super) resultado: Outcome,
}

impl Line {
    /// Completa o nome ausente na v1 a partir dos perfis locais do pack.
    pub fn fill_name(&mut self, name: impl FnOnce(&str) -> Option<String>) {
        if self.perfil.nome.is_none() {
            self.perfil.nome = name(&self.perfil.id);
        }
    }
}

/// Lê da mais antiga para a mais nova. Arquivo ausente é histórico vazio. Erros de
/// disco são propagados, linhas estragadas ou desconhecidas são puladas.
pub fn read(path: &Path) -> io::Result<Vec<Line>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    parse(BufReader::new(file))
}

fn parse(mut input: impl BufRead) -> io::Result<Vec<Line>> {
    // Uma linha real tem menos de 1 KiB. Um arquivo corrompido pode perder todas as quebras.
    const MAX_LINE: u64 = 64 * 1024;
    let mut lines = Vec::new();
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        let size = input
            .by_ref()
            .take(MAX_LINE)
            .read_until(b'\n', &mut bytes)?;
        if size == 0 {
            break;
        }
        if size as u64 == MAX_LINE && !bytes.ends_with(b"\n") {
            input.skip_until(b'\n')?;
            continue;
        }
        if let Ok(line) = serde_json::from_slice::<Line>(&bytes)
            && !line.sessao.is_empty()
            && !line.perfil.id.is_empty()
            && line.perfil.assinatura.as_deref() != Some("")
            && line
                .tick_medio_ms
                .is_none_or(|ms| ms.is_finite() && ms >= 0.0)
        {
            lines.push(line);
        }
    }
    Ok(lines)
}
