//! As instruções dos métodos de uma classe, reduzidas ao que a lista usa: textos, chamadas e textos
//! montados byte a byte. Só as classes candidatas chegam aqui.
//!
//! Leitor próprio (ADR-0301), como o do constant pool: anda em linha reta, sem recursão, um método de
//! cada vez, e não reserva memória pelo que o arquivo declara. Dos atributos só olha o `Code` dos
//! métodos; os outros são pulados pelo tamanho, porque a JVM também ignora o que não entende neles.

use crate::budget::{Budget, Stop};
use crate::hidden::ArrayText;
use crate::pool::{Call, Pool, u16_at, u32_at};

/// Maior código de um método que a JVM aceita (JVMS §4.7.3).
const MAX_CODE: usize = 65_535;
/// Um byte de código vira até meio evento, que é comparado com o que a lista procura.
const WORK_PER_BYTE: usize = 8;

/// Uma coisa que um método faz.
#[derive(Debug)]
pub(crate) enum Event<'a> {
    /// Empilha um texto: o índice do conteúdo no pool.
    Text(u16),
    /// Termina um texto montado byte a byte.
    Hidden(String),
    Call(Call<'a>),
}

/// O que um método faz, na ordem do código.
#[derive(Debug)]
pub(crate) struct Method<'a> {
    pub(crate) name: &'a [u8],
    pub(crate) events: Vec<Event<'a>>,
}

impl<'a> Method<'a> {
    pub(crate) fn calls(&self) -> impl Iterator<Item = &Call<'a>> {
        self.events.iter().filter_map(|event| match event {
            Event::Call(call) => Some(call),
            _ => None,
        })
    }

    pub(crate) fn hidden(&self) -> impl Iterator<Item = &str> {
        self.events.iter().filter_map(|event| match event {
            Event::Hidden(text) => Some(text.as_str()),
            _ => None,
        })
    }
}

/// Lê os métodos e entrega um de cada vez a `each`. Devolve `false` se alguma parte da classe não
/// deu para ler; o resto foi entregue.
pub(crate) fn each_method<'a>(
    bytes: &'a [u8],
    pool: &Pool<'a>,
    budget: &mut Budget<'_>,
    each: impl FnMut(&Method<'a>, &mut Budget<'_>) -> Result<(), Stop>,
) -> Result<bool, Stop> {
    match walk(bytes, pool, budget, each) {
        Ok(complete) => Ok(complete),
        Err(End::Truncated) => Ok(false),
        Err(End::Stop(stop)) => Err(stop),
    }
}

/// Por que o percurso acabou antes da hora.
enum End {
    /// A classe acabou.
    Truncated,
    Stop(Stop),
}

impl From<Stop> for End {
    fn from(stop: Stop) -> Self {
        Self::Stop(stop)
    }
}

fn walk<'a>(
    bytes: &'a [u8],
    pool: &Pool<'a>,
    budget: &mut Budget<'_>,
    mut each: impl FnMut(&Method<'a>, &mut Budget<'_>) -> Result<(), Stop>,
) -> Result<bool, End> {
    let mut reader = Reader {
        bytes,
        pos: pool.end(),
    };
    let old_layout = has_old_layout(bytes);
    let mut complete = true;
    reader.skip(6)?; // acesso, esta classe e a mãe
    let interfaces = reader.u16()?;
    reader.skip(usize::from(interfaces) * 2)?;
    for is_method in [false, true] {
        for _ in 0..reader.u16()? {
            reader.skip(2)?; // acesso
            let name = pool.utf8(reader.u16()?).unwrap_or_default();
            reader.skip(2)?; // descritor
            for _ in 0..reader.u16()? {
                let is_code = pool.utf8(reader.u16()?) == Some(b"Code");
                let body = reader.attribute()?;
                if !(is_method && is_code) {
                    continue;
                }
                let old = old_layout.then(|| old_code(body)).flatten();
                let mut read = false;
                for code in [code(body), old].into_iter().flatten() {
                    budget.work(code.len() * WORK_PER_BYTE)?;
                    let (events, whole) = events(code, pool);
                    read |= whole;
                    each(&Method { name, events }, budget)?;
                }
                complete &= read;
            }
        }
    }
    Ok(complete)
}

