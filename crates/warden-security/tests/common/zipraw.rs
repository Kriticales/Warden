//! Zips montados campo a campo, para o que nenhum programa grava.

/// O valor de 32 bits que manda olhar o de 64, no campo extra.
pub const SEE_64: u32 = u32::MAX;

fn short(value: usize) -> [u8; 2] {
    u16::try_from(value).expect("16 bits").to_le_bytes()
}

pub fn long(value: usize) -> u32 {
    u32::try_from(value).expect("32 bits")
}

/// Um arquivo, como o cabeçalho dele ou o diretório o descreve. O padrão é a verdade, sem compressão.
#[derive(Clone, Default)]
pub struct Member<'a> {
    pub name: &'a [u8],
    pub content: &'a [u8],
    pub flags: u16,
    pub crc: Option<u32>,
    pub packed: Option<u32>,
    pub size: Option<u32>,
    pub extra: Vec<u8>,
    /// Tamanho declarado do nome.
    pub name_size: Option<u16>,
    /// Tamanho declarado do campo extra.
    pub extra_size: Option<u16>,
}

impl<'a> Member<'a> {
    pub fn new(name: &'a str, content: &'a [u8]) -> Self {
        Self {
            name: name.as_bytes(),
            content,
            ..Self::default()
        }
    }

    /// Do método ao tamanho do campo extra: o que os dois cabeçalhos têm em comum.
    fn fields(&self) -> Vec<u8> {
        let real = long(self.content.len());
        let mut out = vec![20, 0];
        out.extend(self.flags.to_le_bytes());
        out.extend([0, 0, 0, 0, 0x21, 0]);
        let crc = self.crc.unwrap_or_else(|| crc32(self.content));
        for value in [crc, self.packed.unwrap_or(real), self.size.unwrap_or(real)] {
            out.extend(value.to_le_bytes());
        }
        let name = self.name_size.map(u16::to_le_bytes);
        out.extend(name.unwrap_or_else(|| short(self.name.len())));
        let extra = self.extra_size.map(u16::to_le_bytes);
        out.extend(extra.unwrap_or_else(|| short(self.extra.len())));
        out
    }

    /// O cabeçalho e o conteúdo.
    pub fn local(&self) -> Vec<u8> {
        [
            b"PK\x03\x04",
            self.fields().as_slice(),
            self.name,
            &self.extra,
            self.content,
        ]
        .concat()
    }

    /// O registro no diretório, com o arquivo em `offset`.
    pub fn listed(&self, offset: u32) -> Vec<u8> {
        [
            b"PK\x01\x02\x14\x00",
            self.fields().as_slice(),
            &[0; 10],
            &offset.to_le_bytes(),
            self.name,
            &self.extra,
        ]
        .concat()
    }
}

/// O CRC do zip: quem lê em sequência confere o do que não tem compressão.
pub fn crc32(bytes: &[u8]) -> u32 {
    let step = |crc: u32, _| (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
    let add = |crc: u32, byte: &u8| (0..8).fold(crc ^ u32::from(*byte), step);
    !bytes.iter().fold(u32::MAX, add)
}

/// Um campo extra: etiqueta, tamanho declarado e valores de 64 bits.
pub fn extra(tag: u16, size: u16, values: &[u64]) -> Vec<u8> {
    let mut out = [tag.to_le_bytes(), size.to_le_bytes()].concat();
    out.extend(values.iter().flat_map(|value| value.to_le_bytes()));
    out
}

/// Um campo do zip64 com o tamanho certo.
pub fn zip64(values: &[usize]) -> Vec<u8> {
    let wide: Vec<u64> = values.iter().map(|value| *value as u64).collect();
    let size = u16::try_from(values.len() * 8).expect("curto");
    extra(1, size, &wide)
}

/// Junta os arquivos, o diretório e o fim. O diretório diz começar em `offset`.
pub fn zip(files: &[u8], listed: &[Vec<u8>], offset: usize) -> Vec<u8> {
    let directory = listed.concat();
    let count = short(listed.len());
    let end = end(count, long(directory.len()), long(offset));
    [files, &directory, &end].concat()
}

pub fn end(count: [u8; 2], size: u32, offset: u32) -> Vec<u8> {
    let mut out = b"PK\x05\x06\0\0\0\0".to_vec();
    out.extend([count, count].concat());
    out.extend(size.to_le_bytes());
    out.extend(offset.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// O registro de fim de 64 bits, e o localizador que aponta para ele, em `at`.
pub fn end_64(count: usize, size: usize, offset: usize, at: usize) -> [Vec<u8>; 2] {
    let wide = |value: usize| (value as u64).to_le_bytes();
    let mut record = b"PK\x06\x06".to_vec();
    record.extend(wide(44));
    record.extend([45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    for value in [count, count, size, offset] {
        record.extend(wide(value));
    }
    let mut locator = b"PK\x06\x07\0\0\0\0".to_vec();
    locator.extend(wide(at));
    locator.extend([1, 0, 0, 0]);
    [record, locator]
}
