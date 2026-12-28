//! Descompactação, com o que ela custa descontado do limite do jar.
//!
//! O decodificador é próprio por causa do custo: cada bloco comprimido traz tabelas para montar, e
//! um bloco vazio de 12 bytes custa tanto quanto milhares de bytes de conteúdo. As bibliotecas não
//! dizem quantos blocos passaram, e contar só bytes deixava um jar de 1 MB ocupar o app por minutos
//! (ADR-0301). Aceita e recusa o mesmo que a zlib, que é a que o Java usa.

use crate::archive::{DEFLATED, Data, STORED, has_end};
use crate::budget::{Budget, Stop};
use crate::huffman::{Bits, Codes, FIXED_LENGTHS, Fit, distance_of, length_of};
use crate::model::IssueKind;

/// Até onde uma repetição pode voltar.
const WINDOW: usize = 32 * 1024;
/// Quanto sai por vez.
const CHUNK: usize = 64 * 1024;
/// Até onde encher a janela antes de entregar.
const FULL: usize = WINDOW + CHUNK;
/// Quantos bytes bastam para saber o que um arquivo é.
const SNIFF: usize = 8;
/// A maior repetição, mais o que a cópia de 16 em 16 bytes passa do fim.
const SLACK: usize = 258 + COPY;
const COPY: usize = 16;
/// O que custa montar as tabelas de um bloco, em bytes descompactados.
const WORK_PER_TABLES: usize = 1024;
/// O que custa um bloco sem tabelas.
const WORK_PER_BLOCK: usize = 16;
/// O que custa um byte comprimido: decifrar os códigos demora mais que copiar o que se repete.
const WORK_PER_PACKED_BYTE: usize = 2;
/// O máximo de bytes lidos de uma vez, no todo ou em parte: um número de 16 bits. Se resta menos que
/// isso da entrada, o defeito pode ser só a falta do resto.
const LONGEST_READ: usize = 3;

/// Por que o conteúdo não saiu inteiro. O que já saiu continua valendo: o Java 21 recusa o arquivo
/// inteiro, mas outro leitor pode parar antes do defeito, e olhar custa pouco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trouble {
    Broken,
    Stop(Stop),
}

impl From<Stop> for Trouble {
    fn from(stop: Stop) -> Self {
        Self::Stop(stop)
    }
}

/// Um só para o jar inteiro: a memória dele é aproveitada de um arquivo para outro.
pub(crate) struct Inflater {
    /// Os últimos 32 KB que saíram, e o que está saindo.
    window: Vec<u8>,
    literals: Codes,
    distances: Codes,
    fixed: [Codes; 2],
}

/// O que saiu de um arquivo.
#[derive(Debug)]
pub(crate) struct Content<'b> {
    /// Vazio se não foi guardado.
    pub(crate) bytes: &'b [u8],
    /// Não foi guardado, e tem a marca do fim de um zip em algum lugar.
    pub(crate) may_hide_zip: bool,
    /// O conteúdo acaba exatamente onde o jar diz: não há nada entre ele e o arquivo seguinte.
    pub(crate) exact: bool,
    /// A compressão não acabou: faltou entrada.
    pub(crate) cut: bool,
    pub(crate) trouble: Option<Trouble>,
}

/// Olha os primeiros bytes de um arquivo e diz se ele interessa inteiro.
type Choose<'c> = &'c mut dyn FnMut(&[u8]) -> bool;

/// Onde a leitura de um arquivo está.
struct Run<'a, 'o> {
    bits: Bits<'a>,
    choose: Option<Choose<'o>>,
    keep: bool,
    out: &'o mut Vec<u8>,
    /// Fim do que já saiu, na janela.
    at: usize,
    /// Até onde a janela já foi entregue.
    given: usize,
    /// Quanto da entrada já foi descontado.
    charged: usize,
    may_hide_zip: bool,
}

impl Inflater {
    pub(crate) fn new() -> Self {
        let (literals, distances) = FIXED_LENGTHS;
        let codes = |lengths: &[u8]| {
            let mut codes = Codes::new();
            codes.build(lengths);
            codes
        };
        Self {
            window: vec![0; FULL + SLACK],
            literals: Codes::new(),
            distances: Codes::new(),
            fixed: [codes(&literals), codes(&distances)],
        }
    }

