//! Os arquivos de um jar, achados como os carregadores de mods os acham (ADR-0301).
//!
//! A crate `zip` acredita no que o fim do arquivo declara: onde o diretório começa e quantos
//! arquivos tem. O Java ignora os dois: o diretório é o que vem logo antes do fim, e a contagem é
//! refeita. Trocar 2 bytes bastava para um arquivo existir para o Java e não para nós. E "o Java" são
//! vários leitores, que não escolhem sempre o mesmo fim: aqui vale a união do que eles veem.
//!
//! Também não se confere o que o Java não confere: CRC, tamanho declarado e a marca de cifrado
//! (um jar com essa marca nem abre no Java).

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::LazyLock;

use regex::bytes::Regex;

const LOCAL: &[u8] = b"PK\x03\x04";
const CENTRAL: &[u8] = b"PK\x01\x02";
const END: &[u8] = b"PK\x05\x06";
const END_64: &[u8] = b"PK\x06\x06";
const END_64_LOCATOR: &[u8] = b"PK\x06\x07";

pub(crate) const STORED: u16 = 0;
pub(crate) const DEFLATED: u16 = 8;

const LOCAL_SIZE: usize = 30;
const CENTRAL_SIZE: usize = 46;
const END_SIZE: usize = 22;
const LOCATOR_SIZE: usize = 20;
/// Valor de 32 bits que manda procurar o de 64.
const SEE_64: u64 = 0xFFFF_FFFF;
const COUNT_SEE_64: u64 = 0xFFFF;

/// Além do maior comentário possível, o Java ainda olha um pedaço do bloco que leu.
const LEFTOVER: usize = 128;

/// Um jar aberto.
#[derive(Debug)]
pub(crate) struct Archive<'a> {
    bytes: &'a [u8],
    /// Os diretórios que algum leitor usaria. Num jar comum, todos usam o mesmo.
    directories: Vec<Directory<'a>>,
}

/// Um diretório central.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Directory<'a> {
    at: u64,
    central: &'a [u8],
    /// Onde o zip começa: pode haver outra coisa antes dele.
    start: u64,
}

/// Um arquivo do jar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Entry<'a> {
    pub(crate) name: &'a [u8],
    pub(crate) method: u16,
    pub(crate) compressed_size: u64,
    /// Onde está o cabeçalho dele.
    pub(crate) local: u64,
}

impl<'a> Entry<'a> {
    /// O arquivo como o cabeçalho dele o descreve. `None` se o `ZipInputStream` o recusa.
    fn from_header(bytes: &'a [u8], at: usize) -> Option<Self> {
        let header = bytes.get(at..)?;
        let (flags, method) = (u16_at(header, 6)?, u16_at(header, 8)?);
        let (encrypted, size_comes_after) = (flags & 1 != 0, flags & 8 != 0);
        let readable = match method {
            STORED => !size_comes_after,
            DEFLATED => true,
            _ => false,
        };
        if encrypted || !readable {
            return None;
        }
        let name = LOCAL_SIZE + usize::from(u16_at(header, 26)?);
        let extra = name + usize::from(u16_at(header, 28)?);
        let sizes = [22, 18].map(|at| u32_at(header, at).map_or(0, u64::from));
        let [stored_size, _] = with_64_bits(sizes, header.get(name..extra)?);
        Some(Self {
            name: header.get(LOCAL_SIZE..name)?,
            method,
            compressed_size: match method {
                STORED => stored_size,
                // A compressão diz onde acaba.
                _ => size(header.len() - extra),
            },
            local: size(at),
        })
    }

    /// O cabeçalho em `header`, no mesmo lugar, diz o mesmo que este registro do diretório.
    pub(crate) fn agrees_with(&self, header: &Entry<'_>) -> bool {
        self.name == header.name && self.same_extent(header)
    }

    /// Os dois dizem que o conteúdo acaba no mesmo lugar.
    pub(crate) fn same_extent(&self, header: &Entry<'_>) -> bool {
        self.method == header.method
            && (self.method != STORED || self.compressed_size == header.compressed_size)
    }

    pub(crate) fn name(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.name)
    }
}

/// O que está guardado de um arquivo.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Data<'a> {
    pub(crate) bytes: &'a [u8],
    /// Onde ele começa no jar.
    pub(crate) at: usize,
    /// O jar acaba antes do fim declarado.
    pub(crate) truncated: bool,
    /// O cabeçalho tem a marca de arquivo. Sem ela, só o `zipfs` antigo o abre.
    pub(crate) marked: bool,
}

impl<'a> Archive<'a> {
    /// `Err` com o motivo se nenhum leitor do Java o abriria.
    pub(crate) fn open(bytes: &'a [u8]) -> Result<Self, &'static str> {
        let mut directories = Vec::new();
        let mut refusal = "sem o fim do diretório do zip";
        for end in End::all(bytes) {
            match Directory::before(&end, bytes) {
                Ok(directory) if directories.contains(&directory) => {}
                Ok(directory) => directories.push(directory),
                Err(why) => refusal = why,
            }
        }
        if directories.is_empty() {
            return Err(refusal);
        }
        Ok(Self { bytes, directories })
    }

    /// Um jar sem diretório: quem o lê em sequência ainda acha os arquivos.
    pub(crate) fn without_directory(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            directories: Vec::new(),
        }
    }

