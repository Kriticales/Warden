//! Faixa de versões com o dialeto certo de cada descritor (R3 §6.4 item 6).
//!
//! - Fabric e Quilt: predicados do Fabric; uma lista é um OU entre predicados
//!   ([`crate::version::fabric`]).
//! - Forge, NeoForge e `@Mod.dependencies`: faixas Maven ([`crate::version::maven`]).
//! - `mcmod.info`: `mcversion` é texto livre, que o Forge antigo não confere; "1.12" vale para a
//!   linha 1.12 inteira, e "1.8-1.12.2" para todas as versões do intervalo.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::model::Loader;
use crate::version::fabric::{FabricVersion, VersionPredicate};
use crate::version::flexver;
use crate::version::maven::{MavenFlavor, MavenRange, loader_number};

/// Faixa de versões declarada por um mod, guardada como texto com o dialeto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "dialect", rename_all = "camelCase")]
pub enum VersionRange {
    /// Qualquer versão (campo de faixa ausente).
    Any,
    /// Predicados do Fabric; a versão precisa satisfazer **pelo menos um** (lista vazia não
    /// aceita nada, como no fabric-loader).
    Fabric {
        /// Predicados, como `>=0.14.21` ou `1.20.x`.
        predicates: Vec<String>,
    },
    /// Faixa Maven, como `[1.20.1,1.21)`.
    Maven {
        /// Especificação da faixa.
        spec: String,
    },
    /// Versão declarada em texto livre (`mcversion` do `mcmod.info`).
    Exact {
        /// A versão.
        version: String,
    },
}

/// Dialeto de uma faixa, para mensagens de erro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RangeDialect {
    /// Predicados do Fabric.
    Fabric,
    /// Faixas Maven.
    Maven,
}

/// Faixa que o loader recusaria.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("faixa de versões inválida ({dialect:?}) '{spec}': {message}")]
pub struct RangeError {
    /// Dialeto da faixa.
    pub dialect: RangeDialect,
    /// Texto da faixa, cortado com `…` se for longo demais.
    pub spec: String,
    /// Motivo, cortado do mesmo jeito.
    pub message: String,
}

impl RangeError {
    /// Quantos caracteres da faixa e do motivo o erro guarda: ele vai para avisos e telas, e o
    /// texto da faixa vem de um jar qualquer.
    const MAX_CHARS: usize = 200;

    fn new(dialect: RangeDialect, spec: &str, message: &str) -> Self {
        Self {
            dialect,
            spec: Self::clip(spec),
            message: Self::clip(message),
        }
    }

    fn clip(text: &str) -> String {
        match text.char_indices().nth(Self::MAX_CHARS) {
            Some((end, _)) => format!("{}…", &text[..end]),
            None => text.to_owned(),
        }
    }
}

impl VersionRange {
    /// Faixa Fabric com um predicado só.
    #[must_use]
    pub fn fabric(predicate: impl Into<String>) -> Self {
        Self::Fabric {
            predicates: vec![predicate.into()],
        }
    }

    /// Faixa Maven.
    #[must_use]
    pub fn maven(spec: impl Into<String>) -> Self {
        Self::Maven { spec: spec.into() }
    }

    /// Confere se a faixa é aceita pelo loader, sem avaliar nenhuma versão (faixas Maven com a
    /// variante padrão, [`MavenFlavor::V3_8_5`]).
    pub fn validate(&self) -> Result<(), RangeError> {
        self.validate_with(MavenFlavor::default())
    }

    /// Como [`VersionRange::validate`], com as regras Maven de uma variante.
    pub fn validate_with(&self, flavor: MavenFlavor) -> Result<(), RangeError> {
        match self {
            Self::Any | Self::Exact { .. } => Ok(()),
            Self::Fabric { predicates } => {
                for p in predicates {
                    VersionPredicate::parse(p)
                        .map_err(|e| RangeError::new(RangeDialect::Fabric, p, &e.to_string()))?;
                }
                Ok(())
            }
            Self::Maven { spec } => MavenRange::parse_with(spec, flavor)
                .map(|_| ())
                .map_err(|e| RangeError::new(RangeDialect::Maven, spec, &e.to_string())),
        }
    }

