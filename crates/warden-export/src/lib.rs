//! Crate `warden-export`.
//!
//! Pré-visualização e exportação do pack (pasta, zip, .mrpack, CurseForge e pacote para
//! servidor).
//!
//! Esqueleto criado pela tarefa F0-01. O conteúdo vem das tarefas que o `docs/ROADMAP.md`
//! atribui a esta crate; a responsabilidade e os limites estão na ARCHITECTURE §3.

#![cfg_attr(test, allow(linker_messages))]

mod error;
mod formats;
mod native;
mod prism;
mod server_pack;

pub use error::{Error, ExportErrorCode, Result};
pub use formats::{
    CURSEFORGE_MANIFEST, CurseforgeRules, FormatAnalysis, FormatChoices, FormatExportResult,
    FormatItem, FormatLoss, FormatRequest, FormatValidation, ItemOrigin, ItemOutcome,
    LauncherFormat, Lookups, LossKind, MRPACK_INDEX, MRPACK_OVERRIDE_DIRS, MrpackArchive,
    MrpackEnv, MrpackFile, MrpackIndex, MrpackRules, StagedFormat, analyze_format,
    analyze_format_files, export_format, finish_format, read_mrpack, stage_format,
    validate_curseforge, validate_mrpack,
};
pub use native::{
    ExportAlert, ExportFormat, ExportPreview, ExportResult, ExportSource, Preflight, PreviewFile,
    PreviewFolder, exclude_from_pack, export, preview, read_source,
};
pub use prism::{
    PrismAnalysis, PrismBlockedMod, PrismLocalFile, PrismOptions, PrismResult, PrismServices,
    PrismSwap, STAGE_RESOLVE, STAGE_RESOLVE_LABEL, StagedPrism, analyze_prism, analyze_prism_files,
    curseforge_file_url, export_prism, finish_prism, stage_prism,
};
pub use server_pack::{
    JavaRange, LoaderDownload, ManualDownloads, STAGE_SERVER_MODS, STAGE_SERVER_MODS_LABEL,
    STAGE_SERVER_ZIP, STAGE_SERVER_ZIP_LABEL, ServerPackAnalysis, ServerPackContents,
    ServerPackDownloads, ServerPackFiles, ServerPackFolder, ServerPackOptions, ServerPackRequest,
    ServerPackResult, ServerPackStageRequest, ServerPackVariant, StagedServerPack, WaitFuture,
    analyze_server_pack, analyze_server_pack_files, export_server_pack, finish_server_pack,
    read_server_pack, stage_server_pack, unpack_server_pack,
};
