//! O app não conseguiu abrir: registra o motivo, mostra uma mensagem e encerra (ARCHITECTURE §16).
//!
//! Aqui ainda não há janela, e o diálogo do plugin não bloqueia: o processo terminaria antes de a
//! pessoa ler. No Windows a mensagem é a caixa nativa, que espera o OK; no Linux ela vai para o
//! terminal.

use std::error::Error;

use crate::error::AppError;
use crate::logging::Logging;

#[cfg(windows)]
mod windows;

/// Registra a falha, mostra a mensagem e encerra o processo com código 1.
pub(crate) fn exit(error: &(dyn Error + 'static), logging: Option<&Logging>) -> ! {
    let message = record(error, logging);
    show(&message);
    std::process::exit(1)
}

/// Registra a falha, garante que ela está no arquivo e devolve a mensagem para a pessoa.
pub(crate) fn record(error: &(dyn Error + 'static), logging: Option<&Logging>) -> String {
    let reason = reason(error);
    tracing::error!(%reason, "o Warden não conseguiu abrir");
    let mut message = format!(
        "O Warden não conseguiu abrir.\n\nMotivo: {reason}\n\nFeche outros programas que possam \
         estar usando os arquivos do Warden e abra de novo. Se continuar, reinicie o computador."
    );
    if let Some(logging) = logging {
        logging.finish();
        message.push_str("\n\nOs registros do Warden ficam em:\n");
        message.push_str(&logging.dir().display().to_string());
    }
    message
}

/// O código e o detalhe técnico. O texto do [`AppError`] sozinho é só o código.
fn reason(error: &(dyn Error + 'static)) -> String {
    match error.downcast_ref::<AppError>() {
        Some(AppError {
            code,
            detail: Some(detail),
            ..
        }) => format!("{detail} ({code})"),
        _ => error.to_string(),
    }
}

#[cfg(windows)]
fn show(message: &str) {
    windows::message_box("Warden", message);
}

#[cfg(not(windows))]
#[allow(clippy::print_stderr)] // sem janela, o terminal é o único lugar
fn show(message: &str) {
    eprintln!("{message}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use warden_core::CoreErrorCode;

    #[test]
    fn mensagem_diz_o_motivo_e_o_que_fazer() {
        let error = AppError::new(CoreErrorCode::Io).with_detail("acesso negado a packs.json");
        let message = record(&error, None);
        assert!(
            message.contains("Motivo: acesso negado a packs.json (core.IO)"),
            "{message}"
        );
        assert!(message.contains("abra de novo"), "{message}");
        assert!(!message.contains("registros"), "{message}");
    }

    #[test]
    fn erro_de_fora_do_warden_usa_o_proprio_texto() {
        let error = std::io::Error::other("sem WebView2");
        assert!(record(&error, None).contains("Motivo: sem WebView2"));
    }
}