/// Antes da versão 45.3, a pilha e as variáveis ocupavam 1 byte e o tamanho do código, 2. O Java 8
/// ainda lê assim. Os mais novos podem não ler: nessas versões valem os dois jeitos.
fn has_old_layout(bytes: &[u8]) -> bool {
    let (minor, major) = (u16_at(bytes, 4), u16_at(bytes, 6));
    major < Some(45) || (major == Some(45) && minor < Some(3))
}

/// O código dentro de um atributo `Code`, se tiver um tamanho que a JVM aceita.
fn code(body: &[u8]) -> Option<&[u8]> {
    let length = usize::try_from(u32_at(body, 4)?).ok()?;
    sized(body, 8, length)
}

fn old_code(body: &[u8]) -> Option<&[u8]> {
    sized(body, 4, usize::from(u16_at(body, 2)?))
}

fn sized(body: &[u8], at: usize, length: usize) -> Option<&[u8]> {
    if !(1..=MAX_CODE).contains(&length) {
        return None;
    }
    body.get(at..at + length)
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn skip(&mut self, count: usize) -> Result<&'a [u8], End> {
        let end = self.pos.saturating_add(count);
        let skipped = self.bytes.get(self.pos..end).ok_or(End::Truncated)?;
        self.pos = end;
        Ok(skipped)
    }

    fn u16(&mut self) -> Result<u16, End> {
        u16_at(self.skip(2)?, 0).ok_or(End::Truncated)
    }

    /// O conteúdo de um atributo, depois do nome.
    fn attribute(&mut self) -> Result<&'a [u8], End> {
        let length = u32_at(self.skip(4)?, 0).ok_or(End::Truncated)?;
        self.skip(usize::try_from(length).unwrap_or(usize::MAX))
    }
}

/// Os eventos de um método; `false` se o código ficou sem sentido no meio.
fn events<'a>(code: &[u8], pool: &Pool<'a>) -> (Vec<Event<'a>>, bool) {
    let mut out = Vec::new();
    let mut array = ArrayText::default();
    let mut wide = false;
    // Os dois últimos números empilhados: a posição e o valor do próximo `bastore`.
    let mut numbers = (None, None);
    let mut pos = 0;
    while let Some(&opcode) = code.get(pos) {
        let operands = pos + 1;
        let Some(size) = operand_size(code, pos) else {
            break;
        };
        let end = operands.saturating_add(size);
        let Some(operand) = code.get(operands..end) else {
            break;
        };
        pos = end;
        let number = match opcode {
            0x02..=0x08 => Some(i32::from(opcode) - 3), // iconst_m1 a iconst_5
            0x10 => operand.first().map(|byte| i32::from(byte.cast_signed())), // bipush
            0x11 => u16_at(operand, 0).map(|short| i32::from(short.cast_signed())), // sipush
            0x12 | 0x13 => {
                // ldc e ldc_w
                let index = u16_at(operand, 0).or_else(|| operand.first().copied().map(u16::from));
                let index = index.unwrap_or_default();
                out.extend(pool.text(index).map(Event::Text));
                pool.integer(index)
            }
            _ => None,
        };
        if number.is_some() {
            numbers = (numbers.1, number);
        }
        match opcode {
            // newarray: um vetor novo termina o anterior.
            0xBC => {
                out.extend(array.finish(wide).map(Event::Hidden));
                wide = operand == [5]; // char
            }
            // bastore e castore
            0x54 | 0x55 => {
                if let (Some(index), Some(value)) = numbers {
                    array.set(index, value);
                }
                numbers = (None, None);
            }
            // invokevirtual, invokespecial, invokestatic e invokeinterface
            0xB6..=0xB9 => {
                if let Some(call) = u16_at(operand, 0).and_then(|index| pool.call(index)) {
                    // `new String(vetor)`: o texto vem antes da chamada que o cria.
                    if call.owner == b"java/lang/String" {
                        out.extend(array.finish(wide).map(Event::Hidden));
                    }
                    out.push(Event::Call(call));
                }
            }
            _ => {}
        }
    }
    out.extend(array.finish(wide).map(Event::Hidden));
    (out, pos == code.len())
}

