//! As instruções dos métodos de uma classe, reduzidas ao que a lista usa: textos, chamadas e textos
//! montados byte a byte. Só as classes candidatas chegam aqui.

use std::borrow::Cow;
use std::panic::AssertUnwindSafe;

use cafebabe::attributes::AttributeData;
use cafebabe::bytecode::{Opcode, PrimitiveArrayType};
use cafebabe::constant_pool::{LiteralConstant, Loadable, MemberRef};
use cafebabe::{ParseOptions, parse_class_with_options};
use warden_jarmeta::class_may_overflow;

use crate::hidden::ArrayText;
use crate::pool::{Call, Pool};
use crate::switches::switches_fit;

/// O que um método faz, na ordem do código.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Text(Vec<u8>),
    /// Texto montado byte a byte.
    Hidden(String),
    Call {
        owner: String,
        name: String,
        descriptor: String,
    },
}

impl Event {
    pub(crate) fn as_call(&self) -> Option<Call<'_>> {
        match self {
            Self::Call {
                owner,
                name,
                descriptor,
            } => Some(Call {
                owner: owner.as_bytes(),
                name: name.as_bytes(),
                descriptor: descriptor.as_bytes(),
            }),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Method {
    pub(crate) name: String,
    pub(crate) events: Vec<Event>,
}

/// Lê os métodos. `None`: classe malformada, ou feita para derrubar quem a lê.
pub(crate) fn methods(bytes: &[u8], pool: &Pool<'_>) -> Option<Vec<Method>> {
    // Estouro de pilha e falta de memória encerram o app e o `catch_unwind` não os segura: as duas
    // conferências vêm antes. O `catch_unwind` fica para o resto (contas que passam do limite).
    if class_may_overflow(bytes) || !switches_fit(bytes, pool) {
        return None;
    }
    std::panic::catch_unwind(AssertUnwindSafe(|| read(bytes))).unwrap_or(None)
}

fn read(bytes: &[u8]) -> Option<Vec<Method>> {
    let mut options = ParseOptions::default();
    options.parse_bytecode(true);
    let class = parse_class_with_options(bytes, &options).ok()?;
    let methods = class.methods.iter().filter_map(|method| {
        let bytecode = method.attributes.iter().find_map(|a| match &a.data {
            AttributeData::Code(code) => code.bytecode.as_ref(),
            _ => None,
        })?;
        Some(Method {
            name: method.name.clone().into_owned(),
            events: events(bytecode.opcodes.iter().map(|(_, opcode)| opcode)),
        })
    });
    Some(methods.collect())
}

fn events<'a>(opcodes: impl Iterator<Item = &'a Opcode<'a>>) -> Vec<Event> {
    let mut out = Vec::new();
    let mut array = ArrayText::default();
    let mut wide = false;
    // Os dois últimos números empilhados: a posição e o valor do próximo `bastore`.
    let mut numbers = (None, None);
    let push =
        |numbers: &mut (Option<i32>, Option<i32>), value| *numbers = (numbers.1, Some(value));
    for opcode in opcodes {
        match opcode {
            Opcode::IconstM1 => push(&mut numbers, -1),
            Opcode::Iconst0 => push(&mut numbers, 0),
            Opcode::Iconst1 => push(&mut numbers, 1),
            Opcode::Iconst2 => push(&mut numbers, 2),
            Opcode::Iconst3 => push(&mut numbers, 3),
            Opcode::Iconst4 => push(&mut numbers, 4),
            Opcode::Iconst5 => push(&mut numbers, 5),
            Opcode::Bipush(value) => push(&mut numbers, i32::from(*value)),
            Opcode::Sipush(value) => push(&mut numbers, i32::from(*value)),
            Opcode::Ldc(constant) | Opcode::LdcW(constant) => match constant {
                Loadable::LiteralConstant(LiteralConstant::Integer(value)) => {
                    push(&mut numbers, *value);
                }
                Loadable::LiteralConstant(LiteralConstant::String(text)) => {
                    out.push(Event::Text(text.as_bytes().to_vec()));
                }
                Loadable::LiteralConstant(LiteralConstant::StringBytes(raw)) => {
                    out.push(Event::Text(raw.to_vec()));
                }
                _ => {}
            },
            // Um vetor novo termina o anterior.
            Opcode::Newarray(kind) => {
                out.extend(array.finish(wide).map(Event::Hidden));
                wide = matches!(kind, PrimitiveArrayType::Char);
            }
            Opcode::Bastore | Opcode::Castore => {
                if let (Some(index), Some(value)) = numbers {
                    array.set(index, value);
                }
                numbers = (None, None);
            }
            Opcode::Invokevirtual(member)
            | Opcode::Invokespecial(member)
            | Opcode::Invokestatic(member)
            | Opcode::Invokeinterface(member, _) => {
                // `new String(vetor)`: o texto vem antes da chamada que o cria.
                if member.class_name == "java/lang/String" {
                    out.extend(array.finish(wide).map(Event::Hidden));
                }
                out.push(call(member));
            }
            _ => {}
        }
    }
    out.extend(array.finish(wide).map(Event::Hidden));
    out
}

fn call(member: &MemberRef<'_>) -> Event {
    let owned = |text: &Cow<'_, str>| text.clone().into_owned();
    Event::Call {
        owner: owned(&member.class_name),
        name: owned(&member.name_and_type.name),
        descriptor: owned(&member.name_and_type.descriptor),
    }
}