    /// Quantos diretórios algum leitor usaria.
    pub(crate) fn directories(&self) -> usize {
        self.directories.len()
    }

    /// Os arquivos de todos os diretórios, sem repetir os que estão em mais de um.
    pub(crate) fn entries(&self) -> impl Iterator<Item = Entry<'a>> + use<'a> {
        let mut seen = (self.directories.len() > 1).then(HashSet::new);
        let directories = self.directories.clone();
        directories
            .into_iter()
            .flat_map(|directory| directory.entries())
            .filter(move |entry| seen.as_mut().is_none_or(|seen| seen.insert(*entry)))
    }

    /// Os cabeçalhos de arquivo que há no jar, estejam ou não num diretório, como os lê quem lê o jar
    /// em sequência. Só os que ele aceitaria.
    pub(crate) fn headers(&self) -> impl Iterator<Item = Entry<'a>> + use<'a> {
        let bytes = self.bytes;
        marks(bytes, &LOCAL_MARK).filter_map(move |at| Entry::from_header(bytes, at))
    }

    pub(crate) fn size(&self) -> usize {
        self.bytes.len()
    }

    /// O conteúdo guardado; `None` se o diretório aponta para fora do jar.
    pub(crate) fn data(&self, entry: &Entry<'_>) -> Option<Data<'a>> {
        let header = slice(self.bytes, entry.local, size(LOCAL_SIZE))?;
        let names = u64::from(u16_at(header, 26)?) + u64::from(u16_at(header, 28)?);
        let from = usize::try_from(entry.local + size(LOCAL_SIZE) + names).ok()?;
        let rest = self.bytes.get(from..)?;
        let wanted = usize::try_from(entry.compressed_size).unwrap_or(usize::MAX);
        Some(Data {
            bytes: rest.get(..wanted).unwrap_or(rest),
            at: from,
            truncated: wanted > rest.len(),
            marked: header.starts_with(LOCAL),
        })
    }
}

impl<'a> Directory<'a> {
    fn before(end: &End, bytes: &'a [u8]) -> Result<Self, &'static str> {
        let at = end
            .at
            .checked_sub(end.size)
            .ok_or("tamanho do diretório inválido")?;
        let start = at
            .checked_sub(end.offset)
            .ok_or("posição do diretório inválida")?;
        let directory = Self {
            at,
            central: slice(bytes, at, end.size).ok_or("diretório fora do arquivo")?,
            start,
        };
        let mut entries = directory.entries();
        entries.by_ref().for_each(drop);
        if entries.rest.is_empty() {
            Ok(directory)
        } else {
            Err("diretório do zip malformado")
        }
    }

    fn entries(&self) -> Entries<'a> {
        Entries {
            rest: self.central,
            start: self.start,
        }
    }
}

/// Os arquivos de um diretório, inclusive os de nome repetido.
struct Entries<'a> {
    rest: &'a [u8],
    start: u64,
}

impl<'a> Iterator for Entries<'a> {
    type Item = Entry<'a>;

    /// Para no primeiro malformado, sem consumi-lo.
    fn next(&mut self) -> Option<Entry<'a>> {
        let header = self.rest;
        if !header.starts_with(CENTRAL) {
            return None;
        }
        let name = CENTRAL_SIZE + usize::from(u16_at(header, 28)?);
        let extra = name + usize::from(u16_at(header, 30)?);
        let end = extra + usize::from(u16_at(header, 32)?);
        let rest = header.get(end..)?;
        let sizes = [24, 20, 42].map(|at| u32_at(header, at).map_or(0, u64::from));
        let [_, compressed_size, offset] = with_64_bits(sizes, header.get(name..extra)?);
        let entry = Entry {
            name: header.get(CENTRAL_SIZE..name)?,
            method: u16_at(header, 10)?,
            compressed_size,
            local: self.start.saturating_add(offset),
        };
        self.rest = rest;
        Some(entry)
    }
}

/// Troca pelos de 64 bits os valores que não couberam em 32: tamanho, tamanho comprimido e, no
/// diretório, posição, nesta ordem no campo extra 1.
fn with_64_bits<const N: usize>(mut values: [u64; N], mut extra: &[u8]) -> [u64; N] {
    while let (Some(tag), Some(length)) = (u16_at(extra, 0), u16_at(extra, 2)) {
        let end = 4 + usize::from(length);
        let Some(field) = extra.get(4..end) else {
            break;
        };
        if tag == 1 {
            let mut wide = (0..).step_by(8).map_while(|at| u64_at(field, at));
            for value in values.iter_mut().filter(|value| **value == SEE_64) {
                *value = wide.next().unwrap_or(*value);
            }
            break;
        }
        extra = extra.get(end..).unwrap_or_default();
    }
    values
}

