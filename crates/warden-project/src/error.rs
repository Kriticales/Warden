//! Erros estáveis do serviço de packs.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use warden_core::{CoreErrorCode, DomainCode, DomainError};

/// Resultado do serviço de packs.
pub type Result<T> = std::result::Result<T, Error>;

/// Códigos do domínio `project`; somente acréscimos são compatíveis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProjectErrorCode {
    /// Invariante interna quebrada.
    Internal,
    /// Nome ou campo inválido.
    InvalidInput,
    /// Destino já contém arquivos.
    DestinationNotEmpty,
    /// Pack não registrado.
    PackNotFound,
    /// Pasta de um pack registrado desapareceu.
    FolderMissing,
    /// Manifesto não é um packwiz válido.
    InvalidPack,
    /// Loader não suportado ou múltiplo.
    UnsupportedLoader,
    /// A versão escolhida não pertence ao catálogo do loader.
    InvalidLoaderVersion,
    /// Pasta ou identificador já registrado.
    AlreadyRegistered,
    /// Arquivo mudou entre planejamento e escrita.
    PackChangedExternally,
    /// Algo que a operação usou mudou no pack enquanto ela consultava a internet; nada foi gravado
    /// (ADR-0078). Parâmetro `path`, quando foi um item.
    PackChangedMeanwhile,
    /// Repositório está em estado somente leitura.
    ReadOnly,
    /// A confirmação para apagar não corresponde ao nome do pack.
    TrashConfirmation,
    /// A Lixeira do sistema recusou um item da limpeza ou da remoção, que continua na pasta do
    /// pack (parâmetro `path`; ADR-0081).
    TrashFailed,
    /// O item pedido não está no inventário do pack.
    ItemNotFound,
    /// Uma fonte (Modrinth, CurseForge) não respondeu ou deu erro; parâmetro `source`
    /// (SPEC T08; ARCHITECTURE §17).
    SearchSourceUnavailable,
    /// O arquivo de config mudou no disco desde que foi aberto (concorrência otimista, C-02).
    FileChangedOnDisk,
    /// O arquivo de config pedido não existe mais.
    ConfigNotFound,
    /// O arquivo de config só abre para leitura (binário, acima de 2 MB ou fora de UTF-8).
    ConfigNotEditable,
    /// Um arquivo de config não pôde ser lido ou gravado (preso por outro programa, sem
    /// permissão), e nada foi mudado (parâmetro `path`).
    ConfigFileFailed,
}

/// Erro do serviço de packs, com parâmetro opcional para a frase da interface.
#[derive(Debug, thiserror::Error)]
#[error("{detail}")]
pub struct Error {
    /// Código estável.
    pub code: ProjectErrorCode,
    /// Detalhe técnico, sem segredos.
    pub detail: String,
    /// Parâmetros para tradução.
    pub params: BTreeMap<String, String>,
    /// A falha do packwiz que causou este erro, para a interface dizer o motivo real.
    packwiz: Option<Box<warden_packwiz_cli::Error>>,
}

impl Error {
    /// Cria um erro com detalhe técnico.
    pub fn new(code: ProjectErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            params: BTreeMap::new(),
            packwiz: None,
        }
    }

    /// Acrescenta ao detalhe técnico o que a reversão não conseguiu devolver ao estado
    /// anterior. Vai na frente: a saída do packwiz pode ser longa e o fim do detalhe é cortado.
    ///
    /// Um cancelamento com sobras vira [`ProjectErrorCode::Internal`]: várias telas não mostram
    /// cancelamentos, e o usuário não saberia do arquivo que não voltou.
    #[must_use]
    pub(crate) fn not_undone(mut self, items: &[String]) -> Self {
        if !items.is_empty() {
            self.detail = format!(
                "não foi possível desfazer: {}\n{}",
                items.join(", "),
                self.detail
            );
            if self.code() == DomainCode::Core(CoreErrorCode::Cancelled) {
                self.packwiz = None;
            }
        }
        self
    }

    /// A falha do packwiz por trás deste erro, se foi ele que falhou. O código, os parâmetros
    /// e o "vale tentar de novo" dela chegam à interface (ARCHITECTURE §6.5, item 6).
    #[must_use]
    pub fn packwiz(&self) -> Option<&warden_packwiz_cli::Error> {
        self.packwiz.as_deref()
    }

    /// Acrescenta um parâmetro de tradução.
    #[must_use]
    pub fn param(mut self, key: &str, value: impl Into<String>) -> Self {
        self.params.insert(key.to_owned(), value.into());
        self
    }
}

impl From<warden_packwiz_cli::Error> for Error {
    fn from(error: warden_packwiz_cli::Error) -> Self {
        let detail = error.detail().unwrap_or_else(|| error.to_string());
        Self {
            packwiz: Some(Box::new(error)),
            ..Self::new(ProjectErrorCode::Internal, detail)
        }
    }
}

impl DomainError for Error {
    type Code = ProjectErrorCode;

    /// Cancelamento, tempo esgotado e falha de disco do packwiz saem com o código comum. Os
    /// códigos próprios dele não cabem neste enum: o app os lê por [`Error::packwiz`].
    fn code(&self) -> DomainCode<Self::Code> {
        match self.packwiz().map(DomainError::code) {
            Some(DomainCode::Core(code)) => DomainCode::Core(code),
            Some(DomainCode::Domain(_)) | None => DomainCode::Domain(self.code),
        }
    }
    fn params(&self) -> BTreeMap<String, String> {
        let mut params = self.packwiz().map(DomainError::params).unwrap_or_default();
        params.extend(self.params.clone());
        params
    }
    fn retryable(&self) -> bool {
        self.code == ProjectErrorCode::SearchSourceUnavailable
            || self.packwiz().is_some_and(DomainError::retryable)
    }
}
