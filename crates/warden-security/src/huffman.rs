//! Os códigos de Huffman da compressão deflate (RFC 1951) e os bits em que eles vêm.

/// Bits olhados de uma vez. Códigos mais longos são raros.
const FAST: u32 = 10;
const FAST_SIZE: usize = 1 << FAST;
const LONGEST: usize = 15;
const MOST_SYMBOLS: usize = 288;

/// Os códigos do bloco de tabelas fixas: literais e distâncias.
pub(crate) const FIXED_LENGTHS: ([u8; MOST_SYMBOLS], [u8; 32]) = {
    let mut literals = [8; MOST_SYMBOLS];
    let mut at = 144;
    while at < 280 {
        literals[at] = if at < 256 { 9 } else { 7 };
        at += 1;
    }
    (literals, [5; 32])
};

/// A entrada, bit a bit, do menos para o mais significativo.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bits<'a> {
    input: &'a [u8],
    /// O próximo byte a entrar em `held`.
    at: usize,
    held: u64,
    /// Quantos bits de `held` valem. Os de cima, se houver, são os próximos da entrada.
    count: u32,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            at: 0,
            held: 0,
            count: 0,
        }
    }

    /// Deixa pelo menos 48 bits, o bastante para uma repetição inteira, se a entrada tiver.
    #[inline]
    pub(crate) fn refill(&mut self) {
        if self.count >= 48 {
            return;
        }
        if let Some(next) = self.input.get(self.at..).and_then(<[u8]>::first_chunk) {
            self.held |= u64::from_le_bytes(*next) << self.count;
            let whole = (63 - self.count) / 8;
            self.at += usize::try_from(whole).unwrap_or(0);
            self.count += whole * 8;
            return;
        }
        while self.count <= 56
            && let Some(byte) = self.input.get(self.at)
        {
            self.held |= u64::from(*byte) << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    #[inline]
    fn skip(&mut self, count: u32) -> Option<()> {
        self.count = self.count.checked_sub(count)?;
        self.held >>= count;
        Some(())
    }

    /// Um número de até 16 bits; `None` se a entrada acabou.
    #[inline]
    pub(crate) fn take(&mut self, count: u32) -> Option<u32> {
        if self.count < count {
            self.refill();
        }
        let value = self.low() & ((1 << count) - 1);
        self.skip(count)?;
        Some(value)
    }

    #[inline]
    fn low(&self) -> u32 {
        let [a, b, c, d, ..] = self.held.to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    /// Joga fora o resto do byte.
    pub(crate) fn align(&mut self) {
        self.at = self.consumed();
        self.held = 0;
        self.count = 0;
    }

    /// Até `count` bytes inteiros; só depois de [`Self::align`] e de múltiplos de 8 bits.
    pub(crate) fn bytes(&mut self, count: usize) -> &'a [u8] {
        self.align();
        let rest = self.input.get(self.at..).unwrap_or_default();
        let piece = rest.get(..count).unwrap_or(rest);
        self.at += piece.len();
        piece
    }

    /// Quantos bytes da entrada já foram usados, no todo ou em parte.
    pub(crate) fn consumed(&self) -> usize {
        self.at - usize::try_from(self.count / 8).unwrap_or(0)
    }
}

/// Quanto dos códigos possíveis uma tabela usa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fit {
    Whole,
    /// Um código só, de um bit. É a única tabela incompleta que a zlib aceita.
    Single,
    Empty,
    /// Sobram códigos, ou faltam.
    Invalid,
}

/// Uma tabela de códigos.
#[derive(Debug)]
pub(crate) struct Codes {
    /// Pelos próximos bits: o símbolo, e nos 4 de baixo o tamanho do código. Zero: código mais longo
    /// ou que não existe.
    fast: Vec<u16>,
    /// Por tamanho: o primeiro código depois dos deste tamanho, alinhado em 15 bits.
    limit: [u32; LONGEST + 1],
    /// Por tamanho: o primeiro código, e onde o símbolo dele está em `symbols`.
    first: [(u32, u32); LONGEST + 1],
    symbols: [u16; MOST_SYMBOLS],
}

impl Codes {
    pub(crate) fn new() -> Self {
        Self {
            fast: vec![0; FAST_SIZE],
            limit: [0; LONGEST + 1],
            first: [(0, 0); LONGEST + 1],
            symbols: [0; MOST_SYMBOLS],
        }
    }

    /// Monta a tabela a partir do tamanho do código de cada símbolo (zero: não tem).
    pub(crate) fn build(&mut self, lengths: &[u8]) -> Fit {
        self.fast.fill(0);
        self.limit.fill(0);
        let mut count = [0u32; LONGEST + 1];
        for length in lengths {
            if let Some(count) = count.get_mut(usize::from(*length)) {
                *count += 1;
            }
        }
        count[0] = 0;

        let (mut code, mut index, mut used) = (0u32, 0u32, 0u32);
        for (length, count) in (0u32..).zip(count).skip(1) {
            code <<= 1;
            let at = usize::try_from(length).unwrap_or(0);
            let align = 15 - length;
            if let (Some(first), Some(limit)) = (self.first.get_mut(at), self.limit.get_mut(at)) {
                *first = (code, index);
                *limit = (code + count) << align;
            }
            code += count;
            index += count;
            used += count << align;
        }
        if used > 1 << LONGEST {
            return Fit::Invalid;
        }

        let mut next = self.first;
        for (symbol, length) in (0u16..).zip(lengths) {
            let Some((code, index)) = next.get_mut(usize::from(*length)).filter(|_| *length > 0)
            else {
                continue;
            };
            let at = usize::try_from(*index).unwrap_or(0);
            if let Some(slot) = self.symbols.get_mut(at) {
                *slot = symbol;
            }
            let bits = u32::from(*length);
            if bits <= FAST {
                let entry = symbol << 4 | u16::from(*length);
                let from = usize::try_from(code.reverse_bits() >> (32 - bits)).unwrap_or(0);
                for slot in self.fast.iter_mut().skip(from).step_by(1 << bits) {
                    *slot = entry;
                }
            }
            *code += 1;
            *index += 1;
        }
        match (used, index) {
            (_, 0) => Fit::Empty,
            (used, _) if used == 1 << LONGEST => Fit::Whole,
            (used, 1) if used == 1 << (LONGEST - 1) => Fit::Single,
            _ => Fit::Invalid,
        }
    }

