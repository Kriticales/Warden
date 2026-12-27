//! Conferência das tabelas de `switch` antes de entregar o bytecode ao `cafebabe`.
//!
//! O `cafebabe` 0.9 reserva memória para a tabela inteira **pelo tamanho que ela declara**, antes de
//! ler. Uma classe de 100 bytes que declara dois bilhões de casos pediria 16 GB, e falta de
//! memória encerra o app (o `catch_unwind` não segura). Aqui cada `tableswitch` e `lookupswitch`
//! tem de caber no código do método.
//!
//! O percurso é o mesmo do `cafebabe`: ele decodifica o atributo `Code` onde quer que apareça
//! (membro, classe, componente de `Record`, dentro de outro `Code`). O aninhamento já foi limitado
//! por [`warden_jarmeta::class_may_overflow`]. O que está malformado de outro jeito fica para ele
//! recusar.

use crate::pool::{Pool, u16_at, u32_at};

/// Por que o percurso parou antes do fim.
enum Stop {
    /// Uma tabela não cabe no método.
    TooLarge,
    /// A classe acabou antes da hora: o `cafebabe` recusa no mesmo ponto.
    Truncated,
}

/// `true` se todas as tabelas de `switch` cabem no método em que estão.
pub(crate) fn switches_fit(bytes: &[u8], pool: &Pool<'_>) -> bool {
    !matches!(walk(bytes, pool), Err(Stop::TooLarge))
}

fn count(bytes: &[u8], at: usize) -> Result<usize, Stop> {
    u16_at(bytes, at).map(usize::from).ok_or(Stop::Truncated)
}

fn size(bytes: &[u8], at: usize) -> Result<usize, Stop> {
    let size = u32_at(bytes, at).and_then(|size| usize::try_from(size).ok());
    size.ok_or(Stop::Truncated)
}

fn walk(bytes: &[u8], pool: &Pool<'_>) -> Result<(), Stop> {
    let mut pos = pool.end() + 6; // acesso, esta classe e a mãe
    pos += 2 + count(bytes, pos)? * 2; // interfaces
    for _ in 0..2 {
        // campos e métodos
        let members = count(bytes, pos)?;
        pos += 2;
        for _ in 0..members {
            pos = attributes(bytes, pool, pos + 6)?;
        }
    }
    attributes(bytes, pool, pos).map(|_| ())
}

/// Percorre uma lista de atributos a partir da contagem e devolve onde ela termina.
fn attributes(bytes: &[u8], pool: &Pool<'_>, start: usize) -> Result<usize, Stop> {
    let mut pos = start + 2;
    for _ in 0..count(bytes, start)? {
        let name = u16_at(bytes, pos).and_then(|index| pool.utf8(index));
        let body = pos + 6;
        let end = body.saturating_add(size(bytes, pos + 2)?);
        if end > bytes.len() {
            return Err(Stop::Truncated);
        }
        match name {
            Some(b"Code") => code(bytes, pool, body)?,
            Some(b"Record") => record(bytes, pool, body)?,
            _ => {}
        }
        pos = end;
    }
    Ok(pos)
}

fn record(bytes: &[u8], pool: &Pool<'_>, start: usize) -> Result<(), Stop> {
    let mut pos = start + 2;
    for _ in 0..count(bytes, start)? {
        pos = attributes(bytes, pool, pos + 4)?;
    }
    Ok(())
}

fn code(bytes: &[u8], pool: &Pool<'_>, start: usize) -> Result<(), Stop> {
    let from = start + 8;
    let to = from.saturating_add(size(bytes, start + 4)?);
    if !instructions_fit(bytes.get(from..to).ok_or(Stop::Truncated)?) {
        return Err(Stop::TooLarge);
    }
    let exceptions = count(bytes, to)?;
    attributes(bytes, pool, to + 2 + exceptions * 8).map(|_| ())
}

