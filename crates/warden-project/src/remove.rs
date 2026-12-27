//! Remover itens do pack, avisando quem depende deles (SPEC T06; CA-T06-04).
//!
//! O Warden apaga o `.pw.toml` (ou o arquivo local) e o `packwiz refresh` tira a entrada do
//! índice; não usa `packwiz remove` (R4 §2.3). O arquivo que a pessoa colocou e que nenhuma versão
//! salva guarda como está vai para a Lixeira do sistema (ADR-0081).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use serde::Serialize;
use warden_core::{CancellationToken, resolve_inside};
use warden_modrinth::{DependencyType, ModrinthClient};
use warden_packwiz::read_pack;
use warden_packwiz_cli::Packwiz;
use warden_versioning::{PackRepo, SafetyReason};

use crate::hygiene::{system_trash, trash_and_refresh};
use crate::inventory::{Inventory, InventoryItem, ItemSource, ItemState, modrinth_versions, scan};
use crate::orphans::OrphanOffer;
use crate::transaction::PackTransaction;
use crate::updates::create_safety_point;
use crate::{Error, ProjectErrorCode as Code, Result};

/// Um item que será removido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RemovalTarget {
    /// Chave estável do item.
    pub key: String,
    /// Caminho do item relativo à pasta do pack.
    pub path: String,
    /// Nome legível.
    pub name: String,
    /// Arquivos que saem da pasta (o `.pw.toml`, ou o arquivo local).
    pub files: Vec<String>,
}

/// Um item que fica no pack mas deixa de funcionar sem os removidos: depende de algum deles,
/// direta ou indiretamente (quem depende de quem depende dele).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Dependent {
    /// Chave estável do item.
    pub key: String,
    /// Caminho do item no pack.
    pub path: String,
    /// Nome legível.
    pub name: String,
    /// Nomes dos itens que somem (removidos ou dependentes de nível menor) de que ele precisa.
    pub needs: Vec<String>,
    /// 1 = depende direto de um removido; 2 = depende de um item de nível 1; e assim por diante.
    pub depth: u32,
}

/// Como um item removido volta para o pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Recovery {
    /// Uma versão salva guarda o arquivo como está agora: volta pelo Histórico.
    History,
    /// A pessoa o colocou no pack e nenhuma versão salva o guarda como está: vai para a Lixeira.
    Trash,
    /// Nenhuma versão salva o guarda, mas não há o que perder: basta adicionar de novo.
    AddAgain,
}

/// Como volta um item do pack, se for removido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ItemRecovery {
    /// Caminho do item no pack.
    pub path: String,
    /// Como ele volta.
    pub way: Recovery,
}

/// O que a confirmação de remover mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RemovalPlan {
    /// Itens removidos, na ordem do inventário.
    pub targets: Vec<RemovalTarget>,
    /// Itens que deixam de funcionar, da cadeia inteira: primeiro os diretos, depois os de
    /// nível 2 e assim por diante (cada nível em ordem de nome).
    pub dependents: Vec<Dependent>,
    /// Dependências que ficam sem uso e podem sair junto (P1).
    pub orphans: Vec<OrphanOffer>,
    /// Como volta cada item que pode sair: os alvos e depois as dependências sem uso.
    pub recovery: Vec<ItemRecovery>,
}

/// Um item que deixa de funcionar se os alvos saírem, como o grafo da D-07 responde
/// (`warden_diagnostics::graph::Affected`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffectedItem {
    /// Caminho do item.
    pub path: String,
    /// Nível na cadeia (1 = direto).
    pub depth: u32,
    /// Nomes dos itens que somem de que ele precisa.
    pub needs: Vec<String>,
}

/// Dependências obrigatórias diretas: chave do item → chaves dos itens de que ele precisa.
pub type DependencyMap = BTreeMap<String, Vec<String>>;

