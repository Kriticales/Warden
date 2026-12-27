//! Notas e grupos privados (T31, ADR-0044). Nunca regrava metafiles. Uma leitura ruim
//! desativa só as anotações e não autoriza substituir o documento por um arquivo vazio.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

use serde::Serialize;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};
use warden_core::resolve_inside;
use warden_versioning::changelog_notes::{AnnotationFile, ModAnnotation, ModGroup, PATH};

use crate::{
    Error, ProjectErrorCode as Code, Result,
    inventory::{InventoryItem, ItemState, item_not_found, read_inventory},
    transaction::PackTransaction,
};

/// Dados que a lista recebe, já ligados aos caminhos atuais.
#[derive(Clone, Debug, Default, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Annotations {
    /// Todos os grupos, inclusive os vazios.
    pub groups: Vec<ModGroup>,
    /// Somente as entradas do inventário atual.
    pub items: BTreeMap<String, ModAnnotation>,
    /// Diagnóstico sem texto das notas, quando não foi possível ler.
    pub error: Option<String>,
    /// Linha do erro de sintaxe, quando se sabe.
    pub error_line: Option<u32>,
}

/// Uma edição indivisível. Em lote, muda só o grupo escolhido.
pub enum Edit {
    /// Substitui ou limpa uma nota.
    Note {
        /// Caminho do item no pack.
        path: String,
        /// A nota; vazia apaga.
        note: String,
    },
    /// Cria um grupo vazio.
    Create(String),
    /// Altera o nome mantendo o identificador.
    Rename {
        /// Identificador do grupo.
        id: String,
        /// O nome novo.
        name: String,
    },
    /// Apaga o grupo e suas ligações, mantendo os itens.
    Delete(String),
    /// Inclui ou exclui os itens do grupo.
    Membership {
        /// Caminhos dos itens no pack.
        paths: Vec<String>,
        /// Identificador do grupo.
        id: String,
        /// Põe (`true`) ou tira.
        checked: bool,
    },
}

fn invalid(field: &str) -> Error {
    Error::new(Code::InvalidInput, field).param("field", field)
}

fn unreadable() -> Error {
    Error::new(Code::InvalidPack, PATH)
}

/// Por que o arquivo não pôde ser lido.
struct Unreadable {
    detail: String,
    line: Option<u32>,
}

impl From<Unreadable> for Error {
    fn from(error: Unreadable) -> Self {
        Self::new(Code::InvalidPack, error.detail)
    }
}

/// O texto do arquivo e o conteúdo dele. Um pack sem o arquivo começa vazio.
fn load(root: &Path) -> std::result::Result<(String, AnnotationFile), Unreadable> {
    let io_error = |error: &dyn std::fmt::Display| Unreadable {
        detail: format!("{PATH}: {error}"),
        line: None,
    };
    let path = resolve_inside(root, PATH).map_err(|error| io_error(&error))?;
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => "schemaVersion = 1\n".to_owned(),
        Err(e) => return Err(io_error(&e)),
    };
    let data = AnnotationFile::parse(&text).map_err(|error| Unreadable {
        detail: error.to_string(),
        line: error.line,
    })?;
    Ok((text, data))
}

fn project(item: &InventoryItem) -> Option<&str> {
    item.project_id.as_ref().map(|_| item.key.as_str())
}

/// Caminho atual de cada item → caminho da entrada dele no documento.
fn link<'a>(data: &'a AnnotationFile, items: &[InventoryItem]) -> BTreeMap<String, &'a str> {
    let present: Vec<_> = items
        .iter()
        .map(|item| (item.path.as_str(), project(item)))
        .collect();
    data.link(&present)
}

/// Lê sem rede. Um erro no arquivo privado não interrompe o inventário.
#[must_use]
pub fn read(root: &Path, items: &[InventoryItem]) -> Annotations {
    let data = match load(root) {
        Ok((_, data)) => data,
        Err(error) => {
            return Annotations {
                error: Some(error.detail),
                error_line: error.line,
                ..Annotations::default()
            };
        }
    };
    let entries = link(&data, items)
        .into_iter()
        .filter_map(|(path, stored)| Some((path, data.items.get(stored)?.clone())))
        .collect();
    Annotations {
        groups: data.groups,
        items: entries,
        error: None,
        error_line: None,
    }
}

/// Leva as entradas para os caminhos e projetos de agora, no documento e em `data`. Uma entrada
/// sem item que esteja no caminho de destino sai: o lugar passou a ser de outro.
fn relink(doc: &mut DocumentMut, data: &mut AnnotationFile, moves: &[Move]) -> Result<()> {
    if moves.is_empty() {
        return Ok(());
    }
    let items = doc
        .get_mut("items")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(unreadable)?;
    let mut taken = Vec::new();
    for change in moves {
        let table = items.remove(&change.from).ok_or_else(unreadable)?;
        let entry = data.items.remove(&change.from).ok_or_else(unreadable)?;
        taken.push((change, table, entry));
    }
    for (change, mut table, mut entry) in taken {
        let fields = table.as_table_like_mut().ok_or_else(unreadable)?;
        match &change.project {
            Some(project) => fields.insert("project", value(project.as_str())),
            None => fields.remove("project"),
        };
        entry.project.clone_from(&change.project);
        items.insert(&change.to, table);
        data.items.insert(change.to.clone(), entry);
    }
    Ok(())
}