/// Anda de instrução em instrução até o fim ou até o `cafebabe` parar também.
fn instructions_fit(code: &[u8]) -> bool {
    let mut pos = 0;
    while let Some(&opcode) = code.get(pos) {
        let operands = pos + 1;
        // As tabelas começam alinhadas em 4 bytes, contados do início do método.
        let aligned = operands.next_multiple_of(4);
        let size = match opcode {
            0xAA => {
                let (Some(low), Some(high)) =
                    (u32_at(code, aligned + 4), u32_at(code, aligned + 8))
                else {
                    return true;
                };
                let entries = i64::from(high.cast_signed()) - i64::from(low.cast_signed()) + 1;
                // Intervalo ao contrário: o `cafebabe` recusa antes de reservar.
                let Ok(entries) = usize::try_from(entries) else {
                    return true;
                };
                aligned - operands + 12 + entries.saturating_mul(4)
            }
            0xAB => {
                let Some(pairs) = u32_at(code, aligned + 4) else {
                    return true;
                };
                let Ok(pairs) = usize::try_from(pairs.cast_signed()) else {
                    return true;
                };
                aligned - operands + 8 + pairs.saturating_mul(8)
            }
            // `wide`: `iinc` leva dois operandos de 2 bytes; os outros, um.
            0xC4 if code.get(operands) == Some(&0x84) => 5,
            0xC4 => 3,
            _ => operand_size(opcode),
        };
        let table = matches!(opcode, 0xAA | 0xAB);
        if table && size > code.len() - operands {
            return false;
        }
        pos = operands + size;
    }
    true
}

/// Quantos bytes seguem cada instrução de tamanho fixo (JVMS §6.5).
fn operand_size(opcode: u8) -> usize {
    match opcode {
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
        0xC5 => 3,
        0xB9 | 0xBA | 0xC8 | 0xC9 => 4,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(low: i32, high: i32, cases: usize) -> Vec<u8> {
        // nop, tableswitch, 2 de alinhamento, padrão, limites e os casos.
        let mut code = vec![0x00, 0xAA, 0, 0, 0, 0, 0, 0];
        code.extend(low.to_be_bytes());
        code.extend(high.to_be_bytes());
        code.extend(std::iter::repeat_n(0, cases * 4));
        code
    }

    fn lookup(pairs: i32, cases: usize) -> Vec<u8> {
        let mut code = vec![0xAB, 0, 0, 0, 0, 0, 0, 0];
        code.extend(pairs.to_be_bytes());
        code.extend(std::iter::repeat_n(0, cases * 8));
        code
    }

    #[test]
    fn tabela_tem_de_caber_no_metodo() {
        assert!(instructions_fit(&table(1, 3, 3)));
        assert!(!instructions_fit(&table(1, 4, 3)));
        assert!(!instructions_fit(&table(0, i32::MAX, 0)));
        assert!(!instructions_fit(&table(i32::MIN, i32::MAX, 0)));
        assert!(instructions_fit(&lookup(2, 2)));
        assert!(!instructions_fit(&lookup(3, 2)));
        assert!(!instructions_fit(&lookup(i32::MAX, 0)));
    }

    #[test]
    fn o_que_o_cafebabe_recusa_antes_de_reservar_passa() {
        assert!(instructions_fit(&table(3, 1, 0)));
        assert!(instructions_fit(&lookup(-1, 0)));
        assert!(instructions_fit(&[0xAA, 0]));
        assert!(instructions_fit(&[0xAB]));
    }

    #[test]
    fn tabela_dentro_dos_operandos_nao_conta() {
        // sipush 0xAAAB; wide iinc; wide iload; invokeinterface; multianewarray.
        let code = [
            0x11, 0xAA, 0xAB, 0xC4, 0x84, 0xAA, 0xAA, 0xAA, 0xAA, 0xC4, 0x15, 0xAA, 0xAA, 0xB9,
            0xAA, 0xAA, 0xAA, 0, 0xC5, 0xAA, 0xAA, 0xAA, 0xB1,
        ];
        assert!(instructions_fit(&code));
        let mut hidden = code.to_vec();
        hidden.pop();
        hidden.extend(lookup(i32::MAX, 0));
        assert!(!instructions_fit(&hidden));
    }
}
