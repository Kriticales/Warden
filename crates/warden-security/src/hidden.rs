//! Textos escondidos: montados byte a byte (`new String(new byte[]{…})`) ou em Base64.
//!
//! Só o que dá texto legível conta: qualquer sequência de letras é um Base64 válido, mas quase
//! nenhuma vira texto.

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

/// Menor vetor tratado como texto (o estágio 0 do fractureiser monta `/dl` assim).
const MIN_CELLS: usize = 2;
/// Menor Base64 que se tenta decodificar (12 caracteres guardam 9 bytes).
const MIN_BASE64: usize = 12;
/// Maior texto aceito: um endereço ou um comando não chega perto disso.
const MAX_LENGTH: usize = 16 * 1024;

const ANY_PADDING: GeneralPurposeConfig = GeneralPurposeConfig::new()
    .with_decode_padding_mode(DecodePaddingMode::Indifferent)
    .with_decode_allow_trailing_bits(true);
const STANDARD: GeneralPurpose = GeneralPurpose::new(&alphabet::STANDARD, ANY_PADDING);
const URL_SAFE: GeneralPurpose = GeneralPurpose::new(&alphabet::URL_SAFE, ANY_PADDING);

/// O texto guardado em Base64, se for um.
pub(crate) fn from_base64(text: &[u8]) -> Option<String> {
    if !(MIN_BASE64..=MAX_LENGTH).contains(&text.len()) {
        return None;
    }
    // Descarta quase tudo sem decodificar.
    let allowed = |byte: &u8| byte.is_ascii_alphanumeric() || b"+/-_=".contains(byte);
    if !text.iter().all(allowed) {
        return None;
    }
    let engine = if text.iter().any(|byte| b"-_".contains(byte)) {
        &URL_SAFE
    } else {
        &STANDARD
    };
    readable(engine.decode(text).ok()?)
}

/// `bytes` como texto, se for legível de ponta a ponta.
fn readable(bytes: Vec<u8>) -> Option<String> {
    let text = String::from_utf8(bytes).ok()?;
    is_readable(&text).then_some(text)
}

fn is_readable(text: &str) -> bool {
    text.chars()
        .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
}

/// Vetor de `byte` ou `char` sendo preenchido com valores fixos.
#[derive(Debug, Default)]
pub(crate) struct ArrayText {
    cells: Vec<Option<u16>>,
}

impl ArrayText {
    /// Guarda um valor; posição inválida ou longe demais é ignorada.
    pub(crate) fn set(&mut self, index: i32, value: i32) {
        let Some(index) = usize::try_from(index).ok().filter(|i| *i < MAX_LENGTH) else {
            return;
        };
        if self.cells.len() <= index {
            self.cells.resize(index + 1, None);
        }
        // Truncar é o que o `bastore` e o `castore` fazem.
        let bytes = value.to_be_bytes();
        if let Some(cell) = self.cells.get_mut(index) {
            *cell = Some(u16::from_be_bytes([bytes[2], bytes[3]]));
        }
    }

    /// Termina o vetor e devolve o texto que ele guardava, se for um.
    pub(crate) fn finish(&mut self, wide: bool) -> Option<String> {
        let cells: Vec<u16> = std::mem::take(&mut self.cells)
            .into_iter()
            .flatten()
            .collect();
        if cells.len() < MIN_CELLS {
            return None;
        }
        if wide {
            let text = String::from_utf16(&cells).ok()?;
            return is_readable(&text).then_some(text);
        }
        readable(cells.iter().map(|cell| cell.to_be_bytes()[1]).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_so_quando_vira_texto() {
        let host = "https://exemplo.invalid/x?y=~~~";
        for encoded in [
            base64::prelude::BASE64_STANDARD.encode(host),
            base64::prelude::BASE64_STANDARD_NO_PAD.encode(host),
            base64::prelude::BASE64_URL_SAFE.encode(host),
        ] {
            assert_eq!(from_base64(encoded.as_bytes()).as_deref(), Some(host));
        }
        for plain in [
            "curto",
            "net/minecraft/client/Minecraft",
            "textoComumSemEspacos",
            "https://exemplo.invalid",
        ] {
            assert_eq!(from_base64(plain.as_bytes()), None, "{plain}");
        }
    }

    #[test]
    fn vetor_vira_texto_em_qualquer_ordem() {
        let mut array = ArrayText::default();
        for (index, byte) in b"olha".iter().enumerate().rev() {
            array.set(i32::try_from(index).expect("i32"), i32::from(*byte));
        }
        array.set(-1, 65);
        array.set(i32::MAX, 65);
        assert_eq!(array.finish(false).as_deref(), Some("olha"));
        assert_eq!(array.finish(false), None, "esvazia ao terminar");

        for (index, byte) in "olá!".bytes().enumerate() {
            // O javac grava bytes acima de 127 como negativos.
            array.set(
                i32::try_from(index).expect("i32"),
                i32::from(byte.cast_signed()),
            );
        }
        assert_eq!(array.finish(false).as_deref(), Some("olá!"));

        for (index, unit) in "olá!".encode_utf16().enumerate() {
            array.set(i32::try_from(index).expect("i32"), i32::from(unit));
        }
        assert_eq!(array.finish(true).as_deref(), Some("olá!"));

        for index in 0..8 {
            array.set(index, index);
        }
        assert_eq!(array.finish(false), None, "não é texto");
    }
}