    /// O próximo símbolo; `None` se a entrada acabou ou o código não existe.
    #[inline]
    pub(crate) fn decode(&self, bits: &mut Bits<'_>) -> Option<u16> {
        if bits.count < 15 {
            bits.refill();
        }
        let low = bits.low();
        let entry = *self.fast.get(usize::try_from(low).ok()? % FAST_SIZE)?;
        if entry != 0 {
            bits.skip(u32::from(entry & 15))?;
            return Some(entry >> 4);
        }
        let code = low.reverse_bits() >> 17;
        let (length, ((first, index), _)) = (0u32..)
            .zip(self.first.iter().zip(&self.limit))
            .skip(11)
            .find(|(_, (_, limit))| code < **limit)?;
        bits.skip(length)?;
        let at = index + (code >> (15 - length)) - first;
        self.symbols.get(usize::try_from(at).ok()?).copied()
    }
}

/// O tamanho de uma repetição.
#[inline]
pub(crate) fn length_of(symbol: u16, bits: &mut Bits<'_>) -> Option<usize> {
    let index = symbol.checked_sub(257)?;
    let base = match index {
        0..8 => return Some(usize::from(index) + 3),
        28 => return Some(258),
        29.. => return None,
        _ => index,
    };
    let extra = u32::from(base / 4 - 1);
    let start = usize::from(4 + base % 4) << extra;
    Some(start + 3 + usize::try_from(bits.take(extra)?).ok()?)
}

/// A distância de uma repetição.
#[inline]
pub(crate) fn distance_of(symbol: u16, bits: &mut Bits<'_>) -> Option<usize> {
    match symbol {
        0..4 => Some(usize::from(symbol) + 1),
        30.. => None,
        _ => {
            let extra = u32::from(symbol / 2 - 1);
            let start = usize::from(2 + symbol % 2) << extra;
            Some(start + 1 + usize::try_from(bits.take(extra)?).ok()?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_bits_saem_do_menos_para_o_mais_significativo() {
        let mut bits = Bits::new(&[0b1010_0110, 0xFF, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(bits.take(3), Some(0b110));
        assert_eq!(bits.take(5), Some(0b10100));
        assert_eq!(bits.consumed(), 1);
        assert_eq!(bits.take(1), Some(1));
        assert_eq!(bits.consumed(), 2);
        assert_eq!(bits.bytes(3), [1, 2, 3]);
        assert_eq!(bits.take(16), Some(0x0504));
        assert_eq!(bits.bytes(100), [6, 7, 8, 9]);
        assert_eq!(bits.take(1), None);
    }

    #[test]
    fn so_a_tabela_completa_ou_de_um_codigo_serve() {
        let mut codes = Codes::new();
        assert_eq!(codes.build(&[1, 2, 3, 3]), Fit::Whole);
        assert_eq!(codes.build(&[0, 1]), Fit::Single);
        assert_eq!(codes.build(&[0, 0]), Fit::Empty);
        assert_eq!(codes.build(&[0, 2]), Fit::Invalid);
        assert_eq!(codes.build(&[2, 2, 2]), Fit::Invalid);
        assert_eq!(codes.build(&[1, 1, 1]), Fit::Invalid);
    }

    #[test]
    fn codigos_longos_sao_achados() {
        // Um código de cada tamanho, e dois do maior: 0, 10, 110...
        let mut lengths: Vec<u8> = (1..=15).collect();
        lengths.push(15);
        let mut codes = Codes::new();
        assert_eq!(codes.build(&lengths), Fit::Whole);
        // Doze bits um e um zero: o 13º código. Depois, quinze bits um: o último.
        let mut bits = Bits::new(&[0xFF, 0b1110_1111, 0xFF, 0x0F]);
        assert_eq!(codes.decode(&mut bits), Some(12));
        assert_eq!(codes.decode(&mut bits), Some(15));
        assert_eq!(codes.decode(&mut bits), Some(0));
        assert_eq!(codes.decode(&mut bits), Some(0));
    }

    #[test]
    fn tamanhos_e_distancias_da_norma() {
        let zeros = [0u8; 8];
        let ones = [0xFFu8; 8];
        let length = |symbol, input| length_of(symbol, &mut Bits::new(input));
        let distance = |symbol, input| distance_of(symbol, &mut Bits::new(input));
        for (symbol, low, high) in [
            (257, 3, 3),
            (264, 10, 10),
            (265, 11, 12),
            (269, 19, 22),
            (284, 227, 258),
            (285, 258, 258),
        ] {
            assert_eq!(length(symbol, &zeros), Some(low), "{symbol}");
            assert_eq!(length(symbol, &ones), Some(high), "{symbol}");
        }
        assert_eq!(length(286, &zeros), None);
        for (symbol, low, high) in [(0, 1, 1), (3, 4, 4), (4, 5, 6), (29, 24_577, 32_768)] {
            assert_eq!(distance(symbol, &zeros), Some(low), "{symbol}");
            assert_eq!(distance(symbol, &ones), Some(high), "{symbol}");
        }
        assert_eq!(distance(30, &zeros), None);
    }
}