/// Quantos bytes seguem a instrução em `pos` (JVMS §6.5). `None`: não existe, ou a tabela dela não
/// faz sentido.
fn operand_size(code: &[u8], pos: usize) -> Option<usize> {
    let operands = pos + 1;
    Some(match code.get(pos)? {
        0x10 | 0x12 | 0x15..=0x19 | 0x36..=0x3A | 0xA9 | 0xBC => 1,
        0x11
        | 0x13
        | 0x14
        | 0x84
        | 0x99..=0xA8
        | 0xB2..=0xB8
        | 0xBB
        | 0xBD
        | 0xC0
        | 0xC1
        | 0xC6
        | 0xC7 => 2,
        0xB9 | 0xBA | 0xC8 | 0xC9 => 4,
        // As tabelas começam alinhadas em 4 bytes, contados do início do método.
        0xAA => {
            let aligned = operands.next_multiple_of(4);
            let [low, high] = [4, 8].map(|at| u32_at(code, aligned + at).map(u32::cast_signed));
            let entries = i64::from(high?) - i64::from(low?) + 1;
            let entries = usize::try_from(entries).ok().filter(|count| *count > 0)?;
            aligned - operands + 12 + entries.checked_mul(4)?
        }
        0xAB => {
            let aligned = operands.next_multiple_of(4);
            let pairs = u32_at(code, aligned + 4)?.cast_signed();
            aligned - operands + 8 + usize::try_from(pairs).ok()?.checked_mul(8)?
        }
        // `wide`: `iinc` leva dois operandos de 2 bytes; os outros, um.
        0xC4 if code.get(operands) == Some(&0x84) => 5,
        0xC4 | 0xC5 => 3,
        0xCA.. => return None,
        _ => 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tamanho da instrução que começa em 1, depois de um `nop`.
    fn size_of(instruction: &[u8]) -> Option<usize> {
        let code: Vec<u8> = [&[0], instruction].concat();
        operand_size(&code, 1)
    }

    fn table(opcode: u8, numbers: &[i32]) -> Vec<u8> {
        // 2 de alinhamento e o destino padrão.
        let mut code = vec![opcode, 0, 0, 0, 0, 0, 0];
        code.extend(numbers.iter().flat_map(|number| number.to_be_bytes()));
        code
    }

    #[test]
    fn tabelas_de_switch() {
        assert_eq!(size_of(&table(0xAA, &[1, 3])), Some(2 + 12 + 12));
        assert_eq!(size_of(&table(0xAB, &[2])), Some(2 + 8 + 16));
        assert_eq!(size_of(&table(0xAB, &[0])), Some(2 + 8));
        // Grande demais para caber: quem chama confere, sem reservar nada.
        assert!(size_of(&table(0xAA, &[i32::MIN, i32::MAX])) > Some(1 << 33));
        // Intervalo ao contrário, quantidade negativa e tabela cortada.
        assert_eq!(size_of(&table(0xAA, &[3, 1])), None);
        assert_eq!(size_of(&table(0xAB, &[-1])), None);
        assert_eq!(size_of(&[0xAA, 0]), None);
        assert_eq!(size_of(&[0xAB]), None);
    }

    #[test]
    fn instrucoes_de_tamanho_variado() {
        for (code, size) in [
            (&[0xC4, 0x84, 0, 0, 0, 0][..], Some(5)),
            (&[0xC4, 0x15, 0, 0], Some(3)),
            (&[0xB9, 0, 0, 1, 0], Some(4)),
            (&[0xC5, 0, 0, 2], Some(3)),
            (&[0xB1], Some(0)),
            (&[0xCA], None),
            (&[0xFF], None),
        ] {
            assert_eq!(size_of(code), size, "{code:?}");
        }
    }

    #[test]
    fn codigo_sem_sentido_no_meio_guarda_o_que_veio_antes() {
        let pool = Pool::parse(&[0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 52, 0, 1]).expect("pool");
        // bipush 0, bipush 'o', bastore; bipush 1, bipush 'i', bastore.
        let good = [0x03, 0x10, b'o', 0x54, 0x04, 0x10, b'i', 0x54];
        for (tail, whole) in [
            (&[0xB1][..], true),
            (&[0xFF, 0xB1], false),
            (&[0x11, 0], false),
        ] {
            let (events, complete) = events(&[&good, tail].concat(), &pool);
            assert!(matches!(&events[..], [Event::Hidden(text)] if text == "oi"));
            assert_eq!(complete, whole);
        }
    }
}
