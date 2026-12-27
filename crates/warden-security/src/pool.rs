//! Leitura do constant pool de um `.class` (JVMS §4.4), sem recursão e sem copiar nada.
//!
//! É o que se lê de toda classe: os textos e as chamadas ficam ali, e só as classes que têm algo da
//! lista precisam das instruções (`cafebabe`). Também funciona em classes que o `cafebabe` recusa
//! por algum detalhe mais adiante no arquivo.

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Call<'a> {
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
                3 | 4 | 17 | 18 | 9 => (Entry::Other, 4),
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

    fn class_name(&self, index: u16) -> Option<&'a [u8]> {
        match self.get(index) {
            Entry::Class { name } => self.utf8(name),
            _ => None,
        }
    }

    /// Nome interno desta classe (`com/exemplo/Mod`).
    pub(crate) fn this_class(&self) -> Option<&'a [u8]> {
        self.class_name(u16_at(self.bytes, self.end + 2)?)
    }

    /// Os textos literais do código (inclusive os moldes de concatenação do Java 9+).
    pub(crate) fn texts(&self) -> impl Iterator<Item = &'a [u8]> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Text { value } => self.utf8(*value),
            _ => None,
        })
    }

    /// Os métodos que o código chama ou cita.
    pub(crate) fn calls(&self) -> impl Iterator<Item = Call<'a>> {
        self.entries.iter().filter_map(|entry| {
            let Entry::Method { class, signature } = entry else {
                return None;
            };
            let Entry::Signature { name, descriptor } = self.get(*signature) else {
                return None;
            };
            Some(Call {
                owner: self.class_name(*class)?,
                name: self.utf8(name)?,
                descriptor: self.utf8(descriptor)?,
            })
        })
    }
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
