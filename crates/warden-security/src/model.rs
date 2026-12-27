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

/// O que não deu para ler num jar. Não diz nada sobre ele ser malicioso, só que a leitura não foi
/// completa.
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
    /// Classe malformada: só o que dá para ver sem as instruções foi conferido, ou nem isso.
    UnreadableClass,
    /// Arquivo que o zip não deixa abrir (compressão desconhecida, marcado como cifrado...).
    UnreadableFile,
    /// Jar embutido ilegível.
    UnreadableJar,
    /// Jar embutido fundo demais: não foi aberto.
    TooDeep,
    /// A leitura parou no limite de tamanho descompactado.
    SizeLimit,
    /// A leitura parou no limite de arquivos.
    EntryLimit,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct JarReport {
    /// Versão da lista usada ([`crate::SignatureList::version`]).
    pub list_version: String,
    /// Hashes do jar de cima.
    pub hashes: JarHashes,
    /// Tudo o que foi visto, dos dois níveis, os sinais conhecidos primeiro. Para mostrar, use
    /// [`Self::findings_for`].
    pub findings: Vec<Finding>,
    /// Quantos achados ficaram de fora por repetirem demais a mesma regra.
    pub omitted: u32,
    /// O que não deu para ler.
    pub issues: Vec<ScanIssue>,
}

impl JarReport {
    /// Os achados que valem para um jar desta origem: num arquivo oficial, só os sinais
    /// conhecidos (ADR-0040: mods legítimos fazem o que os pontos de atenção descrevem).
    pub fn findings_for(&self, origin: Origin) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(move |finding| {
            finding.level == Level::KnownSignal || origin == Origin::Unofficial
        })
    }

    /// Há algum sinal de programa malicioso conhecido.
    #[must_use]
    pub fn has_known_signal(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.level == Level::KnownSignal)
    }
}
