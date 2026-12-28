//! Leitura de notas (T31). O projeto e o histórico leem o mesmo esquema. A escrita,
//! com preservação do restante do documento, pertence à warden-project.

use crate::{ChangeSource, ItemChange, ItemChangeKind, PackRepo, worktree::Side};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

/// Caminho relativo ao pack, inclusive nas versões salvas.
pub const PATH: &str = ".warden/mods.toml";

/// Grupo criado pelo usuário. O nome muda sem invalidar as ligações.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
pub struct ModGroup {
    /// ULID do grupo.
    pub id: String,
    /// Nome exibido.
    pub name: String,
}

/// Dados de um item no arquivo de notas.
#[derive(Clone, Default, Debug, Deserialize, Serialize, PartialEq, Eq, specta::Type)]
#[serde(default)]
pub struct ModAnnotation {
    /// Chave estável da loja, ausente para arquivos locais e links.
    pub project: Option<String>,
    /// Texto pessoal, vazio se só houver grupos.
    pub note: String,
    /// Identificadores dos grupos.
    pub groups: Vec<String>,
}

/// Por que o arquivo não foi aceito. Sem trechos dele: o texto das notas é privado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Linha do erro de sintaxe (`None` quando o problema é o esquema ou um valor).
    pub line: Option<u32>,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{PATH}: erro na linha {line}"),
            None => write!(f, "{PATH}: esquema ou valores inválidos"),
        }
    }
}

/// Esquema 1 da ADR-0044.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationFile {
    schema_version: u32,
    /// Grupos em ordem de criação.
    #[serde(default)]
    pub groups: Vec<ModGroup>,
    /// Entradas por caminho relativo ao pack.
    #[serde(default)]
    pub items: BTreeMap<String, ModAnnotation>,
}

impl AnnotationFile {
    /// Recusa esquema desconhecido e dados inconsistentes. Não inclui o texto privado no erro.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let data: Self = toml::from_str(text).map_err(|error: toml::de::Error| ParseError {
            line: error.span().map(|span| {
                let before = &text.as_bytes()[..span.start.min(text.len())];
                let lines = before.split(|&b| b == b'\n').count();
                u32::try_from(lines).unwrap_or(u32::MAX)
            }),
        })?;
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        if data.schema_version != 1
            || data.groups.iter().any(|g| {
                g.id.is_empty()
                    || !ids.insert(&g.id)
                    || g.name.trim().is_empty()
                    || g.name.chars().count() > 32
                    || !names.insert(g.name.trim().to_lowercase())
            })
            || data.items.values().any(|entry| {
                let mut used = HashSet::new();
                entry.note.chars().count() > 200
                    || entry
                        .groups
                        .iter()
                        .any(|id| !ids.contains(id) || !used.insert(id))
            })
        {
            return Err(ParseError { line: None });
        }
        Ok(data)
    }

    /// Liga as entradas do documento aos itens atuais: caminho atual → caminho no documento.
    ///
    /// A chave é o caminho do metafile; o projeto religa o item renomeado (ARCHITECTURE §21.4).
    /// Três passadas, para uma entrada nunca ir para dois itens: mesmo caminho e projeto; mesmo
    /// projeto noutro caminho (só se houver uma única entrada livre dele); mesmo caminho com o
    /// projeto trocado (o item mudou de fonte sem mudar de arquivo).
    #[must_use]
    pub fn link<'a>(&'a self, items: &[(&str, Option<&str>)]) -> BTreeMap<String, &'a str> {
        let mut links = BTreeMap::new();
        let mut claimed = HashSet::new();
        for &(path, project) in items {
            if let Some((key, entry)) = self.items.get_key_value(path)
                && entry.project.as_deref() == project
            {
                links.insert(path.to_owned(), key.as_str());
                claimed.insert(key.as_str());
            }
        }
        let mut by_project: HashMap<&str, Vec<&str>> = HashMap::new();
        for (path, entry) in &self.items {
            if let Some(project) = &entry.project
                && !claimed.contains(path.as_str())
            {
                by_project.entry(project).or_default().push(path);
            }
        }
        for &(path, project) in items {
            if links.contains_key(path) {
                continue;
            }
            if let Some([key]) = project.and_then(|p| by_project.get(p)).map(Vec::as_slice)
                && claimed.insert(*key)
            {
                links.insert(path.to_owned(), *key);
            }
        }
        for &(path, _) in items {
            if !links.contains_key(path)
                && let Some((key, _)) = self.items.get_key_value(path)
                && claimed.insert(key.as_str())
            {
                links.insert(path.to_owned(), key.as_str());
            }
        }
        links
    }
}

