//! Erros da crate (ARCHITECTURE §5).
//!
//! Só o que impede ler o jar inteiro vira [`Error`]. Um embutido ilegível, uma classe malformada
//! ou um limite atingido no meio da leitura viram [`crate::ScanIssue`] no relatório: o resto do
//! jar é lido do mesmo jeito.
//!
//! [`Error`] implementa `warden_core::DomainError`: falha de disco usa o código comum `IO`; os
//! demais são do domínio `security` (frases em `apps/desktop/src/i18n/errors/security.ts`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use warden_core::{CoreErrorCode, DomainCode, DomainError, error_chain};

/// Códigos do domínio `security`. O código é contrato: renomear é mudança de contrato;
/// acrescentar é permitido (só acréscimo, ROADMAP §1).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SecurityErrorCode {
    /// Bug: a lista de sinais embutida não é válida, ou uma leitura parou no meio.
    Internal,
    /// O arquivo não é um zip/jar válido.
    InvalidArchive,
    /// O arquivo passa do tamanho aceito.
    LimitExceeded,
}

/// Erro ao procurar sinais num jar.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Falha de leitura do disco.
    #[error("não deu para ler {}: {source}", path.display())]
    Read {
        /// Caminho do arquivo.
        path: PathBuf,
        /// Erro do sistema.
        #[source]
        source: std::io::Error,
    },
    /// Não é um zip válido.
    #[error("o arquivo não é um jar válido: {detail}")]
    InvalidArchive {
        /// O que há de errado, para o suporte técnico.
        detail: String,
    },
    /// O arquivo é maior do que o limite.
    #[error("o tamanho do arquivo passa do limite ({actual} > {limit})")]
    FileTooLarge {
        /// Limite configurado, em bytes.
        limit: u64,
        /// Tamanho encontrado, em bytes.
        actual: u64,
    },
    /// A lista de sinais não é válida.
    #[error("a lista de sinais não é válida: {0}")]
    InvalidList(String),
    /// O usuário cancelou no meio da leitura.
    #[error("operação cancelada")]
    Cancelled,
    /// Uma leitura em paralelo parou antes do fim.
    #[error("a leitura parou antes do fim")]
    Interrupted,
}

impl DomainError for Error {
    type Code = SecurityErrorCode;

    fn code(&self) -> DomainCode<SecurityErrorCode> {
        match self {
            Self::Read { .. } => DomainCode::Core(CoreErrorCode::Io),
            Self::InvalidArchive { .. } => DomainCode::Domain(SecurityErrorCode::InvalidArchive),
            Self::FileTooLarge { .. } => DomainCode::Domain(SecurityErrorCode::LimitExceeded),
            Self::Cancelled => DomainCode::Core(CoreErrorCode::Cancelled),
            Self::InvalidList(_) | Self::Interrupted => {
                DomainCode::Domain(SecurityErrorCode::Internal)
            }
        }
    }

    /// `path` (falha de disco), `limit` e `actual` (tamanho).
    fn params(&self) -> BTreeMap<String, String> {
        let mut params = BTreeMap::new();
        match self {
            Self::Read { path, .. } => {
                params.insert("path".to_owned(), path.display().to_string());
            }
            Self::FileTooLarge { limit, actual } => {
                params.insert("limit".to_owned(), limit.to_string());
                params.insert("actual".to_owned(), actual.to_string());
            }
            Self::InvalidArchive { .. }
            | Self::InvalidList(_)
            | Self::Cancelled
            | Self::Interrupted => {}
        }
        params
    }

    fn detail(&self) -> Option<String> {
        Some(error_chain(self))
    }

    /// Só a falha de disco pode passar tentando de novo (arquivo travado por outro programa).
    fn retryable(&self) -> bool {
        matches!(self, Self::Read { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codigos_e_parametros() {
        let read = Error::Read {
            path: PathBuf::from("mods").join("sodium.jar"),
            source: std::io::Error::other("negado"),
        };
        assert_eq!(read.code(), DomainCode::Core(CoreErrorCode::Io));
        assert!(read.params()["path"].ends_with("sodium.jar"));
        assert!(read.retryable());
        assert!(read.detail().is_some_and(|d| d.contains("negado")));

        let large = Error::FileTooLarge {
            limit: 10,
            actual: 11,
        };
        assert_eq!(
            large.code(),
            DomainCode::Domain(SecurityErrorCode::LimitExceeded)
        );
        assert_eq!(large.params()["actual"], "11");

        let invalid = Error::InvalidArchive {
            detail: "sem diretório central".into(),
        };
        assert_eq!(
            invalid.code(),
            DomainCode::Domain(SecurityErrorCode::InvalidArchive)
        );
        assert!(!invalid.retryable());

        let cancelled = Error::Cancelled;
        assert_eq!(cancelled.code(), DomainCode::Core(CoreErrorCode::Cancelled));
        assert!(!cancelled.retryable());

        for bug in [Error::InvalidList("x".into()), Error::Interrupted] {
            assert_eq!(bug.code(), DomainCode::Domain(SecurityErrorCode::Internal));
            assert!(bug.params().is_empty());
        }
    }

    #[test]
    fn codigo_serializa_em_maiusculas() {
        let json = serde_json::to_string(&SecurityErrorCode::InvalidArchive).expect("json");
        assert_eq!(json, "\"INVALID_ARCHIVE\"");
    }
}