    /// `true` se `version` está na faixa, avaliada no dialeto da faixa (faixas Maven com a
    /// variante padrão, [`MavenFlavor::V3_8_5`]; para o loader do pack, use
    /// [`VersionRange::matches_with`] com [`MavenFlavor::for_forge`] ou
    /// [`MavenFlavor::for_neoforge`]).
    ///
    /// Erro quando a faixa é inválida ou, no Fabric, quando a versão é vazia.
    pub fn matches(&self, version: &str) -> Result<bool, RangeError> {
        self.matches_with(version, MavenFlavor::default())
    }

    /// Como [`VersionRange::matches`], com as regras Maven de uma variante.
    pub fn matches_with(&self, version: &str, flavor: MavenFlavor) -> Result<bool, RangeError> {
        match self {
            Self::Any => Ok(true),
            Self::Exact { version: declared } => Ok(declared_matches(declared, version, flavor)),
            Self::Fabric { predicates } => {
                let fabric_error = |spec: &str, message: String| {
                    RangeError::new(RangeDialect::Fabric, spec, &message)
                };
                let candidate = FabricVersion::parse(version, false)
                    .map_err(|e| fabric_error(version, e.to_string()))?;
                let mut any = false;
                for p in predicates {
                    let predicate =
                        VersionPredicate::parse(p).map_err(|e| fabric_error(p, e.to_string()))?;
                    any |= predicate.test(&candidate);
                }
                Ok(any)
            }
            Self::Maven { spec } => {
                let range = MavenRange::parse_with(spec, flavor)
                    .map_err(|e| RangeError::new(RangeDialect::Maven, spec, &e.to_string()))?;
                Ok(range.contains_text(version))
            }
        }
    }

    /// `true` se a faixa Maven aceita alguma das versões que o loader tolera (um dos campos de
    /// [`LoaderTolerance`]).
    #[must_use]
    pub fn tolerates(&self, versions: &[&str], flavor: MavenFlavor) -> bool {
        matches!(self, Self::Maven { .. })
            && versions
                .iter()
                .any(|version| self.matches_with(version, flavor) == Ok(true))
    }

    /// `true` se o `mcversion` declarado é da mesma linha do Minecraft que `version` (1.12.1 e
    /// 1.12.2), mesmo em outra correção. Sempre `false` nas faixas que o loader confere.
    #[must_use]
    pub fn same_minecraft_line(&self, version: &str) -> bool {
        let (Self::Exact { version: declared }, Some(target)) =
            (self, LegacyRelease::parse(version))
        else {
            return false;
        };
        LegacyRelease::all_in(declared).any(|release| release.minor == target.minor)
    }
}

/// Versões que o loader aceita no lugar da instalada quando a faixa do mod recusa a verdadeira.
///
/// É a `VersionSupportMatrix` do Forge e do NeoForge (ADR-0084): na 1.21.1, por exemplo, o mod
/// que declara `[1.21,1.21.1)` carrega. Vale só para as faixas Maven dos descritores deles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoaderTolerance {
    /// Outras versões do Minecraft (dependência `minecraft`).
    pub minecraft: &'static [&'static str],
    /// Outras versões do loader (dependência `forge` ou `neoforge`).
    pub loader: &'static [&'static str],
}

impl LoaderTolerance {
    /// A tolerância de uma versão do loader (`47.2.0`, ou `1.20.1-47.2.0`) numa versão do
    /// Minecraft; vazia quando ele não tem nenhuma. Cada linha vale a partir da versão do loader
    /// que a trouxe: o Forge 47.2.14 ainda recusa o que o 47.2.16 aceita.
    #[must_use]
    pub fn of(loader: Loader, minecraft: &str, loader_version: &str) -> Self {
        let (since, minecraft, loader): (&str, &[&str], &[&str]) = match (loader, minecraft) {
            // No NeoForge, todas as versões publicadas destas duas linhas já têm a tabela.
            (Loader::NeoForge, "1.21.1") => ("0", &["1.21"], &["21.0.166"]),
            (Loader::NeoForge, "1.21.8") => ("0", &["1.21.7"], &["21.7.26-beta"]),
            (Loader::Forge, "1.16.4") => ("35.0.5", &["1.16.3"], &["34.1.42"]),
            (Loader::Forge, "1.16.5") => ("36.0.0", &["1.16.3", "1.16.4"], &["34.1.42", "35.1.37"]),
            (Loader::Forge, "1.19.2") => ("43.0.3", &["1.19.1"], &["42.0.9"]),
            (Loader::Forge, "1.20.1") => ("47.2.16", &[], &["47.1.79"]),
            (Loader::Forge, "1.21.1") => ("52.0.1", &["1.21"], &["51.0.33"]),
            _ => return Self::default(),
        };
        if flexver::compare(&loader_number(loader_version), since) == Ordering::Less {
            return Self::default();
        }
        Self { minecraft, loader }
    }
}

