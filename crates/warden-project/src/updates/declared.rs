//! O que as versões novas declaram contra o pack: as dependências obrigatórias que faltam e as
//! incompatibilidades com o que já está nele. É a mesma conferência em "Atualizar"
//! ([`super::run_plan`]) e em "Trocar de versão" ([`crate::change_version::plan_of`]).
//!
//! O projeto declarado é da fonte da versão, mas o pack pode tê-lo por outra: a Architectury da
//! CurseForge atende um mod do Modrinth. Quem não está no pack pela mesma fonte é procurado pela
//! identidade entre fontes ([`crate::dedup`]), como em Adicionar.

use std::collections::{BTreeMap, HashMap};

use warden_core::CancellationToken;

use super::{NewConflict, NewDependency};
use crate::add::{AddSources, DependencyKind, SourceVersion};
use crate::dedup::{Identity, PackItems};
use crate::inventory::ItemSource;
use crate::search::{ProjectKind, SourceId};

/// Um projeto declarado, como a fonte o descreve.
#[derive(Debug)]
pub(crate) struct DeclaredProject {
    pub(crate) kind: Option<ProjectKind>,
    pub(crate) slug: String,
    pub(crate) title: String,
}

/// Projetos declarados, por fonte e ID.
pub(crate) type DeclaredProjects = HashMap<(SourceId, String), DeclaredProject>;

/// Itens que declaram um projeto que o pack não tem pela mesma fonte.
#[derive(Debug, Default)]
struct DeclaredBy {
    required: Vec<String>,
    incompatible: Vec<String>,
}

/// O que foi declarado até aqui.
#[derive(Debug, Default)]
pub(crate) struct Declared {
    /// Ainda não achados no pack.
    absent: BTreeMap<(SourceId, String), DeclaredBy>,
    conflicts: Vec<NewConflict>,
}

impl Declared {
    /// Junta o que `version`, do item `name`, declara. `in_pack`: os projetos do pack na fonte
    /// dela (ID → nome do item).
    pub(crate) fn add(
        &mut self,
        name: &str,
        version: &SourceVersion,
        in_pack: &HashMap<String, String>,
    ) {
        for dependency in &version.dependencies {
            let Some(project) = dependency
                .project_id
                .as_deref()
                .filter(|project| *project != version.project_id)
            else {
                continue;
            };
            let known = in_pack.get(project);
            match (dependency.kind, known) {
                (DependencyKind::Optional, _) | (DependencyKind::Required, Some(_)) => {}
                (DependencyKind::Incompatible, Some(with)) => self.conflict(name, with),
                (DependencyKind::Required, None) => {
                    push_new(&mut self.absent(version.source, project).required, name);
                }
                (DependencyKind::Incompatible, None) => {
                    push_new(&mut self.absent(version.source, project).incompatible, name);
                }
            }
        }
    }

    fn absent(&mut self, source: SourceId, project: &str) -> &mut DeclaredBy {
        self.absent.entry((source, project.to_owned())).or_default()
    }

    fn conflict(&mut self, item: &str, with: &str) {
        let conflict = NewConflict {
            item: item.to_owned(),
            with: with.to_owned(),
        };
        if !self.conflicts.contains(&conflict) {
            self.conflicts.push(conflict);
        }
    }

    /// Os projetos de `source` que faltam achar: o que [`Declared::resolve`] precisa conhecer.
    pub(crate) fn absent_ids(&self, source: SourceId) -> Vec<String> {
        self.absent
            .keys()
            .filter(|(from, _)| *from == source)
            .map(|(_, id)| id.clone())
            .collect()
    }

    /// Acha no pack, por outra fonte, o que falta, e devolve o que sobrou como dependência nova
    /// e as incompatibilidades com o pack. Projeto fora de `projects` (a fonte não respondeu ou
    /// não o tem) continua faltando e aparece pelo ID.
    pub(crate) async fn resolve(
        mut self,
        mut pack: PackItems,
        projects: &DeclaredProjects,
        sources: &AddSources,
        cancel: &CancellationToken,
    ) -> (Vec<NewDependency>, Vec<NewConflict>) {
        self.recognize(&pack, projects);
        // O nome não bastou: o hash dos arquivos do pack, que só o Modrinth reconhece. Se ele
        // não respondeu aos nomes, não se pergunta de novo.
        let worth_asking = self
            .absent
            .keys()
            .any(|key| key.0 == SourceId::Modrinth && projects.contains_key(key));
        if worth_asking {
            match crate::deps::find_equivalents(sources, &mut pack, cancel).await {
                Ok(()) => self.recognize(&pack, projects),
                Err(error) => {
                    tracing::warn!(%error, "não foi possível conferir os hashes do pack");
                }
            }
        }
        let dependencies = self
            .absent
            .into_iter()
            .filter(|(_, by)| !by.required.is_empty())
            .map(|(key, by)| {
                let name = projects
                    .get(&key)
                    .map(|project| project.title.clone())
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or_else(|| key.1.clone());
                NewDependency {
                    project_id: key.1,
                    name,
                    source: item_source(key.0),
                    needed_by: by.required,
                }
            })
            .collect();
        (dependencies, self.conflicts)
    }

    /// Tira de `absent` o que o pack tem por outra fonte; o incompatível vira conflito.
    fn recognize(&mut self, pack: &PackItems, projects: &DeclaredProjects) {
        for (key, by) in std::mem::take(&mut self.absent) {
            let found = projects.get(&key).and_then(|project| {
                let identity = Identity {
                    author: "",
                    slug: &project.slug,
                    title: &project.title,
                };
                pack.equivalent(key.0, &key.1, project.kind, identity, None)
            });
            match found {
                Some((item, _)) => {
                    for name in &by.incompatible {
                        self.conflict(name, &item.name);
                    }
                }
                None => {
                    self.absent.insert(key, by);
                }
            }
        }
    }
}

fn push_new(names: &mut Vec<String>, name: &str) {
    if !names.iter().any(|known| known == name) {
        names.push(name.to_owned());
    }
}

fn item_source(source: SourceId) -> ItemSource {
    match source {
        SourceId::Modrinth => ItemSource::Modrinth,
        SourceId::Curseforge => ItemSource::Curseforge,
    }
}