/// Dependências obrigatórias diretas entre os itens do pack, pelos metadados do Modrinth
/// (versão instalada; cache primeiro, rede só para o que falta). Só entram as dependências que
/// estão no pack. Item sem metadados fica sem entrada; nunca falha.
pub async fn direct_dependencies(
    inventory: &Inventory,
    modrinth: Option<&ModrinthClient>,
) -> DependencyMap {
    let mut map = DependencyMap::new();
    let Some(client) = modrinth else {
        return map;
    };
    let modrinth_items: Vec<&InventoryItem> = inventory
        .items
        .iter()
        .filter(|item| item.source == ItemSource::Modrinth && item.state == ItemState::Ok)
        .collect();
    let by_project: HashMap<&str, &str> = modrinth_items
        .iter()
        .filter_map(|item| Some((item.project_id.as_deref()?, item.key.as_str())))
        .collect();
    let by_version: HashMap<&str, &str> = modrinth_items
        .iter()
        .filter_map(|item| Some((item.source_version_id.as_deref()?, item.key.as_str())))
        .collect();
    let ids: Vec<String> = by_version.keys().map(|id| (*id).to_owned()).collect();
    let versions = modrinth_versions(client, &ids).await;
    for (version_id, key) in &by_version {
        let Some(version) = versions.get(*version_id) else {
            continue;
        };
        let mut needs: Vec<String> = Vec::new();
        for dependency in version.dependencies_of(DependencyType::Required) {
            let target = dependency
                .project_id
                .as_deref()
                .and_then(|project| by_project.get(project))
                .or_else(|| {
                    dependency
                        .version_id
                        .as_deref()
                        .and_then(|id| by_version.get(id))
                });
            if let Some(target) = target
                && target != key
                && !needs.iter().any(|need| need == target)
            {
                needs.push((*target).to_owned());
            }
        }
        map.insert((*key).to_owned(), needs);
    }
    map
}

/// Monta a confirmação: os alvos, o que deixa de funcionar (a cadeia inteira) e as
/// dependências que ficam sem uso.
///
/// `affected` é o fecho transitivo das dependências do grafo da D-07 (`Graph::dependents`, que
/// considera `provides` e jar-in-jar; CA-T06-06) e `orphans`, o resultado de
/// [`crate::orphans::orphans_after_removal`]. Afetado que não está no inventário ou que também
/// é alvo fica de fora. `ways` é o que [`recovery_with_others`] leu do disco; entra no plano só o que é dos
/// alvos e das dependências sem uso.
///
/// Erro [`Code::ItemNotFound`] (parâmetro `path`) se um caminho não está no inventário.
pub fn removal_plan(
    inventory: &Inventory,
    paths: &[String],
    affected: &[AffectedItem],
    orphans: Vec<OrphanOffer>,
    ways: &[ItemRecovery],
) -> Result<RemovalPlan> {
    let mut wanted = BTreeSet::new();
    for path in paths {
        let item = find(inventory, path)?;
        wanted.insert(item.path.clone());
    }
    let targets: Vec<&InventoryItem> = inventory
        .items
        .iter()
        .filter(|item| wanted.contains(&item.path))
        .collect();
    let dependents = affected
        .iter()
        .filter(|affected| !wanted.contains(&affected.path))
        .filter_map(|affected| {
            let item = inventory
                .items
                .iter()
                .find(|item| item.path == affected.path)?;
            Some(Dependent {
                key: item.key.clone(),
                path: item.path.clone(),
                name: item.name.clone(),
                needs: affected.needs.clone(),
                depth: affected.depth,
            })
        })
        .collect();
    let orphans: Vec<OrphanOffer> = orphans
        .into_iter()
        .filter(|orphan| !wanted.contains(&orphan.path))
        .collect();
    let recovery = targets
        .iter()
        .map(|item| &item.path)
        .chain(orphans.iter().map(|orphan| &orphan.path))
        .filter_map(|path| ways.iter().find(|item| &item.path == path).cloned())
        .collect();
    Ok(RemovalPlan {
        targets: targets
            .into_iter()
            .map(|item| RemovalTarget {
                key: item.key.clone(),
                path: item.path.clone(),
                name: item.name.clone(),
                files: vec![item.path.clone()],
            })
            .collect(),
        dependents,
        orphans,
        recovery,
    })
}

