//! Manutenção de mods (T29, ADR-0042). O app fornece os lotes bem-sucedidos, o relógio
//! e o catálogo. Falha de rede não é lote vazio e nunca chega à classificação.
//! A lista curada de obsoletos continua independente, no pré-teste.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;
use time::{Date, Month, OffsetDateTime, UtcOffset};
use warden_catalog::MinecraftVersions;
use warden_curseforge::{File, Mod};
use warden_modrinth::{Project, ProjectStatus};

use crate::{Evidence, Finding, ItemRef, RuleCode, Severity, Source};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    meses_sem_atualizacao: u32,
}

static POLICY: LazyLock<Policy> = LazyLock::new(|| {
    // O arquivo é embutido, validado nos testes e não depende dos dados do usuário.
    #[allow(clippy::expect_used)]
    toml::from_str(include_str!("../../data/maintenance.toml")).expect("maintenance.toml inválido")
});

/// Índice das versões finais, na ordem da Mojang. Sem manifesto não se deduz falta de suporte.
#[derive(Default)]
pub struct Releases<'a> {
    latest: Option<&'a str>,
    order: HashMap<&'a str, usize>,
}

impl<'a> From<&'a MinecraftVersions> for Releases<'a> {
    fn from(catalog: &'a MinecraftVersions) -> Self {
        Self {
            latest: catalog.latest_release.as_deref(),
            order: catalog
                .releases()
                .enumerate()
                .map(|(i, v)| (v.id.as_str(), i))
                .collect(),
        }
    }
}

impl Releases<'_> {
    fn older<'a>(&self, versions: &'a [String]) -> Option<&'a str> {
        let latest = self.order.get(self.latest?)?;
        let (position, id) = versions
            .iter()
            .filter_map(|id| Some((self.order.get(id.as_str())?, id.as_str())))
            .min_by_key(|(index, _)| *index)?;
        (position > latest).then_some(id)
    }
}

/// Só os dados do Modrinth podem entrar no cache persistente da manutenção.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthEvidence {
    project_found: bool,
    archived: bool,
    updated: Option<String>,
    versions: Vec<String>,
    file_found: bool,
}

impl ModrinthEvidence {
    /// `None` e `false` significam omissão do ID e do hash em lotes que responderam.
    #[must_use]
    pub fn new(project: Option<&Project>, file_found: bool) -> Self {
        Self {
            project_found: project.is_some(),
            archived: project.is_some_and(|p| p.status == ProjectStatus::Archived),
            updated: project
                .map(|p| p.updated.clone())
                .filter(|date| !date.is_empty()),
            versions: project.map(|p| p.game_versions.clone()).unwrap_or_default(),
            file_found,
        }
    }
}

/// Resposta para um mod. Deliberadamente sem serialização, pois pode vir da CurseForge.
#[derive(Debug, Clone)]
pub struct Observation {
    source: Source,
    file_problem: Option<String>,
    project_problem: Option<String>,
    archived: Option<String>,
    latest_file: Option<String>,
    versions: Vec<String>,
}

impl From<ModrinthEvidence> for Observation {
    fn from(data: ModrinthEvidence) -> Self {
        Self {
            source: Source::Modrinth,
            file_problem: (!data.file_found).then(|| "hash".into()),
            project_problem: (!data.project_found).then(|| "id".into()),
            archived: data.archived.then(|| "status=archived".into()),
            latest_file: data.updated,
            versions: data.versions,
        }
    }
}

impl Observation {
    /// Projeto e arquivo da CurseForge, buscados separadamente. A distribuição bloqueada
    /// (`downloadUrl` nulo) por si só não significa remoção.
    #[must_use]
    pub fn curseforge(project: Option<&Mod>, file: Option<&File>) -> Self {
        let file_problem = match file {
            None => Some("id".into()),
            Some(f) if !f.is_available => Some("isAvailable=false".into()),
            Some(f) if matches!(f.file_status, 5..=8 | 12) => {
                Some(format!("fileStatus={}", f.file_status))
            }
            Some(_) => None,
        };
        // O `isAvailable` do projeto não entra: ele só diz se o projeto aparece na busca, e vem
        // falso em abandonado e em parte dos aprovados, com o arquivo no ar (ADR-0306).
        let project_problem = match project {
            None => Some("id".into()),
            Some(p) if p.status == 9 => Some("status=9".into()),
            Some(_) => None,
        };
        let files = project.into_iter().flat_map(|p| &p.latest_files);
        let latest_file = files
            .clone()
            .filter_map(|f| f.file_date.as_ref())
            .filter_map(|date| Some((parse_date(date)?, date)))
            .max_by_key(|(time, _)| *time)
            .map(|(_, date)| date.clone());
        let versions = project
            .into_iter()
            .flat_map(|p| &p.latest_files_indexes)
            .map(|index| index.game_version.clone())
            .chain(files.flat_map(|f| f.game_versions.iter().cloned()))
            .collect();
        Self {
            source: Source::CurseForge,
            file_problem,
            project_problem,
            archived: project
                .filter(|p| matches!(p.status, 7 | 8))
                .map(|p| format!("status={}", p.status)),
            latest_file,
            versions,
        }
    }

