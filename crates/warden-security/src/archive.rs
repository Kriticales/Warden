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
#[derive(Debug, Clone)]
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
    /// O primeiro arquivo que os leitores acham em lugares ou com tamanhos diferentes.
    disputed: Option<&'a [u8]>,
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
        let stored_size = local_size(sizes, header.get(name..extra)?);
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
            .flat_map(Directory::entries)
            .filter(move |entry| seen.as_mut().is_none_or(|seen| seen.insert(*entry)))
    }

    /// O primeiro arquivo que os leitores acham em lugares ou com tamanhos diferentes.
    pub(crate) fn disputed(&self) -> Option<Cow<'a, str>> {
        let mut disputed = self.directories.iter().filter_map(|found| found.disputed);
        disputed.next().map(String::from_utf8_lossy)
    }

    /// Onde há a marca de um cabeçalho de arquivo, esteja ele ou não num diretório.
    pub(crate) fn header_marks(&self) -> impl Iterator<Item = usize> + use<'a> {
        marks(self.bytes, &LOCAL_MARK)
    }

    /// Quantos bytes o cabeçalho em `at` diz ter de nome e de campo extra: é o que custa lê-lo.
    pub(crate) fn header_size(&self, at: usize) -> usize {
        let header = self.bytes.get(at..).unwrap_or_default();
        let length = |at| u16_at(header, at).map_or(0, usize::from);
        length(26) + length(28)
    }

    /// O arquivo do cabeçalho em `at`, como o vê quem lê o jar em sequência. `None` se ele o recusa.
    pub(crate) fn header(&self, at: usize) -> Option<Entry<'a>> {
        Entry::from_header(self.bytes, at)
    }

    pub(crate) fn size(&self) -> usize {
        self.bytes.len()
    }

    /// O conteúdo guardado; `None` se o diretório aponta para fora do jar.
    pub(crate) fn data(&self, entry: &Entry<'_>) -> Option<Data<'a>> {
        let header = slice(self.bytes, entry.local, size(LOCAL_SIZE))?;
        let mut data = self.after(header, entry.local, entry.compressed_size)?;
        data.marked = header.starts_with(LOCAL);
        Some(data)
    }

    /// Os arquivos que o `zipfs` do Java 8 lê noutro lugar. Se há algo antes do zip, ele procura o
    /// tamanho do nome e do campo extra sem contar o que há antes, e pula essa conta no lugar certo.
    pub(crate) fn shifted(&self) -> impl Iterator<Item = (Entry<'a>, Data<'a>)> + use<'a> {
        let archive = self.clone();
        let mut directories = self.directories.clone();
        directories.retain(|directory| directory.start != 0);
        let records = directories.into_iter().flat_map(|directory| {
            let records = directory.records();
            records.map(move |record| (record, directory.start))
        });
        records.filter_map(move |(record, start)| {
            let reading = record.as_zipfs();
            let entry = record.entry(reading, start);
            let header = slice(archive.bytes, reading.offset, size(LOCAL_SIZE))?;
            let data = archive.after(header, entry.local, entry.compressed_size)?;
            let expected = archive.data(&entry).map(|data| data.at);
            (expected != Some(data.at)).then_some((entry, data))
        })
    }

    /// O que vem depois de um cabeçalho em `local` com os tamanhos que `header` diz.
    fn after(&self, header: &[u8], local: u64, wanted: u64) -> Option<Data<'a>> {
        let names = u64::from(u16_at(header, 26)?) + u64::from(u16_at(header, 28)?);
        let from = local.checked_add(size(LOCAL_SIZE) + names)?;
        let from = usize::try_from(from).ok()?;
        let rest = self.bytes.get(from..)?;
        let wanted = usize::try_from(wanted).unwrap_or(usize::MAX);
        Some(Data {
            bytes: rest.get(..wanted).unwrap_or(rest),
            at: from,
            truncated: wanted > rest.len(),
            marked: true,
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
        let mut directory = Self {
            at,
            central: slice(bytes, at, end.size).ok_or("diretório fora do arquivo")?,
            start,
            disputed: None,
        };
        let mut records = directory.records();
        for record in records.by_ref() {
            if directory.disputed.is_none() && record.readings().len() > 1 {
                directory.disputed = Some(record.name);
            }
        }
        if records.rest.is_empty() {
            Ok(directory)
        } else {
            Err("diretório do zip malformado")
        }
    }

    fn records(&self) -> Records<'a> {
        Records { rest: self.central }
    }

    fn entries(self) -> impl Iterator<Item = Entry<'a>> + use<'a> {
        self.records().flat_map(move |record| {
            let readings = record.readings().into_iter();
            readings.map(move |reading| record.entry(reading, self.start))
        })
    }
}