/// Uma entrada que muda de caminho, de projeto ou dos dois.
struct Move {
    from: String,
    to: String,
    project: Option<String>,
}

/// O que [`relink`] precisa fazer para o documento falar dos itens de agora.
fn pending_moves(data: &AnnotationFile, items: &[InventoryItem]) -> Vec<Move> {
    let links = link(data, items);
    items
        .iter()
        .filter_map(|item| {
            let from = *links.get(&item.path)?;
            let now = project(item);
            // Um metafile ilegível não diz o projeto: a entrada fica como está.
            let readable = item.state == ItemState::Ok;
            let same = data.items.get(from)?.project.as_deref() == now;
            (readable && (from != item.path || !same)).then(|| Move {
                from: from.to_owned(),
                to: item.path.clone(),
                project: now.map(str::to_owned),
            })
        })
        .collect()
}

fn edit_name(file: &AnnotationFile, id: Option<&str>, name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 32
        || name.chars().any(char::is_control)
        || file.groups.iter().any(|g| {
            Some(g.id.as_str()) != id && g.name.trim().to_lowercase() == name.to_lowercase()
        })
    {
        return Err(invalid("name"));
    }
    Ok(name.to_owned())
}

fn edit_group(
    doc: &mut DocumentMut,
    data: &AnnotationFile,
    id: Option<&str>,
    name: Option<&str>,
) -> Result<()> {
    let groups = doc
        .entry("groups")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or_else(unreadable)?;
    let Some(id) = id else {
        let mut group = Table::new();
        group["id"] = value(ulid::Ulid::generate().to_string());
        group["name"] = value(edit_name(data, None, name.unwrap_or_default())?);
        groups.push(group);
        return Ok(());
    };
    let position = data
        .groups
        .iter()
        .position(|g| g.id == id)
        .ok_or_else(|| invalid("id"))?;
    if let Some(name) = name {
        groups.get_mut(position).ok_or_else(unreadable)?["name"] =
            value(edit_name(data, Some(id), name)?);
    } else {
        groups.remove(position);
        for (path, entry) in &data.items {
            if entry.groups.iter().any(|g| g == id) {
                let mut changed = entry.clone();
                changed.groups.retain(|g| g != id);
                set_entry(doc, path, &changed)?;
            }
        }
    }
    Ok(())
}

/// Grava a entrada de um caminho, mexendo só no que mudou. Sem nota, sem grupo e sem campos de
/// outra versão do Warden, a entrada sai.
fn set_entry(doc: &mut DocumentMut, path: &str, entry: &ModAnnotation) -> Result<()> {
    let items = doc
        .entry("items")
        .or_insert(Item::Table(implicit_table()))
        .as_table_like_mut()
        .ok_or_else(unreadable)?;
    let empty = entry.note.is_empty() && entry.groups.is_empty();
    if !items.contains_key(path) {
        if empty {
            return Ok(());
        }
        items.insert(path, Item::Table(Table::new()));
    }
    let table = items
        .get_mut(path)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(unreadable)?;
    if empty
        && table
            .iter()
            .all(|(key, _)| matches!(key, "note" | "project" | "groups"))
    {
        items.remove(path);
        return Ok(());
    }
    if let Some(key) = &entry.project
        && !table.contains_key("project")
    {
        table.insert("project", value(key.as_str()));
    }
    if table.get("note").and_then(Item::as_str).unwrap_or_default() != entry.note {
        table.insert("note", value(entry.note.as_str()));
    }
    let stored = table.get("groups").and_then(Item::as_array);
    let same = stored.is_some_and(|list| {
        list.iter()
            .map(toml_edit::Value::as_str)
            .eq(entry.groups.iter().map(|id| Some(id.as_str())))
    });
    if !same {
        let groups: Array = entry.groups.iter().map(String::as_str).collect();
        table.insert("groups", value(groups));
    }
    Ok(())
}

/// `[items]` sem cabeçalho próprio: o arquivo mostra só `[items."mods/x.pw.toml"]`.
fn implicit_table() -> Table {
    let mut table = Table::new();
    table.set_implicit(true);
    table
}

fn edit_items(
    doc: &mut DocumentMut,
    data: &AnnotationFile,
    items: &[InventoryItem],
    paths: &[String],
    update: impl Fn(&mut ModAnnotation),
) -> Result<()> {
    if paths.is_empty() {
        return Err(invalid("paths"));
    }
    let by_path: BTreeMap<_, _> = items
        .iter()
        .map(|item| (item.path.as_str(), item))
        .collect();
    for path in paths.iter().collect::<BTreeSet<_>>() {
        let item = by_path
            .get(path.as_str())
            .filter(|item| item.state == ItemState::Ok)
            .ok_or_else(|| item_not_found(path))?;
        let mut entry = data.items.get(path.as_str()).cloned().unwrap_or_default();
        entry.project = project(item).map(str::to_owned);
        update(&mut entry);
        set_entry(doc, path, &entry)?;
    }
    Ok(())
}