/// Quantas notas e grupos mudaram entre dois lados. Só números: o texto privado não sai daqui.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationChanges {
    /// Itens cuja nota foi escrita, mudada ou apagada.
    pub notes: u32,
    /// Grupos que não existiam antes.
    pub new_groups: u32,
}

impl AnnotationChanges {
    /// Compara o arquivo dos dois lados. Um lado ausente ou ilegível conta como vazio.
    pub(crate) fn between(repo: &PackRepo, old: Side, new: Side) -> Self {
        let (old, new) = (read_file(repo, old), read_file(repo, new));
        let notes = |file: &Option<AnnotationFile>| -> BTreeMap<String, String> {
            file.iter()
                .flat_map(|file| &file.items)
                .filter(|(_, entry)| !entry.note.is_empty())
                .map(|(path, entry)| {
                    let id = entry.project.clone().unwrap_or_else(|| path.clone());
                    (id, entry.note.clone())
                })
                .collect()
        };
        let (before, after) = (notes(&old), notes(&new));
        let keys: BTreeSet<_> = before.keys().chain(after.keys()).collect();
        let changed = keys
            .iter()
            .filter(|key| before.get(**key) != after.get(**key));
        let known: HashSet<_> = old.iter().flat_map(|f| &f.groups).map(|g| &g.id).collect();
        let new_groups = new
            .iter()
            .flat_map(|f| &f.groups)
            .filter(|g| !known.contains(&g.id));
        Self {
            notes: u32::try_from(changed.count()).unwrap_or(u32::MAX),
            new_groups: u32::try_from(new_groups.count()).unwrap_or(u32::MAX),
        }
    }
}

fn read_file(repo: &PackRepo, side: Side) -> Option<AnnotationFile> {
    let bytes = repo.read_side_file(side, PATH).ok().flatten()?;
    AnnotationFile::parse(std::str::from_utf8(&bytes).ok()?).ok()
}

/// A chave de projeto de um item das diferenças, como o arquivo de notas a guarda.
fn project_key(item: &ItemChange) -> Option<String> {
    let id = item.project_id.as_ref()?;
    match item.source {
        ChangeSource::Modrinth => Some(format!("modrinth:{id}")),
        ChangeSource::CurseForge => Some(format!("curseforge:{id}")),
        _ => None,
    }
}

/// Notas só para a montagem local do resumo. Não fazem parte do IPC das diferenças.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    added: BTreeMap<String, String>,
    removed: BTreeMap<String, String>,
}

impl Notes {
    pub(crate) fn read(repo: &PackRepo, old: Side, new: Side, items: &[ItemChange]) -> Self {
        let read = |side, kind| {
            let relevant: Vec<_> = items.iter().filter(|item| item.kind == kind).collect();
            if relevant.is_empty() {
                return BTreeMap::new();
            }
            let Some(data) = read_file(repo, side) else {
                return BTreeMap::new();
            };
            let projects: Vec<_> = relevant.iter().map(|item| project_key(item)).collect();
            let present: Vec<_> = relevant
                .iter()
                .zip(&projects)
                .map(|(item, project)| (item.path.as_str(), project.as_deref()))
                .collect();
            data.link(&present)
                .into_iter()
                .filter_map(|(path, stored)| {
                    let note = &data.items.get(stored)?.note;
                    (!note.trim().is_empty()).then(|| (path, note.clone()))
                })
                .collect()
        };
        Self {
            added: read(new, ItemChangeKind::Added),
            removed: read(old, ItemChangeKind::Removed),
        }
    }