/// Avalia o `mcversion`: serve se alguma versão citada no texto servir, se o texto não citar
/// nenhuma versão do Minecraft ou se a versão estiver num intervalo (`1.8-1.12.2`) ou numa faixa
/// Maven (`[1.8,1.13)`).
///
/// A faixa Maven só acrescenta: sozinha, `[1.8,1.12]` recusaria a 1.12.2, e "1.12" vale para a
/// linha inteira.
fn declared_matches(declared: &str, version: &str, flavor: MavenFlavor) -> bool {
    if declared == version {
        return true;
    }
    let Some(target) = LegacyRelease::parse(version) else {
        return false;
    };
    let declared = declared.trim();
    let mut releases = LegacyRelease::all_in(declared).peekable();
    releases.peek().is_none()
        || releases.any(|release| release.covers(target))
        || LegacyRelease::interval_covers(declared, target)
        || declared.starts_with(['[', '('])
            && MavenRange::parse_with(declared, flavor)
                .is_ok_and(|range| range.contains_text(version))
}

/// Versão `1.x` ou `1.x.y` do Minecraft, as que existem na época do `mcmod.info`.
#[derive(Debug, Clone, Copy)]
struct LegacyRelease {
    minor: u32,
    patch: Option<u32>,
}

impl LegacyRelease {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix("1.")?.split('.');
        let minor = parts.next()?.parse().ok()?;
        let patch = match parts.next() {
            Some(patch) => Some(patch.parse().ok()?),
            None => None,
        };
        parts.next().is_none().then_some(Self { minor, patch })
    }

    /// As versões citadas num texto livre (`1.8-1.12.2`, `[1.12,1.13)`, `1.12.x`).
    fn all_in(text: &str) -> impl Iterator<Item = Self> {
        text.split(|c: char| !c.is_ascii_digit() && c != '.')
            .filter_map(|piece| Self::parse(piece.trim_matches('.')))
    }

    /// `true` se duas versões ligadas por `-` (`1.8-1.12.2`, `1.8 - 1.12`, `1.8-1.12.x`) têm
    /// `target` entre elas, com as pontas; a de cima sem correção (`1.12` ou `1.12.x`) vale para
    /// a linha inteira.
    fn interval_covers(text: &str, target: Self) -> bool {
        let pieces: Vec<&str> = text.split('-').map(str::trim).collect();
        let not_version = |c: char| !c.is_ascii_digit() && c != '.';
        pieces.windows(2).any(|pair| {
            let [left, right] = pair else { return false };
            let low = left
                .trim_end_matches(['x', 'X', '*'])
                .trim_end_matches('.')
                .rsplit(not_version)
                .next()
                .and_then(Self::parse);
            // De `1.12.x` sobra `1.12.`, que é a linha 1.12.
            let high = right
                .split(not_version)
                .next()
                .and_then(|piece| Self::parse(piece.trim_end_matches('.')));
            let (Some(low), Some(high)) = (low, high) else {
                return false;
            };
            low.first() <= target.first() && (target.first() <= high.first() || high.covers(target))
        })
    }

    /// Linha e correção, para comparar; sem correção, é a primeira versão da linha (1.12 é 1.12.0).
    fn first(self) -> (u32, u32) {
        (self.minor, self.patch.unwrap_or(0))
    }

    /// `1.12` vale para toda a linha 1.12; `1.12.1`, só para ela.
    fn covers(self, target: Self) -> bool {
        self.minor == target.minor
            && self
                .patch
                .is_none_or(|patch| patch == target.patch.unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avalia_cada_dialeto() {
        assert_eq!(VersionRange::Any.matches("qualquer"), Ok(true));
        assert_eq!(
            VersionRange::Exact {
                version: "1.7.10".into()
            }
            .matches("1.7.10"),
            Ok(true)
        );
        let or = VersionRange::Fabric {
            predicates: vec!["1.20.x".into(), ">=1.21 <1.21.2".into()],
        };
        assert_eq!(or.matches("1.20.4"), Ok(true));
        assert_eq!(or.matches("1.21.1"), Ok(true));
        assert_eq!(or.matches("1.21.2"), Ok(false));
        let empty = VersionRange::Fabric { predicates: vec![] };
        assert_eq!(empty.matches("1.0"), Ok(false));
        assert_eq!(
            VersionRange::maven("[1.20.1,1.21)").matches("1.20.1"),
            Ok(true)
        );
        assert_eq!(
            VersionRange::maven("[1.20.1,1.21)").matches("1.21"),
            Ok(false)
        );
    }

    /// O `mcversion` é texto livre, que nenhum loader confere (jars reais escrevem "1.12").
    #[test]
    fn mcversion_vale_para_a_linha_e_aceita_texto_livre() {
        let accepts = |text: &str, version: &str| {
            VersionRange::Exact {
                version: text.into(),
            }
            .matches(version)
            .expect("mcversion não tem faixa inválida")
        };
        for (text, version) in [
            ("1.12", "1.12.2"),
            ("1.12", "1.12"),
            ("1.7", "1.7.10"),
            ("1.12.x", "1.12.2"),
            ("1.12.2-14.23.5.2864", "1.12.2"),
            ("1.8-1.12.2", "1.12.2"),
            ("Minecraft 1.12.1, 1.12.2", "1.12.2"),
            // Intervalo: as versões do meio também, e a ponta de cima sem correção é a linha toda.
            ("1.8-1.12.2", "1.10.2"),
            ("1.8 - 1.12", "1.12.2"),
            ("Minecraft 1.8 - 1.12", "1.9.4"),
            // Uma ponta escrita como linha inteira.
            ("1.8-1.12.x", "1.10.2"),
            ("1.8.x-1.12.x", "1.10.2"),
            ("1.8.*-1.12.*", "1.12.2"),
            ("[1.8,1.13)", "1.10.2"),
            ("[1.7.10,)", "1.12.2"),
            // Lidas só como faixa Maven, estas duas recusariam a 1.12.2.
            ("[1.12]", "1.12.2"),
            ("[1.8,1.12]", "1.12.2"),
            // Sem versão reconhecível, nada a acusar.
            ("@MCVERSION@", "1.12.2"),
            ("14.23.5.2864", "1.12.2"),
        ] {
            assert!(accepts(text, version), "{text} em {version}");
        }
        for (text, version) in [
            ("1.12", "1.11.2"),
            ("1.12", "1.120"),
            ("1.12", "1.1"),
            ("1.12.1", "1.12.2"),
            ("1.12.2", "1.12"),
            ("1.7.10", "1.12.2"),
            ("1.8-1.10", "1.12.2"),
            ("1.8-1.12.x", "1.13"),
            ("1.8.x-1.12.x", "1.7.10"),
            ("1.8.9-1.12.1", "1.12.2"),
            ("1.8.9-1.12.1", "1.8.8"),
            ("1.12.2-1.8", "1.10.2"),
            ("1.8, 1.12.2", "1.10.2"),
            ("[1.12,1.13)", "1.7.10"),
            ("[1.8,1.13", "1.10.2"),
        ] {
            assert!(!accepts(text, version), "{text} em {version}");
        }
    }

    #[test]
    fn tolerancia_e_so_da_versao_e_do_loader_certos() {
        let flavor = MavenFlavor::default();
        let old = VersionRange::maven("[1.21,1.21.1)");
        let tolerated = |loader, minecraft, version| {
            old.tolerates(
                LoaderTolerance::of(loader, minecraft, version).minecraft,
                flavor,
            )
        };
        assert!(tolerated(Loader::NeoForge, "1.21.1", "21.1.1"));
        assert!(tolerated(Loader::Forge, "1.21.1", "52.1.0"));
        assert!(!tolerated(Loader::NeoForge, "1.21.4", "21.4.156"));
        assert!(!tolerated(Loader::Fabric, "1.21.1", "0.16.14"));
        assert!(!VersionRange::fabric("1.21").tolerates(&["1.21"], flavor));
        // Faixa inválida não é tolerada.
        assert!(!VersionRange::maven("[1.21").tolerates(&["1.21"], flavor));
    }

    /// A última versão publicada do Forge sem a linha e a primeira com ela, conferidas na classe
    /// `VersionSupportMatrix` dos jars do Maven.
    #[test]
    fn tolerancia_comeca_na_versao_do_loader_que_a_trouxe() {
        for (minecraft, before, first) in [
            ("1.16.4", "35.0.4", "35.0.5"),
            ("1.19.2", "43.0.2", "43.0.3"),
            ("1.20.1", "47.2.14", "47.2.16"),
            ("1.21.1", "52.0.0", "52.0.1"),
        ] {
            let of = |version: &str| LoaderTolerance::of(Loader::Forge, minecraft, version);
            assert_eq!(of(before), LoaderTolerance::default(), "{before}");
            assert_ne!(of(first), LoaderTolerance::default(), "{first}");
            assert_eq!(of(&format!("{minecraft}-{first}")), of(first));
        }
        // A ordem é a dos números, não a do texto: a 47.2.9 vem antes da 47.2.16.
        assert_eq!(
            LoaderTolerance::of(Loader::Forge, "1.20.1", "47.2.9"),
            LoaderTolerance::default()
        );
        // A 1.16.4 não tolera ela mesma: a linha da 35.1.37 é só da 1.16.5.
        assert_eq!(
            LoaderTolerance::of(Loader::Forge, "1.16.4", "35.1.37").loader,
            ["34.1.42"]
        );
        assert_eq!(
            LoaderTolerance::of(Loader::Forge, "1.16.5", "36.0.0").loader,
            ["34.1.42", "35.1.37"]
        );
    }

    /// Sem uma versão do loader que dê para ler, vale só a faixa do mod.
    #[test]
    fn versao_do_loader_ilegivel_nao_tolera_nada() {
        for (loader, minecraft) in [
            (Loader::Forge, "1.16.5"),
            (Loader::Forge, "1.20.1"),
            (Loader::Forge, "1.21.1"),
            (Loader::NeoForge, "1.21.1"),
            (Loader::NeoForge, "1.21.8"),
        ] {
            for version in ["", "abc"] {
                assert_eq!(
                    LoaderTolerance::of(loader, minecraft, version),
                    LoaderTolerance::default(),
                    "{loader:?} {minecraft} '{version}'"
                );
            }
        }
    }

    #[test]
    fn neoforge_1_21_8_tolera_a_1_21_7_desde_a_primeira_beta() {
        for version in ["21.8.0-beta", "21.8.47"] {
            let tolerance = LoaderTolerance::of(Loader::NeoForge, "1.21.8", version);
            assert_eq!(tolerance.minecraft, ["1.21.7"], "{version}");
            assert_eq!(tolerance.loader, ["21.7.26-beta"], "{version}");
        }
    }

    #[test]
    fn faixas_invalidas_viram_erro() {
        let bad = VersionRange::fabric(">=1.x");
        assert!(bad.validate().is_err());
        assert!(bad.matches("1.0").is_err());
        assert!(VersionRange::fabric("1.0").matches("").is_err());
        let bad = VersionRange::maven("[1.0");
        let err = bad.validate().expect_err("inválida");
        assert_eq!(err.dialect, RangeDialect::Maven);
        assert!(err.to_string().contains("[1.0"));
        assert!(VersionRange::maven("[1.0,2.0)").validate().is_ok());
        assert!(VersionRange::Any.validate().is_ok());
        let open = VersionRange::maven("(,)");
        assert!(open.validate().is_err());
        assert!(open.validate_with(MavenFlavor::V3_8_8).is_ok());
        assert_eq!(open.matches_with("1.0", MavenFlavor::V3_8_8), Ok(true));
        assert!(open.matches("1.0").is_err());
    }

    /// O erro vai para avisos e telas: não leva junto um texto gigante vindo do jar.
    #[test]
    fn erro_de_faixa_corta_o_texto_longo() {
        let long = "ã".repeat(5_000);
        for bad in [
            VersionRange::maven(format!("[{long}")),
            VersionRange::fabric(format!(">{long}")),
        ] {
            let err = bad.validate().expect_err("inválida");
            assert!(err.spec.ends_with("ã…"), "{}", err.spec);
            assert_eq!(err.spec.chars().count(), RangeError::MAX_CHARS + 1);
            assert!(err.message.chars().count() <= RangeError::MAX_CHARS + 1);
        }
    }

    #[test]
    fn serializa_com_o_dialeto() {
        let json = serde_json::to_string(&VersionRange::maven("[47,)")).expect("json");
        assert_eq!(json, r#"{"dialect":"maven","spec":"[47,)"}"#);
        let back: VersionRange = serde_json::from_str(&json).expect("volta");
        assert_eq!(back, VersionRange::maven("[47,)"));
        assert_eq!(
            serde_json::to_string(&VersionRange::Any).expect("json"),
            r#"{"dialect":"any"}"#
        );
    }
}
