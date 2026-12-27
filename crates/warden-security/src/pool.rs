//! Leitura do constant pool de um `.class` (JVMS §4.4), sem recursão e sem copiar nada.
//!
//! É o que se lê de toda classe: os textos e as chamadas ficam ali, e só as classes que têm algo da
//! lista precisam das instruções ([`crate::bytecode`]).

use std::borrow::Cow;

/// Entrada do pool; só o que interessa à lista.
#[derive(Debug, Clone, Copy)]
enum Entry {
    /// Texto cru: início e tamanho.
    Utf8 {
        start: usize,
        len: usize,
    },
    Class {
        name: u16,
    },
    Text {
        value: u16,
    },
    Integer(i32),
    Method {
        class: u16,
        signature: u16,
    },
    Signature {
        name: u16,
        descriptor: u16,
    },
    /// Outra entrada, ou nenhuma (o índice zero e o segundo de `long` e `double`).
    Other,
}

/// Um método citado: dono, nome e descritor.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Call<'a> {
    /// Índices dos três textos no pool. Duas citações do mesmo método têm os mesmos, e compará-los
    /// não depende do tamanho dos nomes.
    pub(crate) key: [u16; 3],
    pub(crate) owner: &'a [u8],
    pub(crate) name: &'a [u8],
    pub(crate) descriptor: &'a [u8],
}

/// O constant pool de uma classe.
#[derive(Debug)]
pub(crate) struct Pool<'a> {
    bytes: &'a [u8],
    entries: Vec<Entry>,
    /// Onde o pool termina (começam as flags de acesso).
    end: usize,
}

impl<'a> Pool<'a> {
    /// `None` se não é uma classe ou se o pool está malformado.
    pub(crate) fn parse(bytes: &'a [u8]) -> Option<Self> {
        if !bytes.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]) {
            return None;
        }
        let count = usize::from(u16_at(bytes, 8)?);
        let mut entries = Vec::with_capacity(count);
        entries.push(Entry::Other);
        let mut pos = 10;
        while entries.len() < count {
            let tag = *bytes.get(pos)?;
            let at = pos + 1;
            let (entry, size) = match tag {
                1 => {
                    let len = usize::from(u16_at(bytes, at)?);
                    let start = at + 2;
                    (Entry::Utf8 { start, len }, 2 + len)
                }
                3 => {
                    let value = u32_at(bytes, at)?.cast_signed();
                    (Entry::Integer(value), 4)
                }
                4 | 9 | 17 | 18 => (Entry::Other, 4),
                5 | 6 => (Entry::Other, 8),
                7 => {
                    let name = u16_at(bytes, at)?;
                    (Entry::Class { name }, 2)
                }
                8 => {
                    let value = u16_at(bytes, at)?;
                    (Entry::Text { value }, 2)
                }
                10 | 11 => {
                    let class = u16_at(bytes, at)?;
                    let signature = u16_at(bytes, at + 2)?;
                    (Entry::Method { class, signature }, 4)
                }
                12 => {
                    let name = u16_at(bytes, at)?;
                    let descriptor = u16_at(bytes, at + 2)?;
                    (Entry::Signature { name, descriptor }, 4)
                }
                15 => (Entry::Other, 3),
                16 | 19 | 20 => (Entry::Other, 2),
                _ => return None,
            };
            pos = at + size;
            if pos > bytes.len() {
                return None;
            }
            entries.push(entry);
            if matches!(tag, 5 | 6) {
                entries.push(Entry::Other);
            }
        }
        Some(Self {
            bytes,
            entries,
            end: pos,
        })
    }

    pub(crate) fn end(&self) -> usize {
        self.end
    }

    fn get(&self, index: u16) -> Entry {
        self.entries
            .get(usize::from(index))
            .copied()
            .unwrap_or(Entry::Other)
    }

    /// O texto cru de uma entrada `Utf8`.
    pub(crate) fn utf8(&self, index: u16) -> Option<&'a [u8]> {
        match self.get(index) {
            Entry::Utf8 { start, len } => self.bytes.get(start..start + len),
            _ => None,
        }
    }

    /// O índice do nome de uma entrada `Class`.
    fn class_name(&self, index: u16) -> Option<u16> {
        match self.get(index) {
            Entry::Class { name } => Some(name),
            _ => None,
        }
    }

    /// Nome interno desta classe (`com/exemplo/Mod`).
    pub(crate) fn this_class(&self) -> Option<&'a [u8]> {
        self.utf8(self.class_name(u16_at(self.bytes, self.end + 2)?)?)
    }

    /// Os textos literais do código (inclusive os moldes de concatenação do Java 9+), cada conteúdo
    /// uma vez, com o índice dele. Milhares de constantes podem apontar para o mesmo.
    pub(crate) fn texts(&self) -> impl Iterator<Item = (u16, &'a [u8])> {
        let mut seen = vec![false; self.entries.len()];
        self.entries.iter().filter_map(move |entry| {
            let Entry::Text { value } = entry else {
                return None;
            };
            let seen = seen.get_mut(usize::from(*value))?;
            if std::mem::replace(seen, true) {
                return None;
            }
            Some((*value, self.utf8(*value)?))
        })
    }

    /// Os métodos que o código chama ou cita. Os repetidos vêm repetidos.
    pub(crate) fn calls(&self) -> impl Iterator<Item = Call<'a>> {
        self.entries.iter().filter_map(|entry| self.as_call(entry))
    }

    /// O método citado numa entrada.
    pub(crate) fn call(&self, index: u16) -> Option<Call<'a>> {
        self.as_call(&self.get(index))
    }

    fn as_call(&self, entry: &Entry) -> Option<Call<'a>> {
        let Entry::Method { class, signature } = entry else {
            return None;
        };
        let Entry::Signature { name, descriptor } = self.get(*signature) else {
            return None;
        };
        let owner = self.class_name(*class)?;
        Some(Call {
            key: [owner, name, descriptor],
            owner: self.utf8(owner)?,
            name: self.utf8(name)?,
            descriptor: self.utf8(descriptor)?,
        })
    }

    /// O índice do conteúdo de uma constante de texto.
    pub(crate) fn text(&self, index: u16) -> Option<u16> {
        match self.get(index) {
            Entry::Text { value } => Some(value),
            _ => None,
        }
    }

    pub(crate) fn integer(&self, index: u16) -> Option<i32> {
        match self.get(index) {
            Entry::Integer(value) => Some(value),
            _ => None,
        }
    }
}