/// Apaga os itens (o `.pw.toml`, o arquivo local indexado ou o arquivo fora do índice) numa
/// única transação, e o `packwiz refresh` atualiza o índice. O que só a Lixeira devolveria
/// ([`Recovery::Trash`]) vai para a do sistema, com um item ou vários (ADR-0081). Devolve os
/// arquivos que saíram da pasta. Com dois ou mais itens, cria antes um ponto de segurança
/// (ARCHITECTURE §11).
///
/// Erros: [`Code::ItemNotFound`] (parâmetro `path`) se um caminho não está no inventário;
/// [`Code::ReadOnly`] se o repositório do pack não aceita o ponto de segurança agora (merge em
/// andamento, HEAD destacado). Nos dois casos nada é apagado. [`Code::TrashFailed`] quando a
/// Lixeira recusa um arquivo: ele fica no disco e o resto da remoção vale.
pub async fn remove(
    root: &Path,
    paths: &[String],
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<Vec<String>> {
    remove_with(root, paths, packwiz, cancel, system_trash).await
}

/// [`remove`] com a Lixeira de quem chama: `send_to_trash` recebe o caminho absoluto de um
/// arquivo e nunca pode apagar de vez.
pub async fn remove_with(
    root: &Path,
    paths: &[String],
    packwiz: &Packwiz,
    cancel: &CancellationToken,
    send_to_trash: impl Fn(&Path) -> std::result::Result<(), String> + Send + 'static,
) -> Result<Vec<String>> {
    let scan = scan(root)?;
    if let Some(error) = &scan.inventory.index_error {
        return Err(Error::new(Code::InvalidPack, error.clone()));
    }
    let mut files = BTreeSet::new();
    for path in paths {
        files.insert(scan.require(path)?.path.clone());
    }
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let requested: Vec<String> = files.iter().cloned().collect();
    let to_trash: BTreeSet<String> = recovery(root, &scan.inventory, &requested)?
        .into_iter()
        .filter(|item| item.way == Recovery::Trash)
        .map(|item| item.path)
        .collect();
    let mut tx = PackTransaction::new(root.to_path_buf());
    for file in files.difference(&to_trash) {
        tx.delete(file)?;
    }
    let deleted = files.difference(&to_trash).cloned().collect();
    crate::annotations::follow(root, &mut tx, &scan.inventory.items, &deleted, &[])?;
    if files.len() > 1 {
        let pack = read_pack(root).map_err(|e| Error::new(Code::InvalidPack, e.to_string()))?;
        let reason = SafetyReason::RemoveItems { count: files.len() };
        create_safety_point(root, &reason, &pack.pack.value.author)?;
    }
    commit_and_trash(root, tx, to_trash, packwiz, cancel, send_to_trash).await
}

/// Conclui `tx`, com o `packwiz refresh`, e manda os arquivos de `to_trash` (que não estão nela)
/// para a Lixeira de quem chama, como em [`remove_with`]. Devolve os arquivos que mudaram ou
/// saíram.
///
/// Erros: os da transação, sem nada ir para a Lixeira; [`Code::TrashFailed`] quando ela recusa um
/// arquivo: ele fica no disco e no índice, e o resto vale.
pub async fn commit_and_trash(
    root: &Path,
    tx: PackTransaction,
    to_trash: BTreeSet<String>,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
    send_to_trash: impl Fn(&Path) -> std::result::Result<(), String> + Send + 'static,
) -> Result<Vec<String>> {
    let mut changed = tx.commit(packwiz, cancel).await?;
    // Só depois da transação: a Lixeira não entra na reversão dela.
    if !to_trash.is_empty() {
        let items: Vec<String> = to_trash.into_iter().collect();
        trash_and_refresh(root, items.clone(), packwiz, cancel, send_to_trash).await?;
        changed.extend(items);
        changed.sort();
    }
    Ok(changed)
}

/// Dos `paths` do pack, os que alguma versão salva guarda como estão no disco agora: voltam pelo
/// Histórico. Pontos de segurança não contam. Sem conseguir ler as versões, nenhum: a Lixeira é
/// melhor do que apagar de vez.
#[must_use]
pub fn kept_in_versions(root: &Path, paths: &[String]) -> BTreeSet<String> {
    PackRepo::open(root)
        .and_then(|repo| repo.kept_in_versions(paths))
        .unwrap_or_else(|error| {
            tracing::warn!(erro = %error, "versões salvas ilegíveis: nada conta como guardado");
            BTreeSet::new()
        })
}

/// Como cada item volta se for removido agora, na ordem dos caminhos pedidos (ADR-0081).
///
/// - Alguma versão salva guarda o arquivo como está agora: [`Recovery::History`].
/// - Senão, se a pessoa o colocou (arquivo local, link direto ou `.pw.toml` que não se lê) e ele
///   existe no disco: [`Recovery::Trash`].
/// - O resto (o mod de loja, ou o que só o índice ainda lista): [`Recovery::AddAgain`].
///
/// Pontos de segurança não contam. Sem conseguir ler as versões, nada conta como guardado: a
/// Lixeira é melhor do que apagar de vez.
///
/// Erros: [`Code::ItemNotFound`] (parâmetro `path`) se um caminho não está no inventário;
/// [`Code::InvalidInput`] se um deles leva para fora do pack (um atalho).
pub fn recovery(root: &Path, inventory: &Inventory, paths: &[String]) -> Result<Vec<ItemRecovery>> {
    recovery_with_others(root, inventory, paths, &[])
}

/// [`recovery`] dos caminhos pedidos e depois dos `others`, os itens que talvez saiam junto (as
/// dependências sem uso). Um deles que não se consegue conferir fica de fora, com aviso no log:
/// só um caminho pedido falha a leitura.
pub fn recovery_with_others(
    root: &Path,
    inventory: &Inventory,
    paths: &[String],
    others: &[&InventoryItem],
) -> Result<Vec<ItemRecovery>> {
    let items = paths
        .iter()
        .map(|path| find(inventory, path))
        .collect::<Result<Vec<_>>>()?;
    let requested: BTreeSet<&str> = items.iter().map(|item| item.path.as_str()).collect();
    let others: Vec<&InventoryItem> = others
        .iter()
        .copied()
        .filter(|item| !requested.contains(item.path.as_str()))
        .collect();
    let wanted: Vec<String> = items
        .iter()
        .chain(&others)
        .map(|item| item.path.clone())
        .collect();
    let kept = kept_in_versions(root, &wanted);
    let mut ways = items
        .into_iter()
        .map(|item| way_back(root, item, &kept))
        .collect::<Result<Vec<_>>>()?;
    for item in others {
        match way_back(root, item, &kept) {
            Ok(way) => ways.push(way),
            Err(error) => {
                tracing::warn!(arquivo = %item.path, erro = %error, "não se sabe como o item volta");
            }
        }
    }
    Ok(ways)
}

fn way_back(root: &Path, item: &InventoryItem, kept: &BTreeSet<String>) -> Result<ItemRecovery> {
    let way = if kept.contains(&item.path) {
        Recovery::History
    } else if put_by_person(item) && is_on_disk(root, &item.path)? {
        Recovery::Trash
    } else {
        Recovery::AddAgain
    };
    Ok(ItemRecovery {
        path: item.path.clone(),
        way,
    })
}

/// O que não veio de loja, e por isso não se baixa de novo a partir da busca.
fn put_by_person(item: &InventoryItem) -> bool {
    item.state == ItemState::Invalid || matches!(item.source, ItemSource::Local | ItemSource::Url)
}

/// O arquivo existe na pasta do pack. O que já sumiu só precisa sair do índice, e disso a
/// transação cuida.
fn is_on_disk(root: &Path, path: &str) -> Result<bool> {
    let path =
        resolve_inside(root, path).map_err(|e| Error::new(Code::InvalidInput, e.to_string()))?;
    Ok(fs::symlink_metadata(&path).is_ok_and(|meta| !meta.is_dir()))
}

fn find<'a>(inventory: &'a Inventory, path: &str) -> Result<&'a InventoryItem> {
    let wanted = warden_packwiz::clean_path(&path.replace('\\', "/"));
    inventory
        .items
        .iter()
        .find(|item| item.path == wanted)
        .ok_or_else(|| crate::inventory::item_not_found(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{ItemKind, ItemSide};

    fn item(key: &str, name: &str) -> InventoryItem {
        InventoryItem {
            key: key.into(),
            path: format!("mods/{name}.pw.toml"),
            kind: ItemKind::Mod,
            state: ItemState::Ok,
            name: name.into(),
            file_name: Some(format!("{name}.jar")),
            version: None,
            source: ItemSource::Modrinth,
            side: ItemSide::Both,
            side_editable: true,
            pinned: false,
            optional: false,
            project_id: None,
            source_version_id: None,
            summary: None,
            icon_url: None,
            error: None,
        }
    }

    fn affected(path: &str, depth: u32, needs: &[&str]) -> AffectedItem {
        AffectedItem {
            path: path.into(),
            depth,
            needs: needs.iter().map(|n| (*n).to_owned()).collect(),
        }
    }

    fn orphan(key: &str, name: &str) -> OrphanOffer {
        OrphanOffer {
            key: key.into(),
            path: format!("mods/{name}.pw.toml"),
            name: name.into(),
            optional_users: Vec::new(),
        }
    }

    /// O plano diz como voltam os alvos e as dependências oferecidas, nessa ordem, e só eles.
    #[test]
    fn plano_diz_como_volta_o_que_pode_sair() {
        let inventory = Inventory {
            items: vec![
                item("modrinth:a", "A"),
                item("modrinth:b", "B"),
                item("modrinth:c", "C"),
            ],
            index_error: None,
            annotations: None,
        };
        let way = |name: &str, way| ItemRecovery {
            path: format!("mods/{name}.pw.toml"),
            way,
        };
        let read = [
            way("A", Recovery::Trash),
            way("B", Recovery::History),
            way("C", Recovery::AddAgain),
        ];
        let plan = removal_plan(
            &inventory,
            &["mods/C.pw.toml".into()],
            &[],
            vec![orphan("modrinth:a", "A")],
            &read,
        )
        .unwrap();
        assert_eq!(
            plan.recovery,
            [way("C", Recovery::AddAgain), way("A", Recovery::Trash)]
        );
    }

    #[test]
    fn plano_lista_a_cadeia_inteira_fora_dos_alvos() {
        let inventory = Inventory {
            items: vec![
                item("modrinth:a", "A"),
                item("modrinth:b", "B"),
                item("modrinth:c", "C"),
                item("modrinth:d", "D"),
            ],
            index_error: None,
            annotations: None,
        };
        // A → B → C e D → C: remover C quebra B e D (nível 1) e A (nível 2), na ordem do grafo.
        let chain = [
            affected("mods/B.pw.toml", 1, &["C"]),
            affected("mods/D.pw.toml", 1, &["C"]),
            affected("mods/A.pw.toml", 2, &["B"]),
            affected("mods/fora.pw.toml", 2, &["C"]),
        ];
        let plan = removal_plan(
            &inventory,
            &["mods/C.pw.toml".into()],
            &chain,
            Vec::new(),
            &[],
        )
        .unwrap();
        assert_eq!(plan.targets.len(), 1);
        assert_eq!(plan.targets[0].files, ["mods/C.pw.toml"]);
        let names: Vec<(&str, u32, &[String])> = plan
            .dependents
            .iter()
            .map(|d| (d.name.as_str(), d.depth, d.needs.as_slice()))
            .collect();
        assert_eq!(
            names,
            [
                ("B", 1, &["C".to_owned()][..]),
                ("D", 1, &["C".to_owned()][..]),
                ("A", 2, &["B".to_owned()][..]),
            ]
        );
        assert_eq!(plan.dependents[2].key, "modrinth:a");
        // Removendo B e C juntos, B sai da lista de dependentes (é alvo).
        let plan = removal_plan(
            &inventory,
            &["mods/B.pw.toml".into(), "mods/C.pw.toml".into()],
            &chain,
            vec![orphan("modrinth:b", "B")],
            &[],
        )
        .unwrap();
        let names: Vec<&str> = plan.dependents.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["D", "A"]);
        assert!(
            plan.orphans.is_empty(),
            "um alvo nunca é oferecido como órfão"
        );
        let error = removal_plan(
            &inventory,
            &["mods/X.pw.toml".into()],
            &chain,
            Vec::new(),
            &[],
        )
        .unwrap_err();
        assert_eq!(error.code, Code::ItemNotFound);
        assert_eq!(error.params["path"], "mods/X.pw.toml");
    }
}
