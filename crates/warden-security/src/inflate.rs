//! Descompactação, com o que sai descontado do limite do jar.

use flate2::{Decompress, FlushDecompress, Status};

use crate::archive::Data;
use crate::budget::{Budget, Stop};
use crate::model::IssueKind;

const STORED: u16 = 0;
const DEFLATED: u16 = 8;
/// Quanto sai por vez.
const CHUNK: usize = 64 * 1024;
/// Quanto entra por vez: há compressão válida que consome muito e não devolve nada.
const INPUT: usize = 256 * 1024;

/// Por que o conteúdo não saiu inteiro. O que já saiu continua valendo: o Java 21 recusa o arquivo
/// inteiro, mas outro leitor pode parar antes do defeito, e olhar custa pouco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trouble {
    Broken,
    Stop(Stop),
}

pub(crate) struct Inflater {
    /// Um só para o jar inteiro: criar um por arquivo custaria mais que ler 8 bytes.
    state: Decompress,
    chunk: Vec<u8>,
}

impl Inflater {
    pub(crate) fn new() -> Self {
        Self {
            state: Decompress::new(false),
            chunk: vec![0; CHUNK],
        }
    }

    /// Os primeiros `count` bytes do conteúdo, ou menos se ele for menor ou ilegível.
    pub(crate) fn start(
        &mut self,
        data: Data<'_>,
        method: u16,
        count: usize,
        budget: &mut Budget<'_>,
    ) -> Result<Vec<u8>, Trouble> {
        let mut out = Vec::new();
        match self.run(data, method, count, budget, &mut out) {
            Err(Trouble::Broken) if out.is_empty() => Err(Trouble::Broken),
            Err(Trouble::Stop(stop)) => Err(Trouble::Stop(stop)),
            _ => Ok(out),
        }
    }

    /// O conteúdo inteiro. Sem compressão, é um pedaço do próprio jar; com, vai para `buffer`.
    pub(crate) fn all<'b>(
        &mut self,
        data: Data<'b>,
        method: u16,
        budget: &mut Budget<'_>,
        buffer: &'b mut Vec<u8>,
    ) -> (&'b [u8], Option<Trouble>) {
        buffer.clear();
        if method == STORED {
            let allowed = budget.unpack(data.bytes.len());
            let bytes = data.bytes.get(..allowed).unwrap_or_default();
            let trouble = if allowed < data.bytes.len() {
                Some(Trouble::Stop(Stop::Limit(IssueKind::SizeLimit)))
            } else {
                data.truncated.then_some(Trouble::Broken)
            };
            return (bytes, trouble);
        }
        let result = self.run(data, method, usize::MAX, budget, buffer);
        (buffer, result.err())
    }

    fn run(
        &mut self,
        data: Data<'_>,
        method: u16,
        count: usize,
        budget: &mut Budget<'_>,
        out: &mut Vec<u8>,
    ) -> Result<(), Trouble> {
        if method == STORED {
            out.extend(data.bytes.iter().take(count));
            return Ok(());
        }
        if method != DEFLATED {
            return Err(Trouble::Broken);
        }
        self.state.reset(false);
        let mut rest = data.bytes;
        loop {
            let wanted = CHUNK.min(count - out.len());
            if wanted == 0 {
                return Ok(());
            }
            let input = rest.get(..INPUT).unwrap_or(rest);
            let space = self.chunk.get_mut(..wanted).unwrap_or_default();
            let before = (self.state.total_in(), self.state.total_out());
            let status = self.state.decompress(input, space, FlushDecompress::None);
            let progress = |total: u64, before: u64| usize::try_from(total - before).unwrap_or(0);
            let consumed = progress(self.state.total_in(), before.0);
            let produced = progress(self.state.total_out(), before.1);

            budget.work(consumed + produced).map_err(Trouble::Stop)?;
            let allowed = budget.unpack(produced);
            out.extend(self.chunk.iter().take(allowed));
            if allowed < produced {
                return Err(Trouble::Stop(Stop::Limit(IssueKind::SizeLimit)));
            }
            rest = rest.get(consumed..).unwrap_or_default();
            match status {
                Ok(Status::StreamEnd) => return Ok(()),
                Ok(_) if consumed + produced > 0 => {}
                // Defeito, ou acabou antes do fim.
                _ => return Err(Trouble::Broken),
            }
        }
    }
}
