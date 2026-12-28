//! Zips mexidos à mão: o que um programa de zip não grava, mas o Java aceita.

/// Assinatura de um arquivo no diretório central.
const CENTRAL: [u8; 4] = *b"PK\x01\x02";
const END: [u8; 4] = *b"PK\x05\x06";

fn u16_at(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    let raw: [u8; 4] = bytes[at..at + 4].try_into().expect("4 bytes");
    usize::try_from(u32::from_le_bytes(raw)).expect("tamanho")
}

fn set_u32(bytes: &mut [u8], at: usize, value: usize) {
    let value = u32::try_from(value).expect("32 bits");
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Onde está o fim do diretório de um zip sem comentário.
fn end_of(zip: &[u8]) -> usize {
    let at = zip.len() - 22;
    assert!(zip[at..].starts_with(&END));
    at
}

/// Onde começa cada arquivo no diretório central.
fn central_entries(zip: &[u8]) -> Vec<usize> {
    let end = end_of(zip);
    let mut at = u32_at(zip, end + 16);
    let mut out = Vec::new();
    while at < end {
        assert!(zip[at..].starts_with(&CENTRAL));
        out.push(at);
        at += 46 + u16_at(zip, at + 28) + u16_at(zip, at + 30) + u16_at(zip, at + 32);
    }
    out
}

fn entry_named(zip: &[u8], name: &str) -> usize {
    central_entries(zip)
        .into_iter()
        .find(|at| &zip[at + 46..at + 46 + u16_at(zip, at + 28)] == name.as_bytes())
        .expect("arquivo no zip")
}

/// Estraga o CRC de um arquivo, no diretório e no cabeçalho dele.
pub fn wrong_crc(mut zip: Vec<u8>, name: &str) -> Vec<u8> {
    let at = entry_named(&zip, name);
    zip[at + 16] ^= 0xFF;
    let local = u32_at(&zip, at + 42);
    zip[local + 14] ^= 0xFF;
    zip
}

/// Declara outro tamanho descompactado.
pub fn declared_size(mut zip: Vec<u8>, name: &str, size: usize) -> Vec<u8> {
    let at = entry_named(&zip, name);
    set_u32(&mut zip, at + 24, size);
    zip
}

/// Diz que o arquivo está em outro lugar do zip.
pub fn moved(mut zip: Vec<u8>, name: &str, to: usize) -> Vec<u8> {
    let at = entry_named(&zip, name);
    set_u32(&mut zip, at + 42, to);
    zip
}

/// Declara outro método de compressão.
pub fn method(zip: Vec<u8>, name: &str, method: u8) -> Vec<u8> {
    let local = u32_at(&zip, entry_named(&zip, name) + 42);
    let mut zip = listed_method(zip, name, method);
    zip[local + 8] = method;
    zip
}

/// Declara outro método de compressão, só no diretório.
pub fn listed_method(mut zip: Vec<u8>, name: &str, method: u8) -> Vec<u8> {
    let at = entry_named(&zip, name);
    zip[at + 10] = method;
    zip
}

/// Diz que há menos arquivos do que o diretório tem.
pub fn declared_count(mut zip: Vec<u8>, count: u8) -> Vec<u8> {
    let end = end_of(&zip);
    zip[end + 8] = count;
    zip[end + 10] = count;
    zip
}

/// O mesmo arquivo repetido `count` vezes no diretório, com um conteúdo só.
pub fn repeated(zip: &[u8], name: &str, count: usize) -> Vec<u8> {
    let at = entry_named(zip, name);
    let end = end_of(zip);
    let start = u32_at(zip, end + 16);
    let name_length = u16_at(zip, at + 28);
    let header = &zip[at..at + 46 + name_length];
    let mut out = zip[..start].to_vec();
    for index in 0..count {
        let mut header = header.to_vec();
        // Nome diferente e do mesmo tamanho.
        let number = format!("{index:05}");
        header[46..51].copy_from_slice(number.as_bytes());
        header[30..34].fill(0);
        out.extend(header);
    }
    let length = out.len() - start;
    let mut tail = zip[end..].to_vec();
    let short = u16::try_from(count).expect("16 bits").to_le_bytes();
    tail[8..10].copy_from_slice(&short);
    tail[10..12].copy_from_slice(&short);
    set_u32(&mut tail, 12, length);
    out.extend(tail);
    out
}

/// `real` com um segundo diretório, o de `decoy`, no lugar que o fim do zip aponta. O Java ignora o
/// lugar declarado e usa o diretório que vem logo antes do fim.
pub fn decoy_directory(real: &[u8], decoy: &[u8]) -> Vec<u8> {
    let (real_end, decoy_end) = (end_of(real), end_of(decoy));
    let real_start = u32_at(real, real_end + 16);
    let decoy_start = u32_at(decoy, decoy_end + 16);
    let mut out = decoy[..decoy_end].to_vec();
    let base = out.len();
    out.extend(&real[..real_start]);
    let directory = out.len();
    out.extend(&real[real_start..real_end]);
    // O Java soma a cada posição a diferença entre o lugar real e o declarado do diretório.
    let shift = directory - decoy_start;
    for at in central_entries(real) {
        let at = directory + at - real_start;
        let offset = u32_at(&out, at + 42) + base;
        let moved = offset.checked_sub(shift).expect("isca grande o bastante");
        set_u32(&mut out, at + 42, moved);
    }
    let mut tail = real[real_end..].to_vec();
    set_u32(&mut tail, 16, decoy_start);
    tail[8..12].copy_from_slice(&decoy[decoy_end + 8..decoy_end + 12]);
    out.extend(tail);
    out
}

/// O registro de fim de 64 bits.
fn end_64(count: usize, size: usize, offset: usize) -> Vec<u8> {
    let wide = |value: usize| u64::try_from(value).expect("64 bits").to_le_bytes();
    let mut out = b"PK\x06\x06".to_vec();
    out.extend(wide(44)); // o que falta do registro
    out.extend([45, 0, 45, 0]); // versões
    out.extend([0; 8]); // discos
    for value in [count, count, size, offset] {
        out.extend(wide(value));
    }
    out
}

/// O que vem logo antes do fim comum e diz onde está o de 64 bits.
fn locator_64(at: usize) -> Vec<u8> {
    let mut out = b"PK\x06\x07".to_vec();
    out.extend([0; 4]);
    out.extend(u64::try_from(at).expect("64 bits").to_le_bytes());
    out.extend([1, 0, 0, 0]);
    out
}

/// O mesmo zip de um arquivo só, com todos os números nos campos de 64 bits, como o de um jar com mais
/// de 4 GB.
pub fn wide(zip: &[u8]) -> Vec<u8> {
    let end = end_of(zip);
    let start = u32_at(zip, end + 16);
    let [size, compressed, local] = [24, 20, 42].map(|at| u32_at(zip, start + at));
    let name = start + 46..start + 46 + u16_at(zip, start + 28);
    let mut header = zip[start..start + 46].to_vec();
    header[20..28].fill(0xFF);
    header[42..46].fill(0xFF);
    // Outro campo antes, que não interessa: 4 de cabeçalho e 1 de conteúdo.
    let mut extra = vec![0x99, 0x99, 1, 0, 7];
    extra.extend([1, 0, 24, 0]);
    for value in [size, compressed, local] {
        extra.extend(u64::try_from(value).expect("64 bits").to_le_bytes());
    }
    header[30] = u8::try_from(extra.len()).expect("extra curto");
    header[31..34].fill(0);
    let mut out = zip[..start].to_vec();
    out.extend(header);
    out.extend(&zip[name]);
    out.extend(extra);
    let at = out.len();
    out.extend(end_64(1, at - start, start));
    out.extend(locator_64(at));
    out.extend(END);
    out.extend([0; 4]);
    out.extend([0xFF; 12]);
    out.extend([0; 2]);
    out
}

/// Como [`decoy_directory`], por um registro de 64 bits que o Java ignora porque a contagem dele
/// contradiz a do fim comum. O localizador fica no comentário do último arquivo. Os dois zips têm um
/// arquivo só, e a isca, o nome mais longo.
pub fn decoy_directory_64(real: &[u8], decoy: &[u8]) -> Vec<u8> {
    let (real_end, decoy_end) = (end_of(real), end_of(decoy));
    let real_start = u32_at(real, real_end + 16);
    let decoy_start = u32_at(decoy, decoy_end + 16);
    let mut out = decoy[..decoy_end].to_vec();
    // Os dois diretórios têm de ter o mesmo tamanho: o comentário completa o da isca.
    let missing = (real_end - real_start + 20) - (decoy_end - decoy_start);
    out[decoy_start + 32] = u8::try_from(missing).expect("comentário curto");
    out.extend(vec![b' '; missing]);
    let size = out.len() - decoy_start;
    let wide_at = out.len();
    out.extend(end_64(2, size, decoy_start));
    let base = out.len();
    out.extend(&real[..real_start]);
    let directory = out.len();
    out.extend(&real[real_start..real_end]);
    out[directory + 32] = 20;
    out.extend(locator_64(wide_at));
    let local = u32_at(real, real_start + 42) + base;
    let moved = local.checked_sub(directory - decoy_start);
    set_u32(
        &mut out,
        directory + 42,
        moved.expect("isca grande o bastante"),
    );
    let mut tail = real[real_end..].to_vec();
    set_u32(&mut tail, 12, size);
    set_u32(&mut tail, 16, decoy_start);
    out.extend(tail);
    out
}

/// Dois zips num arquivo só, com dois fins: o `zipfs` do Java só aceita o do primeiro, cujo
/// comentário acaba no fim do arquivo, e o `ZipFile` usa o do segundo, o último que aponta para um
/// diretório.
pub fn two_ends(zipfs_reads: &[u8], zip_file_reads: &[u8]) -> Vec<u8> {
    let mut out = zipfs_reads.to_vec();
    let comment = u16::try_from(zip_file_reads.len() + 1).expect("comentário curto");
    let at = end_of(zipfs_reads) + 20;
    out[at..at + 2].copy_from_slice(&comment.to_le_bytes());
    out.extend(zip_file_reads);
    out.push(b'x');
    out
}

/// Apaga a marca do cabeçalho de um arquivo. O `zipfs` do Java não a conferia até a versão 21.
pub fn unmarked(mut zip: Vec<u8>, name: &str) -> Vec<u8> {
    let at = entry_named(&zip, name);
    let local = u32_at(&zip, at + 42);
    zip[local] = b'x';
    zip
}

/// Tira um arquivo do diretório. Ele continua no zip, para quem o lê em sequência.
pub fn unlisted(mut zip: Vec<u8>, name: &str) -> Vec<u8> {
    let at = entry_named(&zip, name);
    let length = 46 + u16_at(&zip, at + 28) + u16_at(&zip, at + 30) + u16_at(&zip, at + 32);
    let end = end_of(&zip);
    let size = u32_at(&zip, end + 12) - length;
    set_u32(&mut zip, end + 12, size);
    zip[end + 8] -= 1;
    zip[end + 10] -= 1;
    zip.drain(at..at + length);
    zip
}

/// Corta o zip onde o diretório começa.
pub fn without_directory(zip: &[u8]) -> Vec<u8> {
    zip[..u32_at(zip, end_of(zip) + 16)].to_vec()
}

/// O diretório diz que um arquivo sem compressão tem outro tamanho.
pub fn listed_size(mut zip: Vec<u8>, name: &str, size: usize) -> Vec<u8> {
    let at = entry_named(&zip, name);
    set_u32(&mut zip, at + 20, size);
    set_u32(&mut zip, at + 24, size);
    zip
}

/// Troca o nome só no diretório por outro do mesmo tamanho.
pub fn listed_name(mut zip: Vec<u8>, name: &str, other: &str) -> Vec<u8> {
    assert_eq!(name.len(), other.len());
    let at = entry_named(&zip, name) + 46;
    zip[at..at + name.len()].copy_from_slice(other.as_bytes());
    zip
}