/// O texto como a JVM o entende. Até a versão 47 ela aceita letras comuns gravadas em 2 ou 3 bytes,
/// o que esconderia qualquer texto de quem compara os bytes.
pub(crate) fn plain(text: &[u8]) -> Cow<'_, [u8]> {
    if !text.iter().any(|byte| matches!(byte, 0xC0 | 0xC1 | 0xE0)) {
        return Cow::Borrowed(text);
    }
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while let [first, after @ ..] = rest {
        rest = match (first, after) {
            (0xC0 | 0xC1, [second @ 0x80..=0xBF, after @ ..]) => {
                out.push((first & 1) << 6 | (second & 0x3F));
                after
            }
            // Três bytes para o que cabe em um ou dois.
            (0xE0, [second @ 0x80..=0x9F, third @ 0x80..=0xBF, after @ ..]) => {
                let code = u32::from(second & 0x1F) << 6 | u32::from(third & 0x3F);
                let letter = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
                out.extend(letter.encode_utf8(&mut [0; 4]).as_bytes());
                after
            }
            _ => {
                out.push(*first);
                after
            }
        };
    }
    Cow::Owned(out)
}

/// Inteiro de 2 bytes, do mais para o menos significativo.
pub(crate) fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let raw = bytes.get(at..at.checked_add(2)?)?;
    raw.try_into().ok().map(u16::from_be_bytes)
}

/// Inteiro de 4 bytes, do mais para o menos significativo.
pub(crate) fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let raw = bytes.get(at..at.checked_add(4)?)?;
    raw.try_into().ok().map(u32::from_be_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letras_alongadas_viram_comuns() {
        assert!(matches!(plain("olá ✦".as_bytes()), Cow::Borrowed(_)));
        assert_eq!(*plain(&[0xC1, 0xA1, b'b', 0xE0, 0x81, 0xA3]), *b"abc");
        assert_eq!(*plain(&[0xE0, 0x83, 0xA1]), *"á".as_bytes());
        // O zero é sempre gravado em dois bytes.
        assert_eq!(*plain(&[b'a', 0xC0, 0x80, b'b']), *b"a\0b");
        // De três bytes de verdade, e pedaços soltos, ficam como estão.
        assert_eq!(*plain("क".as_bytes()), *"क".as_bytes());
        assert_eq!(*plain(&[0xC0, b'a', 0xE0, 0x80]), [0xC0, b'a', 0xE0, 0x80]);
    }
}