    /// Lê um arquivo até o fim. `choose` recebe o começo dele, até 8 bytes, e decide se o conteúdo é
    /// guardado: sem compressão, é um pedaço do próprio jar; com, vai para `buffer`.
    pub(crate) fn read<'b>(
        &mut self,
        data: Data<'b>,
        method: u16,
        budget: &mut Budget<'_>,
        buffer: &'b mut Vec<u8>,
        choose: Choose<'_>,
    ) -> Content<'b> {
        buffer.clear();
        if method == STORED {
            return stored(data, budget, choose);
        }
        let mut run = Run {
            bits: Bits::new(data.bytes),
            choose: Some(choose),
            keep: false,
            out: buffer,
            at: 0,
            given: 0,
            charged: 0,
            may_hide_zip: false,
        };
        let result = if method == DEFLATED {
            let result = self.blocks(&mut run, budget);
            // O que saiu antes do defeito também é entregue.
            self.give(&mut run, budget).and(result)
        } else {
            Err(Trouble::Broken)
        };
        let may_hide_zip = run.may_hide_zip;
        let left = data.bytes.len() - run.bits.consumed();
        let exact = result.is_ok() && !data.truncated && left == 0;
        Content {
            bytes: buffer,
            may_hide_zip,
            exact,
            cut: result == Err(Trouble::Broken) && !data.truncated && left < LONGEST_READ,
            trouble: result.err(),
        }
    }

    fn blocks(&mut self, run: &mut Run<'_, '_>, budget: &mut Budget<'_>) -> Result<(), Trouble> {
        loop {
            let last = run.bits.take(1).ok_or(Trouble::Broken)? == 1;
            let kind = run.bits.take(2).ok_or(Trouble::Broken)?;
            budget.work(match kind {
                2 => WORK_PER_TABLES,
                _ => WORK_PER_BLOCK,
            })?;
            match kind {
                0 => self.stored(run, budget)?,
                1 => self.symbols(run, true, budget)?,
                2 => {
                    self.read_tables(&mut run.bits).ok_or(Trouble::Broken)?;
                    self.symbols(run, false, budget)?;
                }
                _ => return Err(Trouble::Broken),
            }
            if last {
                return Ok(());
            }
        }
    }

    /// Um bloco sem compressão.
    fn stored(&mut self, run: &mut Run<'_, '_>, budget: &mut Budget<'_>) -> Result<(), Trouble> {
        run.bits.align();
        let length = run.bits.take(16).ok_or(Trouble::Broken)?;
        let check = run.bits.take(16).ok_or(Trouble::Broken)?;
        if length != check ^ 0xFFFF {
            return Err(Trouble::Broken);
        }
        let mut left = usize::try_from(length).unwrap_or(0);
        while left > 0 {
            self.make_room(run, budget)?;
            let room = (FULL - run.at).min(left);
            let piece = run.bits.bytes(room);
            if piece.is_empty() {
                return Err(Trouble::Broken);
            }
            let end = run.at + piece.len();
            if let Some(space) = self.window.get_mut(run.at..end) {
                space.copy_from_slice(piece);
            }
            run.at = end;
            left -= piece.len();
        }
        Ok(())
    }

    /// As tabelas de um bloco.
    fn read_tables(&mut self, bits: &mut Bits<'_>) -> Option<()> {
        const ORDER: [usize; 19] = [
            16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
        ];
        let number = |bits: &mut Bits<'_>, size, base| {
            let value = usize::try_from(bits.take(size)?).ok()?;
            Some(value + base)
        };
        let literals = number(bits, 5, 257)?;
        let distances = number(bits, 5, 1)?;
        let sizes = number(bits, 4, 4)?;
        if literals > 286 || distances > 30 {
            return None;
        }
        let mut lengths = [0u8; 286 + 30];
        for at in ORDER.iter().take(sizes) {
            *lengths.get_mut(*at)? = u8::try_from(bits.take(3)?).ok()?;
        }
        // As tabelas são guardadas comprimidas por outra tabela, que usa este lugar por um momento.
        if self.literals.build(lengths.get(..19)?) != Fit::Whole {
            return None;
        }
        lengths.fill(0);
        let total = literals + distances;
        let mut at = 0;
        while at < total {
            let symbol = self.literals.decode(bits)?;
            let (value, times) = match symbol {
                16 => (*lengths.get(at.checked_sub(1)?)?, number(bits, 2, 3)?),
                17 => (0, number(bits, 3, 3)?),
                18 => (0, number(bits, 7, 11)?),
                length => (u8::try_from(length).ok()?, 1),
            };
            lengths
                .get_mut(at..at + times)
                .filter(|_| at + times <= total)?
                .fill(value);
            at += times;
        }
        // Sem o código do fim, o bloco não acabaria.
        if *lengths.get(256)? == 0 {
            return None;
        }
        let usable = |fit| matches!(fit, Fit::Whole | Fit::Single);
        let distances = self.distances.build(lengths.get(literals..total)?);
        (usable(self.literals.build(lengths.get(..literals)?))
            && (usable(distances) || distances == Fit::Empty))
            .then_some(())
    }

    /// O conteúdo de um bloco.
    fn symbols(
        &mut self,
        run: &mut Run<'_, '_>,
        fixed: bool,
        budget: &mut Budget<'_>,
    ) -> Result<(), Trouble> {
        loop {
            self.make_room(run, budget)?;
            let [fixed_literals, fixed_distances] = &self.fixed;
            let (literals, distances) = if fixed {
                (fixed_literals, fixed_distances)
            } else {
                (&self.literals, &self.distances)
            };
            let window = &mut self.window;
            if fill(window, run, literals, distances).ok_or(Trouble::Broken)? {
                return Ok(());
            }
        }
    }

    /// Entrega o que a janela tem, se ela encheu.
    fn make_room(&mut self, run: &mut Run<'_, '_>, budget: &mut Budget<'_>) -> Result<(), Trouble> {
        if run.at >= FULL {
            self.give(run, budget)?;
            self.window.copy_within(run.at - WINDOW..run.at, 0);
            run.at = WINDOW;
            run.given = WINDOW;
        }
        Ok(())
    }

    /// Entrega e desconta o que saiu desde a última vez.
    fn give(&self, run: &mut Run<'_, '_>, budget: &mut Budget<'_>) -> Result<(), Trouble> {
        let consumed = run.bits.consumed();
        let fresh = self.window.get(run.given..run.at).unwrap_or_default();
        let packed = consumed - run.charged;
        budget.work(fresh.len() + packed * WORK_PER_PACKED_BYTE)?;
        run.charged = consumed;
        if let Some(choose) = run.choose.take() {
            run.keep = choose(start_of(fresh));
        }
        if run.keep {
            let allowed = budget.unpack(fresh.len());
            run.out.extend(fresh.iter().take(allowed));
            if allowed < fresh.len() {
                return Err(Trouble::Stop(Stop::Limit(IssueKind::SizeLimit)));
            }
        } else {
            // A marca pode ter começado na entrega anterior.
            let from = run.given.saturating_sub(3);
            run.may_hide_zip |= has_end(self.window.get(from..run.at).unwrap_or_default());
        }
        run.given = run.at;
        Ok(())
    }
}