    /// Data informada pela plataforma, mesmo se outra situação for mais grave.
    #[must_use]
    pub fn latest_file(&self) -> Option<&str> {
        self.latest_file.as_deref()
    }

    /// Uma situação por mod, por gravidade. `checked` é quando a plataforma respondeu: o tempo
    /// parado é contado até ali, porque uma resposta guardada não diz o que saiu depois. No dia
    /// exato do limite ainda não passou dele.
    #[must_use]
    pub fn classify(
        &self,
        path: &str,
        checked: SystemTime,
        releases: &Releases<'_>,
    ) -> Option<Finding> {
        let (code, severity, field) = if let Some(reason) = &self.file_problem {
            ("E_MAINT_FILE_REMOVED", Severity::Error, reason.clone())
        } else if let Some(reason) = &self.project_problem {
            ("W_MAINT_PROJECT_REMOVED", Severity::Warning, reason.clone())
        } else if let Some(reason) = &self.archived {
            ("W_MAINT_ARCHIVED", Severity::Warning, reason.clone())
        } else if let Some(date) = self.stale(checked) {
            let field = match self.source {
                Source::Modrinth => "updated",
                Source::CurseForge => "latestFiles.fileDate",
            };
            ("I_MAINT_STALE", Severity::Info, format!("{field}={date}"))
        } else {
            let last = releases.older(&self.versions)?;
            let field = match self.source {
                Source::Modrinth => "game_versions",
                Source::CurseForge => "latestFilesIndexes.gameVersion",
            };
            (
                "I_MAINT_NO_LATEST_MC",
                Severity::Info,
                format!("{field}={last}"),
            )
        };
        let url = match (self.source, severity) {
            (Source::Modrinth, Severity::Error) => "https://api.modrinth.com/v2/version_files",
            (Source::Modrinth, _) => "https://api.modrinth.com/v2/projects",
            (Source::CurseForge, Severity::Error) => "https://api.curseforge.com/v1/mods/files",
            (Source::CurseForge, _) => "https://api.curseforge.com/v1/mods",
        };
        let evidence = Evidence::Api {
            source: self.source,
            url: url.into(),
            field: field.clone(),
        };
        // A CurseForge separa "abandonado" (estado 8) de "inativo": o texto é outro.
        let title = if field == "status=8" {
            "W_MAINT_ABANDONED"
        } else {
            code
        };
        let mut finding = Finding::new(RuleCode::parse(code)?, severity, title, evidence)
            .with_item(ItemRef::Metafile { path: path.into() })
            .with_param("field", field);
        if code == "I_MAINT_NO_LATEST_MC" {
            finding = finding.with_param("supported", releases.older(&self.versions)?);
        }
        if code == "E_MAINT_FILE_REMOVED" && self.project_problem.is_some() {
            finding = finding.with_param("projectRemoved", "true");
        }
        Some(finding)
    }

    fn stale(&self, checked: SystemTime) -> Option<&str> {
        let date = self.latest_file()?;
        let last = parse_date(date)?.checked_to_offset(UtcOffset::UTC)?;
        let limit = add_months(last, POLICY.meses_sem_atualizacao)?;
        (OffsetDateTime::from(checked) > limit).then_some(date)
    }
}

/// Uma data RFC 3339, como as duas plataformas as mandam.
fn parse_date(text: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

/// A mesma hora, `months` meses de calendário depois. O dia que o mês de chegada não tem vira o
/// último dele (31 de agosto + 18 meses é o último dia de fevereiro).
fn add_months(date: OffsetDateTime, months: u32) -> Option<OffsetDateTime> {
    // Meses contados desde o ano zero, com janeiro valendo 0.
    let elapsed = i64::from(date.year()) * 12 + i64::from(u8::from(date.month())) - 1;
    let total = elapsed + i64::from(months);
    let year = i32::try_from(total.div_euclid(12)).ok()?;
    let month = Month::try_from(u8::try_from(total.rem_euclid(12)).ok()? + 1).ok()?;
    let day = date.day().min(month.length(year));
    Some(date.replace_date(Date::from_calendar_date(year, month, day).ok()?))
}

#[cfg(test)]
mod tests;