/// Os registros de um diretório, inclusive os de nome repetido.
struct Records<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Records<'a> {
    type Item = Record<'a>;

    /// Para no primeiro malformado, sem consumi-lo.
    fn next(&mut self) -> Option<Record<'a>> {
        let header = self.rest;
        if !header.starts_with(CENTRAL) {
            return None;
        }
        let name = CENTRAL_SIZE + usize::from(u16_at(header, 28)?);
        let extra = name + usize::from(u16_at(header, 30)?);
        let end = extra + usize::from(u16_at(header, 32)?);
        let rest = header.get(end..)?;
        let record = Record {
            name: header.get(CENTRAL_SIZE..name)?,
            method: u16_at(header, 10)?,
            values: [24, 20, 42].map(|at| u32_at(header, at).map_or(0, u64::from)),
            extra: header.get(name..extra)?,
        };
        self.rest = rest;
        Some(record)
    }
}

/// Um registro do diretório.
#[derive(Debug, Clone, Copy)]
struct Record<'a> {
    name: &'a [u8],
    method: u16,
    /// Tamanho, tamanho comprimido e posição, de 32 bits. Os que não couberam estão, nesta ordem, no
    /// campo extra do zip64.
    values: [u64; 3],
    extra: &'a [u8],
}

/// Quantos bytes um leitor pega do arquivo, e onde procura o cabeçalho dele.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reading {
    length: u64,
    offset: u64,
}

impl<'a> Record<'a> {
    /// O registro como cada leitor do Java o entende (a tabela está na ADR-0301), sem repetir. Num jar
    /// comum, todos concordam.
    fn readings(&self) -> Vec<Reading> {
        let mut readings = vec![self.as_zip_file()];
        for other in [self.as_zipfs(), self.as_java_8()] {
            if !readings.contains(&other) {
                readings.push(other);
            }
        }
        readings
    }

    /// O `ZipFile` do Java 9 em diante: só o primeiro campo do zip64.
    fn as_zip_file(&self) -> Reading {
        let mut values = self.values;
        if let Some(field) = Zip64Fields::of(self.extra).next().filter(Zip64Field::fits) {
            widen(&mut values, field.own());
        }
        let [_, length, offset] = values;
        Reading { length, offset }
    }

    /// O `zipfs`: todos os campos do zip64, e o valor pode passar do fim de um deles.
    fn as_zipfs(&self) -> Reading {
        let mut values = self.values;
        for field in Zip64Fields::of(self.extra).take_while(Zip64Field::fits) {
            widen(&mut values, field.rest);
        }
        let [_, length, offset] = values;
        Reading { length, offset }
    }

    /// O `ZipFile` do Java 8, em C: não lê o tamanho comprimido do que não tem compressão, nem o tira
    /// do zip64; aceita um campo que passa do fim.
    fn as_java_8(&self) -> Reading {
        let mut values = self.values;
        if self.method == STORED {
            values[1] = 0;
        }
        if let Some(field) = Zip64Fields::of(self.extra).next() {
            widen(&mut values, field.own());
        }
        let [size, compressed, offset] = values;
        let length = if compressed == 0 { size } else { compressed };
        Reading { length, offset }
    }