    /// A nota que o resumo leva na linha do item, como foi escrita.
    pub(crate) fn of(&self, item: &ItemChange) -> Option<&str> {
        match item.kind {
            ItemChangeKind::Added => self.added.get(&item.path),
            ItemChangeKind::Removed => self.removed.get(&item.path),
            _ => None,
        }
        .map(String::as_str)
    }

    pub(crate) fn append(&self, item: &ItemChange, mut line: String) -> String {
        if let Some(note) = self.of(item) {
            line.push_str(": ");
            line.push_str(&crate::changelog::escape_markdown(note));
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    fn file(items: &[(&str, Option<&str>, &str)]) -> AnnotationFile {
        let mut text = String::from("schemaVersion = 1\n");
        for (path, project, note) in items {
            writeln!(text, "[items.\"{path}\"]\nnote = \"{note}\"").unwrap();
            if let Some(project) = project {
                writeln!(text, "project = \"{project}\"").unwrap();
            }
        }
        AnnotationFile::parse(&text).unwrap()
    }

    fn links<'a>(
        data: &'a AnnotationFile,
        items: &[(&str, Option<&str>)],
    ) -> Vec<(String, &'a str)> {
        data.link(items).into_iter().collect()
    }

    fn pair<'a>(now: &str, stored: &'a str) -> (String, &'a str) {
        (now.to_owned(), stored)
    }

    #[test]
    fn liga_pelo_caminho_e_pelo_projeto_sem_dar_uma_nota_a_dois_itens() {
        let data = file(&[
            ("mods/a.pw.toml", Some("modrinth:A"), "a"),
            ("mods/local.jar", None, "l"),
        ]);
        // Igual, e um arquivo local, que não tem projeto.
        assert_eq!(
            links(
                &data,
                &[
                    ("mods/a.pw.toml", Some("modrinth:A")),
                    ("mods/local.jar", None)
                ]
            ),
            [
                pair("mods/a.pw.toml", "mods/a.pw.toml"),
                pair("mods/local.jar", "mods/local.jar")
            ]
        );
        // Renomeado: pelo projeto.
        assert_eq!(
            links(&data, &[("mods/b.pw.toml", Some("modrinth:A"))]),
            [pair("mods/b.pw.toml", "mods/a.pw.toml")]
        );
        // Outro mod ocupou o nome antigo: a nota segue o renomeado, não o recém-chegado.
        assert_eq!(
            links(
                &data,
                &[
                    ("mods/a.pw.toml", Some("modrinth:B")),
                    ("mods/z.pw.toml", Some("modrinth:A"))
                ]
            ),
            [pair("mods/z.pw.toml", "mods/a.pw.toml")]
        );
        // O mesmo arquivo passou a vir de outra fonte: a chave é o caminho.
        assert_eq!(
            links(&data, &[("mods/a.pw.toml", Some("curseforge:1"))]),
            [pair("mods/a.pw.toml", "mods/a.pw.toml")]
        );
        // Um arquivo local renomeado não tem como ser religado.
        assert_eq!(links(&data, &[("mods/outro.jar", None)]), []);
    }

    #[test]
    fn duas_entradas_do_mesmo_projeto_nao_sao_adivinhadas() {
        let data = file(&[
            ("mods/a.pw.toml", Some("modrinth:A"), "1"),
            ("mods/b.pw.toml", Some("modrinth:A"), "2"),
        ]);
        assert_eq!(links(&data, &[("mods/c.pw.toml", Some("modrinth:A"))]), []);
    }

    #[test]
    fn recusa_esquema_desconhecido_e_nao_devolve_o_texto_privado() {
        for text in [
            "schemaVersion = 2",
            "schemaVersion = 1\n[items.\"mods/a.pw.toml\"]\ngroups = [\"sumiu\"]",
            "schemaVersion = 1\nnota secreta",
        ] {
            let error = AnnotationFile::parse(text).unwrap_err().to_string();
            assert!(!error.contains("secreta"), "{error}");
        }
    }
}
