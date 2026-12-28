//! O que a leitura de um jar devolve.

use serde::{Deserialize, Serialize};

/// Nível de uma regra da lista.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// "Sinal de programa malicioso conhecido": vale para qualquer jar. Na lista, `sinal`.
    #[serde(alias = "sinal")]
    KnownSignal,
    /// "Ponto de atenção": só vale para jars sem arquivo oficial. Na lista, `atencao`.
    #[serde(alias = "atencao")]
    Attention,
}

/// De onde vem o jar, para saber quais níveis valem. Quem decide é o chamador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// O hash confere com o arquivo oficial do Modrinth ou da CurseForge.
    Official,
    /// Não confere, ou não deu para conferir.
    Unofficial,
}

/// Algo da lista visto num jar, com a evidência.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// ID da regra em `data/signatures.toml`.
    pub rule: String,
    /// Nível da regra.
    pub level: Level,
    /// Caminho do jar embutido (`META-INF/jars/x.jar`; um dentro do outro, separados por `!/`).
    /// `None` no jar de cima.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nested_jar: Option<String>,
    /// Classe (`com.exemplo.Mod`) ou, nas regras por caminho, o arquivo dentro do jar. `None`
    /// quando o sinal é o hash do próprio jar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// Método em que apareceu, quando deu para saber.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// O trecho visto: o texto, a chamada (`java.lang.Runtime.exec`), o caminho ou o hash.
    pub excerpt: String,
    /// O texto do trecho estava escondido (montado byte a byte ou em Base64).
    pub hidden: bool,
}

/// O que não deu para ler num jar. Sozinho não quer dizer que ele seja malicioso, mas quer dizer que
/// a leitura não foi completa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ScanIssue {
    /// O que aconteceu.
    pub kind: IssueKind,
    /// Jar embutido em que aconteceu; `None` no jar de cima.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nested_jar: Option<String>,
    /// Arquivo dentro do jar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// Tipo de [`ScanIssue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum IssueKind {
    /// Classe malformada, no todo ou em algum método. O que deu para ler foi conferido.
    UnreadableClass,
    /// Arquivo que não abre, ou não até o fim (compressão desconhecida ou quebrada, jar cortado...).
    UnreadableFile,
    /// Jar embutido ilegível.
    UnreadableJar,
    /// Os carregadores de mods leriam coisas diferentes neste jar. Tudo o que algum deles veria foi
    /// conferido, mas um jar comum não é assim.
    AmbiguousArchive,
    /// Jar embutido fundo demais: não foi aberto.
    TooDeep,
    /// A leitura parou no limite de tamanho descompactado.
    SizeLimit,
    /// A leitura parou no limite de arquivos.
    EntryLimit,
    /// A leitura parou no limite de trabalho: o jar dá trabalho demais para o tamanho dele.
    WorkLimit,
}

/// Se o jar foi lido até o fim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Reading {
    /// Tudo o que podia ser código foi lido.
    Complete,
    /// Ficou parte sem ler: não ter achado nada não quer dizer que não há nada.
    Partial {
        /// O que não deu para ler. Nunca vazio.
        issues: Vec<ScanIssue>,
        /// Quantos outros problemas ficaram fora da lista.
        more: u32,
    },
}

impl Reading {
    pub(crate) fn new(issues: Vec<ScanIssue>, more: u32) -> Self {
        if issues.is_empty() {
            Self::Complete
        } else {
            Self::Partial { issues, more }
        }
    }

    /// Os problemas; vazio só na leitura completa.
    #[must_use]
    pub fn issues(&self) -> &[ScanIssue] {
        match self {
            Self::Complete => &[],
            Self::Partial { issues, .. } => issues,
        }
    }
}

/// O que dizer de um jar. São casos separados para "não achei nada" e "não consegui olhar tudo"
/// nunca se confundirem: uma leitura incompleta nunca é [`Self::NothingFound`].
///
/// **É isto que a interface recebe**, não o [`JarReport`]. Um jar que nem deu para abrir não tem
/// `Outcome`: a leitura dele devolve um erro, que também tem de aparecer como "não conferido".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Outcome {
    /// O jar foi lido até o fim e nada da lista apareceu.
    NothingFound,
    /// Nada apareceu no que deu para ler, mas ficou parte sem ler.
    NotFullyRead,
    /// Algo da lista apareceu.
    Found {
        /// O que apareceu, os sinais conhecidos primeiro.
        findings: Vec<Finding>,
        /// O jar foi lido até o fim. Se não, pode haver mais.
        fully_read: bool,
    },
}

/// Hashes do arquivo, já calculados para a conferência com as plataformas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct JarHashes {
    /// SHA-1 (a CurseForge informa este).
    pub sha1: String,
    /// SHA-256 (a chave do cache e da confiança).
    pub sha256: String,
    /// SHA-512 (o Modrinth procura por este).
    pub sha512: String,
    /// Impressão digital da CurseForge (murmur2 sem espaços em branco).
    pub curseforge: u32,
}

/// Resultado da leitura de um jar e dos embutidos nele. Só depende dos bytes do jar e da lista.
///
/// É para o cache e para o diagnóstico. **Não vai para a interface:** em JSON ele leva `findings`, que
/// vazio pareceria um jar limpo mesmo numa leitura incompleta. O que se mostra é [`Self::outcome`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct JarReport {
    /// Versão da lista usada ([`crate::SignatureList::version`]).
    pub list_version: String,
    /// Hashes do jar de cima.
    pub hashes: JarHashes,
    /// Se o jar foi lido até o fim, e o que faltou.
    pub reading: Reading,
    /// Não é público de propósito: uma lista vazia parece "nada encontrado", o que só é verdade numa
    /// leitura completa.
    findings: Vec<Finding>,
    /// Quantos achados ficaram de fora por repetirem demais a mesma regra.
    pub omitted: u32,
}

impl JarReport {
    pub(crate) fn new(
        list_version: String,
        hashes: JarHashes,
        reading: Reading,
        findings: Vec<Finding>,
        omitted: u32,
    ) -> Self {
        Self {
            list_version,
            hashes,
            reading,
            findings,
            omitted,
        }
    }

    /// O que vale para um jar desta origem: num arquivo oficial, só os sinais conhecidos (ADR-0040:
    /// mods legítimos fazem o que os pontos de atenção descrevem).
    #[must_use]
    pub fn outcome(&self, origin: Origin) -> Outcome {
        let counts = |finding: &&Finding| {
            finding.level == Level::KnownSignal || origin == Origin::Unofficial
        };
        let findings: Vec<Finding> = self.findings.iter().filter(counts).cloned().collect();
        let fully_read = self.reading == Reading::Complete;
        match (findings.is_empty(), fully_read) {
            (false, _) => Outcome::Found {
                findings,
                fully_read,
            },
            (true, true) => Outcome::NothingFound,
            (true, false) => Outcome::NotFullyRead,
        }
    }

    /// Tudo o que apareceu, dos dois níveis e sem olhar a origem, para testes e diagnóstico. Vazio
    /// não quer dizer que o jar foi lido inteiro.
    #[must_use]
    pub fn all_findings(&self) -> &[Finding] {
        &self.findings
    }
}