    fn entry(&self, reading: Reading, start: u64) -> Entry<'a> {
        Entry {
            name: self.name,
            method: self.method,
            compressed_size: reading.length,
            // Para o Java, a posição tem sinal: um valor enorme aponta para antes do zip.
            local: start.wrapping_add(reading.offset),
        }
    }
}

/// Troca pelos de 64 bits os valores que não couberam em 32, enquanto houver.
fn widen(values: &mut [u64], field: &[u8]) {
    let mut wide = (0..).step_by(8).map_while(|at| u64_at(field, at));
    for value in values.iter_mut().filter(|value| **value == SEE_64) {
        *value = wide.next().unwrap_or(*value);
    }
}

/// O tamanho que o `ZipInputStream` tira de um cabeçalho de arquivo. Basta um dos dois, o tamanho ou o
/// comprimido, mandar ver o zip64 para valerem **os dois** de lá, e os do último campo que os tenha.
fn local_size(sizes: [u64; 2], extra: &[u8]) -> u64 {
    let [size, _] = sizes;
    let wide = Zip64Fields::of(extra)
        .take_while(Zip64Field::fits)
        .filter(|field| field.size >= 16)
        .filter_map(|field| u64_at(field.rest, 0))
        .last()
        .filter(|_| sizes.contains(&SEE_64));
    // Um tamanho negativo é um arquivo vazio.
    wide.map_or(size, |wide| i64::try_from(wide).map_or(0, |_| wide))
}

/// Um campo do zip64 (etiqueta 1) num campo extra.
struct Zip64Field<'a> {
    /// O tamanho que ele diz ter.
    size: usize,
    /// Do conteúdo dele até o fim do campo extra.
    rest: &'a [u8],
}

impl<'a> Zip64Field<'a> {
    fn fits(&self) -> bool {
        self.size <= self.rest.len()
    }

    fn own(&self) -> &'a [u8] {
        self.rest.get(..self.size).unwrap_or(self.rest)
    }
}

/// Os campos do zip64, na ordem. O último pode passar do fim.
struct Zip64Fields<'a> {
    rest: &'a [u8],
}

impl<'a> Zip64Fields<'a> {
    fn of(extra: &'a [u8]) -> Self {
        Self { rest: extra }
    }
}

impl<'a> Iterator for Zip64Fields<'a> {
    type Item = Zip64Field<'a>;

    fn next(&mut self) -> Option<Zip64Field<'a>> {
        loop {
            let (tag, size) = (u16_at(self.rest, 0)?, u16_at(self.rest, 2)?.into());
            let rest = self.rest.get(4..)?;
            self.rest = rest.get(size..).unwrap_or_default();
            if tag == 1 {
                return Some(Zip64Field { size, rest });
            }
        }
    }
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

    /// Este registro, o de 64 bits, ou os dois, conforme os leitores escolheriam.
    ///
    /// O Java de hoje fica com o de 64 bits se ele não contradiz este. Até a 8u202, bastava este
    /// mandar olhar o outro, e só nesse caso; e o `ZipFile` do 8 não confere as marcas.
    fn widened(self, bytes: &[u8]) -> Vec<Self> {
        let Some((wide, marked)) = self.wide(bytes) else {
            return vec![self];
        };
        let sees_64 = self.size == SEE_64 || self.offset == SEE_64 || self.count == COUNT_SEE_64;
        let agrees = |narrow: u64, see_64: u64, wide: u64| narrow == see_64 || narrow == wide;
        let agrees = agrees(self.size, SEE_64, wide.size)
            && agrees(self.offset, SEE_64, wide.offset)
            && agrees(self.count, COUNT_SEE_64, wide.count);
        match (agrees, sees_64) {
            (true, true) if marked => vec![wide],
            (false, false) => vec![self],
            _ => vec![self, wide],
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
        let marked = locator.starts_with(END_64_LOCATOR) && end.starts_with(END_64);
        Some((wide, marked))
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
