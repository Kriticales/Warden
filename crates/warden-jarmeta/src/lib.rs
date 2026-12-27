//! Crate `warden-jarmeta`.
//!
//! Lê os metadados de mods direto dos jars, sem extrair nada para o disco (R3 §4; ARCHITECTURE
//! §3): `fabric.mod.json` (com `jars[]` recursivo e `provides`), `quilt.mod.json` (para
//! identificar), `META-INF/mods.toml`, `META-INF/neoforge.mods.toml`,
//! `META-INF/jarjar/metadata.json`, `mcmod.info` tolerante, `META-INF/MANIFEST.MF` (coremods) e a
//! versão das classes Java. Tudo vira o modelo normalizado de [`JarMetadata`] (R3 §4.5).
//!
//! Também traz os avaliadores de faixa nos três dialetos ([`VersionRange`]: Fabric, Maven e
//! `@Mod.dependencies` em texto) e o `FlexVer` ([`version::flexver`]).
//!
//! O módulo [`lang`] lê os rótulos de config dos arquivos de idioma do jar (C-04).
//!
//! O módulo [`index`] monta os índices pacote → jar → mod e config de mixin → mod, com cache por
//! hash do jar (D-05). O módulo [`assets`] lista os IDs de itens, blocos, tags e receitas de um
//! jar para o editor de scripts (C-07). O módulo [`materials`] lê as tags de material, o minério
//! gerado e os nomes de itens, para achar os itens repetidos entre mods (W-09).
//!
//! Limites: a crate não decide nada sobre o pack (isso é do diagnóstico, `warden-diagnostics`) e
//! não acessa a rede.
//! Entrada é tratada como não confiável: nenhum pânico, nenhum arquivo descompactado além dos
//! [`Limits`].
//!
//! ```no_run
//! use std::path::Path;
//! use warden_jarmeta::{Limits, Loader, read_jar_file};
//!
//! let meta = read_jar_file(Path::new("mods/sodium.jar"), &Limits::default())?;
//! for module in meta.mods_for_loader(Loader::Fabric) {
//!     let accepts = module
//!         .minecraft
//!         .as_ref()
//!         .map_or(Ok(true), |range| range.matches("1.20.1"))?;
//!     println!("{} {:?} aceita 1.20.1: {accepts}", module.id, module.version);
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod assets;
mod descriptor;
mod error;
pub mod index;
pub mod lang;
mod lenient_json;
mod limits;
pub mod materials;
mod model;
mod range;
mod read;
mod text;
pub mod version;

pub use error::{Error, JarmetaErrorCode, LimitKind};
pub use limits::Limits;
pub use model::{
    ClassVersion, Dependency, DependencyKind, DescriptorKind, Environment, JarJarEntry,
    JarMetadata, LanguageLoader, LoadOrdering, Loader, ManifestInfo, ModMetadata, NestedJar, Side,
    Warning, WarningCode,
};
pub use range::{LoaderTolerance, RangeDialect, RangeError, VersionRange};
pub use read::{read_jar_bytes, read_jar_file};
pub use version::maven::MavenFlavor;
pub use version::mod_annotation::{ModAnnotationDependencies, parse_mod_dependencies};

/// Lê um JSON de dentro de um jar com a mesma tolerância dos descritores: BOM, comentários,
/// vírgula sobrando e quebra de linha dentro de texto. `None` se nem assim for JSON.
#[must_use]
pub fn parse_lenient_json(bytes: &[u8]) -> Option<serde_json::Value> {
    lenient_json::parse(&text::decode(bytes).text)
        .ok()
        .map(|parsed| parsed.value)
}