/// Uma marca de 4 bytes, procurada muito mais rápido que byte a byte.
type Mark = LazyLock<Option<Regex>>;
static LOCAL_MARK: Mark = LazyLock::new(|| Regex::new(r"PK\x03\x04").ok());
static END_MARK: Mark = LazyLock::new(|| Regex::new(r"PK\x05\x06").ok());

/// Onde a marca aparece.
fn marks(bytes: &[u8], mark: &'static Mark) -> impl Iterator<Item = usize> {
    // A expressão é fixa e certa; se um dia não for, os testes não acham nada.
    let found = mark.as_ref().map(|mark| mark.find_iter(bytes));
    found.into_iter().flatten().map(|found| found.start())
}

/// Se há a marca do fim de um zip em algum lugar.
pub(crate) fn has_end(bytes: &[u8]) -> bool {
    marks(bytes, &END_MARK).next().is_some()
}

/// O registro que fecha o zip.
#[derive(Debug, Clone, Copy)]
struct End {
    /// Onde ele está; o diretório acaba aqui.
    at: u64,
    /// Tamanho do diretório.
    size: u64,
    /// Onde o diretório estaria se o zip começasse no byte zero.
    offset: u64,
    /// Quantos arquivos ele diz que há. Só serve para saber se o registro de 64 bits é o deste zip.
    count: u64,
}

impl End {
    /// Os registros que algum leitor do Java usaria.
    fn all(bytes: &[u8]) -> Vec<Self> {
        let Some(last) = bytes.len().checked_sub(END_SIZE) else {
            return Vec::new();
        };
        let first = last.saturating_sub(usize::from(u16::MAX) + LEFTOVER);
        let mut found: Vec<Self> = Vec::new();
        for at in (first..=last).rev() {
            let Some((end, exact)) = Self::at(bytes, at) else {
                continue;
            };
            // O `ZipFile` fica com o primeiro que serve; o `zipfs`, com o primeiro exato.
            if exact || (found.is_empty() && end.leads_to_directory(bytes)) {
                found.push(end);
            }
            if exact {
                break;
            }
        }
        found
            .into_iter()
            .flat_map(|end| end.widened(bytes))
            .collect()
    }

    /// O registro que está em `at`, e se o comentário dele acaba no fim do arquivo.
    fn at(bytes: &[u8], at: usize) -> Option<(Self, bool)> {
        let end = bytes.get(at..)?;
        if !end.starts_with(END) {
            return None;
        }
        let comment = usize::from(u16_at(end, 20)?);
        let found = Self {
            at: size(at),
            size: u32_at(end, 12)?.into(),
            offset: u32_at(end, 16)?.into(),
            count: u16_at(end, 10)?.into(),
        };
        Some((found, END_SIZE + comment == end.len()))
    }

    fn leads_to_directory(&self, bytes: &[u8]) -> bool {
        let starts = |at: Option<u64>, mark: &[u8]| {
            at.and_then(|at| slice(bytes, at, 4))
                .is_some_and(|found| found == mark)
        };
        let central = self.at.checked_sub(self.size);
        let start = central.and_then(|at| at.checked_sub(self.offset));
        starts(central, CENTRAL) && starts(start, LOCAL)
    }

    /// Este registro, ou o de 64 bits, se houver um que não contradiga este. O Java ignora o que
    /// contradiz: ele poderia apontar para outro diretório.
    fn widened(self, bytes: &[u8]) -> Vec<Self> {
        match self.wide(bytes) {
            Some((wide, true)) => vec![wide],
            // O `ZipFile` do Java 8 não confere as marcas; os outros leitores, sim.
            Some((wide, false)) => vec![self, wide],
            None => vec![self],
        }
    }

    /// O registro de 64 bits, e se ele e o localizador têm as marcas.
    fn wide(&self, bytes: &[u8]) -> Option<(Self, bool)> {
        let locator = slice(
            bytes,
            self.at.checked_sub(size(LOCATOR_SIZE))?,
            size(LOCATOR_SIZE),
        )?;
        let at = u64_at(locator, 8)?;
        let end = slice(bytes, at, 56)?;
        let wide = Self {
            at,
            size: u64_at(end, 40)?,
            offset: u64_at(end, 48)?,
            count: u64_at(end, 32)?,
        };
        let agrees = |narrow: u64, see_64: u64, wide: u64| narrow == see_64 || narrow == wide;
        let marked = locator.starts_with(END_64_LOCATOR) && end.starts_with(END_64);
        (agrees(self.size, SEE_64, wide.size)
            && agrees(self.offset, SEE_64, wide.offset)
            && agrees(self.count, COUNT_SEE_64, wide.count))
        .then_some((wide, marked))
    }
}

fn size(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn slice(bytes: &[u8], at: u64, length: u64) -> Option<&[u8]> {
    let from = usize::try_from(at).ok()?;
    let to = usize::try_from(at.checked_add(length)?).ok()?;
    bytes.get(from..to)
}

// O zip grava os números do byte menos para o mais significativo.
fn read<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    read(bytes, at).map(u16::from_le_bytes)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    read(bytes, at).map(u32::from_le_bytes)
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    read(bytes, at).map(u64::from_le_bytes)
}
