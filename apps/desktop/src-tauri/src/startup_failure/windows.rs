//! Caixa de mensagem nativa. O `unsafe` da crate fica em arquivos como este (QUALITY §2.1), com
//! o motivo em `SAFETY`.

#![allow(unsafe_code)]

use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
use windows::core::HSTRING;

/// Mostra a mensagem e espera a pessoa fechar.
pub(super) fn message_box(title: &str, message: &str) {
    let (title, message) = (HSTRING::from(title), HSTRING::from(message));
    // SAFETY: sem janela dona; os dois textos são UTF-16 terminados em zero e vivem até a chamada
    // voltar. O valor devolvido só diz qual botão foi usado, e só há o OK.
    unsafe {
        MessageBoxW(
            None,
            &message,
            &title,
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}