fn start_of(content: &[u8]) -> &[u8] {
    content.get(..SNIFF).unwrap_or(content)
}

/// Um arquivo sem compressão.
fn stored<'b>(data: Data<'b>, budget: &mut Budget<'_>, choose: Choose<'_>) -> Content<'b> {
    let stopped = |stop| Content {
        bytes: &[],
        may_hide_zip: false,
        exact: false,
        cut: false,
        trouble: Some(Trouble::Stop(stop)),
    };
    let broken = data.truncated.then_some(Trouble::Broken);
    if !choose(start_of(data.bytes)) {
        if let Err(stop) = budget.work(data.bytes.len()) {
            return stopped(stop);
        }
        return Content {
            bytes: &[],
            may_hide_zip: has_end(data.bytes),
            exact: !data.truncated,
            cut: false,
            trouble: broken,
        };
    }
    let allowed = budget.unpack(data.bytes.len());
    let size_limit = Trouble::Stop(Stop::Limit(IssueKind::SizeLimit));
    Content {
        bytes: data.bytes.get(..allowed).unwrap_or_default(),
        may_hide_zip: false,
        exact: !data.truncated,
        cut: false,
        trouble: if allowed < data.bytes.len() {
            Some(size_limit)
        } else {
            broken
        },
    }
}