fn save(text: &str, doc: &DocumentMut, tx: &mut PackTransaction) -> Result<bool> {
    let updated = doc.to_string();
    if updated == text {
        return Ok(false);
    }
    AnnotationFile::parse(&updated).map_err(|_| unreadable())?;
    tx.write(PATH, updated.into_bytes())?;
    Ok(true)
}

/// Valida e grava na transação do pack. Falha sem substituir arquivo ilegível, grupo
/// inexistente ou item que deixou o inventário. A trava de escrita é de quem chama.
pub async fn apply(root: &Path, edit: Edit) -> Result<Annotations> {
    let (text, mut data) = load(root)?;
    let mut doc = text.parse::<DocumentMut>().map_err(|_| unreadable())?;
    let inventory = read_inventory(root)?;
    let items = &inventory.items;
    let pending = pending_moves(&data, items);
    relink(&mut doc, &mut data, &pending)?;
    match edit {
        Edit::Create(name) => edit_group(&mut doc, &data, None, Some(&name))?,
        Edit::Rename { id, name } => edit_group(&mut doc, &data, Some(&id), Some(&name))?,
        Edit::Delete(id) => edit_group(&mut doc, &data, Some(&id), None)?,
        Edit::Note { path, note } => {
            let note = note.trim();
            if note.chars().count() > 200 || note.chars().any(char::is_control) {
                return Err(invalid("note"));
            }
            edit_items(&mut doc, &data, items, &[path], |entry| {
                note.clone_into(&mut entry.note);
            })?;
        }
        Edit::Membership { paths, id, checked } => {
            if !data.groups.iter().any(|g| g.id == id) {
                return Err(invalid("id"));
            }
            edit_items(&mut doc, &data, items, &paths, |entry| {
                if !checked {
                    entry.groups.retain(|g| *g != id);
                } else if !entry.groups.contains(&id) {
                    entry.groups.push(id.clone());
                }
            })?;
        }
    }
    let mut tx = PackTransaction::new(root.to_path_buf());
    if save(&text, &doc, &mut tx)? {
        tx.commit_without_refresh().await?;
    }
    Ok(read(root, items))
}

/// Prepara, na transação de quem chama, o que acontece com as entradas quando itens saem do pack:
/// as de `removed` são apagadas e as de `replaced` (o mesmo mod por outra fonte) passam para o
/// item novo. `items` é o inventário de antes. Um arquivo ilegível fica como está.
pub(crate) fn follow(
    root: &Path,
    tx: &mut PackTransaction,
    items: &[InventoryItem],
    removed: &BTreeSet<String>,
    replaced: &[Replaced],
) -> Result<()> {
    if removed.is_empty() && replaced.is_empty() {
        return Ok(());
    }
    let Ok((text, mut data)) = load(root) else {
        return Ok(());
    };
    if data.items.is_empty() {
        return Ok(());
    }
    let mut doc = text.parse::<DocumentMut>().map_err(|_| unreadable())?;
    let pending = pending_moves(&data, items);
    relink(&mut doc, &mut data, &pending)?;
    let moves: Vec<_> = replaced
        .iter()
        .filter(|item| data.items.contains_key(&item.old_path))
        .map(|item| Move {
            from: item.old_path.clone(),
            to: item.new_path.clone(),
            project: Some(item.new_project.clone()),
        })
        .collect();
    relink(&mut doc, &mut data, &moves)?;
    if let Some(table) = doc.get_mut("items").and_then(Item::as_table_like_mut) {
        for path in removed {
            table.remove(path);
        }
    }
    // Só grava se uma entrada saiu ou mudou de lugar de verdade.
    save(&text, &doc, tx)?;
    Ok(())
}

/// Um item trocado pelo mesmo mod de outra fonte.
pub(crate) struct Replaced {
    old_path: String,
    new_path: String,
    new_project: String,
}

impl Replaced {
    pub(crate) fn new(old_path: &str, new_path: &str, new_project: &str) -> Self {
        Self {
            old_path: old_path.to_owned(),
            new_path: new_path.to_owned(),
            new_project: new_project.to_owned(),
        }
    }
}

/// [`follow`] para quem só troca itens: lê o inventário só se houver o que levar.
pub(crate) fn follow_replaced(
    root: &Path,
    tx: &mut PackTransaction,
    replaced: &[Replaced],
) -> Result<()> {
    if replaced.is_empty() {
        return Ok(());
    }
    let items = read_inventory(root)?.items;
    follow(root, tx, &items, &BTreeSet::new(), replaced)
}