/// Decodifica até a janela encher, e devolve `false`, ou até o fim do bloco, e devolve `true`.
/// `None`: defeito.
fn fill(
    window: &mut [u8],
    run: &mut Run<'_, '_>,
    literals: &Codes,
    distances: &Codes,
) -> Option<bool> {
    let mut bits = run.bits;
    let mut at = run.at;
    let ended = loop {
        if at >= FULL {
            break Some(false);
        }
        bits.refill();
        let Some(symbol) = literals.decode(&mut bits) else {
            break None;
        };
        if let Ok(byte) = u8::try_from(symbol) {
            *window.get_mut(at)? = byte;
            at += 1;
            continue;
        }
        if symbol == 256 {
            break Some(true);
        }
        let repeat = (|| {
            let length = length_of(symbol, &mut bits)?;
            let distance = distance_of(distances.decode(&mut bits)?, &mut bits)?;
            Some((length, at.checked_sub(distance)?))
        })();
        let Some((length, from)) = repeat else {
            break None;
        };
        repeat_from(window, from, at, length)?;
        at += length;
    };
    run.bits = bits;
    run.at = at;
    ended
}

/// Repete em `to` os `length` bytes que começam em `from`. Os dois trechos podem se sobrepor.
fn repeat_from(window: &mut [u8], from: usize, to: usize, length: usize) -> Option<()> {
    let distance = to - from;
    if distance >= COPY {
        for step in (0..length).step_by(COPY) {
            let piece: [u8; COPY] = window
                .get(from + step..from + step + COPY)?
                .try_into()
                .ok()?;
            window
                .get_mut(to + step..to + step + COPY)?
                .copy_from_slice(&piece);
        }
    } else if distance == 1 {
        let byte = *window.get(from)?;
        window.get_mut(to..to + length)?.fill(byte);
    } else {
        for step in 0..length {
            *window.get_mut(to + step)? = *window.get(from + step)?;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::Mutex;

    use flate2::write::DeflateEncoder;
    use flate2::{Compression, Decompress, FlushDecompress, Status};
    use proptest::prelude::*;
    use warden_core::CancellationToken;

    use super::*;
    use crate::budget::Turn;
    use crate::scan::ScanLimits;

    fn inflate(input: &[u8], limits: &ScanLimits) -> (Vec<u8>, Option<Trouble>) {
        let (cancel, heavy) = (CancellationToken::new(), Mutex::new(()));
        let mut budget = Budget::new(limits, 0, &cancel, Turn::new(&heavy));
        let data = Data {
            bytes: input,
            at: 0,
            truncated: false,
            marked: true,
        };
        let mut out = Vec::new();
        let content = Inflater::new().read(data, DEFLATED, &mut budget, &mut out, &mut |_| true);
        let trouble = content.trouble;
        (out, trouble)
    }

    /// O que a zlib faz com a mesma entrada: o que saiu, e se acabou bem.
    fn zlib(input: &[u8]) -> (Vec<u8>, bool) {
        let mut state = Decompress::new(false);
        let mut out = Vec::new();
        loop {
            let from = usize::try_from(state.total_in()).expect("posição");
            out.reserve(CHUNK);
            let before = (state.total_in(), state.total_out());
            match state.decompress_vec(&input[from..], &mut out, FlushDecompress::None) {
                Ok(Status::StreamEnd) => return (out, true),
                Ok(_) if before != (state.total_in(), state.total_out()) => {}
                _ => return (out, false),
            }
        }
    }

    fn deflate(content: &[u8], level: u32) -> Vec<u8> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(level));
        encoder.write_all(content).expect("comprimir");
        encoder.finish().expect("comprimir")
    }

    /// Conteúdo que usa de tudo: texto que se repete de perto e de longe, e ruído.
    fn content(seed: u64, size: usize) -> Vec<u8> {
        let mut state = seed | 1;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state >> 40).expect("24 bits")
        };
        let mut out: Vec<u8> = Vec::with_capacity(size + 70_000);
        while out.len() < size {
            let length = 1 + next() % 600;
            match next() % 5 {
                0 => out.extend((0..length).map(|_| next().to_le_bytes()[0])),
                1 => out.extend(std::iter::repeat_n(next().to_le_bytes()[0], length)),
                2 => out.extend((0..length).map(|_| b'a' + next().to_le_bytes()[0] % 7)),
                _ if out.is_empty() => {}
                _ => {
                    let from = out.len() - 1 - next() % out.len().min(32_768);
                    let piece: Vec<u8> = out[from..].iter().take(length).copied().collect();
                    out.extend(piece);
                }
            }
        }
        out.truncate(size);
        out
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        #[test]
        fn sai_o_mesmo_que_entrou(seed in any::<u64>(), size in 0usize..300_000, level in 0u32..=9) {
            let content = content(seed, size);
            let packed = deflate(&content, level);
            let (out, trouble) = inflate(&packed, &ScanLimits::default());
            prop_assert_eq!(trouble, None);
            prop_assert!(out == content);
        }

        /// Com a entrada estragada, sai o mesmo que da zlib, e o defeito é o mesmo.
        #[test]
        fn estragado_e_recusado_como_na_zlib(
            seed in any::<u64>(),
            size in 1usize..3_000,
            level in 0u32..=9,
            flips in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..3),
            cut in proptest::option::of(any::<prop::sample::Index>()),
        ) {
            let mut packed = deflate(&content(seed, size), level);
            for (at, value) in flips {
                let at = at.index(packed.len());
                packed[at] = value;
            }
            if let Some(cut) = cut {
                packed.truncate(cut.index(packed.len()));
            }
            let (out, trouble) = inflate(&packed, &ScanLimits::default());
            let (expected, whole) = zlib(&packed);
            prop_assert_eq!(trouble, (!whole).then_some(Trouble::Broken));
            prop_assert!(out == expected, "{} e {}", out.len(), expected.len());
        }
    }

    /// Blocos comprimidos vazios: só tabelas, dois a cada 23 bytes.
    #[test]
    fn bloco_vazio_custa_as_tabelas_dele() {
        const TWO_BLOCKS: [u8; 23] = [
            0x04, 0xC0, 0x81, 0x08, 0x00, 0x00, 0x00, 0x00, 0x20, 0x7F, 0xEB, 0x43, 0x00, 0x1C,
            0x88, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF2, 0xB7, 0x3E,
        ];
        let (_, whole) = zlib(&[&TWO_BLOCKS.repeat(50)[..], &[3, 0]].concat());
        assert!(whole, "a zlib aceita");
        let limits = |blocks: usize| ScanLimits {
            max_work: u64::try_from(blocks * WORK_PER_TABLES).expect("u64"),
            ..ScanLimits::default()
        };
        let packed = [&TWO_BLOCKS.repeat(500)[..], &[3, 0]].concat();
        let limit = Trouble::Stop(Stop::Limit(IssueKind::WorkLimit));
        assert_eq!(inflate(&packed, &limits(900)).1, Some(limit));
        assert_eq!(inflate(&packed, &limits(1100)).1, None);
    }

    /// O que não interessa não é guardado, mas a marca do fim de um zip nele é vista em qualquer lugar,
    /// inclusive entre duas entregas.
    #[test]
    fn a_marca_de_zip_e_vista_no_que_nao_e_guardado() {
        let (cancel, heavy) = (CancellationToken::new(), Mutex::new(()));
        let limits = ScanLimits::default();
        let mut budget = Budget::new(&limits, 0, &cancel, Turn::new(&heavy));
        let mut look = |content: &[u8], method| {
            let packed = deflate(content, 6);
            let data = Data {
                bytes: if method == STORED { content } else { &packed },
                at: 0,
                truncated: false,
                marked: true,
            };
            let (mut seen, mut out) = (Vec::new(), Vec::new());
            let mut choose = |start: &[u8]| {
                seen = start.to_vec();
                false
            };
            let read = Inflater::new().read(data, method, &mut budget, &mut out, &mut choose);
            assert_eq!((read.bytes, read.trouble), (&[][..], None));
            let found = read.may_hide_zip;
            assert_eq!(seen, content[..content.len().min(8)]);
            found
        };
        for method in [STORED, DEFLATED] {
            for at in [0, 5, FULL - 3, FULL - 2, FULL, FULL + CHUNK - 1, 299_996] {
                let mut content = content(3, 300_000);
                assert!(!look(&content, method));
                content[at..at + 4].copy_from_slice(b"PK\x05\x06");
                assert!(look(&content, method), "{at}");
            }
            assert!(!look(b"PK\x05", method));
        }
    }
}
