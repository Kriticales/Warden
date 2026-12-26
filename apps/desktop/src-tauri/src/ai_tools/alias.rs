//! Os apelidos dos ids (ARCHITECTURE §9.5 "Ids sem dados pessoais"): o id de um item leva o nome
//! do arquivo, e nele pode estar o nome do jogador, do usuário ou um endereço. Só quando a redação
//! mudaria esse nome, o que sai é o nome redigido com um sufixo (`~` e 8 letras do resumo do nome
//! de verdade com o id do pack), que separa dois arquivos que ficam iguais depois da redação.
//!
//! O apelido não fica guardado: é recalculado a partir dos arquivos do pack quando a IA o usa como
//! argumento. Se a redação mudou (outro nome de jogador nas Configurações), ele não acha nada.

use std::collections::HashMap;
use std::path::Path;

use sha2::{Digest as _, Sha256};
use warden_ai::tools::ToolItem;
use warden_core::PackId;
use warden_diagnostics::Redactor;
use warden_project::configs::{ConfigOrigin, list_files};

/// Quantas letras do resumo entram no apelido.
const SUFFIX: usize = 8;

/// O que o nome dentro de um id é.
#[derive(Clone, Copy)]
enum Name {
    /// O arquivo de um mod, onde `15.20.0.106` é uma versão e não um endereço.
    Mod,
    /// Outro arquivo do pack ou do jogo.
    File,
}

/// Calcula os apelidos dos ids de um pack.
#[derive(Clone, Copy)]
pub(super) struct Aliases<'a> {
    pub(super) redactor: &'a Redactor,
    pub(super) pack_id: PackId,
}

/// O id em três partes: o que vem antes do nome do arquivo, o nome e o que vem depois. `None`: o
/// id não leva nome de arquivo.
fn parts(id: &str) -> Option<(&str, &str, &str, Name)> {
    let (kind, rest) = id.split_once(':')?;
    let (start, end, name) = match kind {
        "mod" | "jar" | "graph" => (0, rest.len(), Name::Mod),
        "changelog" => (0, rest.rfind('@').unwrap_or(rest.len()), Name::Mod),
        "mixin" => (0, rest.rfind('#').unwrap_or(rest.len()), Name::Mod),
        "config" => (0, rest.rfind("#L").unwrap_or(rest.len()), Name::File),
        "crash" => (
            rest.find('/')? + 1,
            rest.rfind("#L").unwrap_or(rest.len()),
            Name::File,
        ),
        _ => return None,
    };
    let start = kind.len() + 1 + start;
    let end = kind.len() + 1 + end;
    Some((id.get(..start)?, id.get(start..end)?, id.get(end..)?, name))
}

/// Se `text` tem a forma de um apelido: um marcador da redação e o sufixo.
fn looks_like_alias(text: &str) -> bool {
    text.rsplit_once('~').is_some_and(|(name, suffix)| {
        name.contains('<')
            && suffix.len() == SUFFIX
            && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

impl Aliases<'_> {
    /// O apelido do nome do arquivo de um mod. `None`: ele não tem dado pessoal e sai como está.
    pub(super) fn of_mod(self, slug: &str) -> Option<String> {
        self.of(slug, Name::Mod)
    }

    /// O apelido do caminho de uma config. `None`: ele não tem dado pessoal e sai como está.
    pub(super) fn of_config(self, path: &str) -> Option<String> {
        self.of(path, Name::File)
    }

    fn of(self, real: &str, name: Name) -> Option<String> {
        // Deixa como estão os marcadores de um apelido que a IA devolveu.
        let mut hidden = self.redactor.redact_again(real);
        if hidden == real {
            return None;
        }
        if matches!(name, Name::Mod) {
            hidden = self.redactor.redact_keeping_versions(real).text;
            if hidden == real {
                return None;
            }
        }
        let digest = hex::encode(Sha256::digest(format!("{}/{real}", self.pack_id)));
        Some(format!("{hidden}~{}", digest.get(..SUFFIX)?))
    }

    /// Troca pelos apelidos os nomes com dado pessoal nos ids de `items`.
    pub(super) fn hide_ids(self, items: &mut [ToolItem]) {
        // As linhas de um arquivo repetem o nome dele.
        let mut known: HashMap<String, Option<String>> = HashMap::new();
        for item in items {
            let Some((before, real, after, name)) = parts(&item.id) else {
                continue;
            };
            let key = format!("{before}{real}");
            let alias = known.entry(key).or_insert_with(|| self.of(real, name));
            if let Some(alias) = alias {
                item.id = format!("{before}{alias}{after}");
            }
        }
    }

    /// O caminho de verdade da config que a IA citou: o do apelido, procurado na lista de configs
    /// do pack, ou o próprio texto. Quem chama segura a trava do pack.
    pub(super) fn config_path(self, root: &Path, cited: &str) -> warden_project::Result<String> {
        if looks_like_alias(cited) {
            let files = list_files(root, ConfigOrigin::Pack)?.files;
            let found = files
                .into_iter()
                .find(|file| self.of_config(&file.path).as_deref() == Some(cited));
            if let Some(file) = found {
                return Ok(file.path);
            }
        }
        Ok(cited.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use warden_diagnostics::RedactionProfile;

    use super::*;

    fn hidden(redactor: &Redactor, id: &str) -> String {
        let aliases = Aliases {
            redactor,
            pack_id: PackId::new(),
        };
        let mut items = [ToolItem::new(id, "")];
        aliases.hide_ids(&mut items);
        let [item] = items;
        item.id
    }

    #[test]
    fn so_o_nome_do_arquivo_vira_apelido() {
        let redactor = Redactor::new(RedactionProfile::new().with_player("Steve_42"));
        for (id, before, after) in [
            ("mod:Steve_42-hud", "mod:<jogador>-hud~", ""),
            ("mixin:Steve_42-hud#2", "mixin:<jogador>-hud~", "#2"),
            (
                "changelog:Steve_42-hud@1.0",
                "changelog:<jogador>-hud~",
                "@1.0",
            ),
            (
                "config:config/Steve_42.toml#L7",
                "config:config/<jogador>.toml~",
                "#L7",
            ),
        ] {
            let alias = hidden(&redactor, id);
            let suffix = alias
                .strip_prefix(before)
                .and_then(|rest| rest.strip_suffix(after))
                .unwrap_or_else(|| panic!("{alias}"));
            assert_eq!(suffix.len(), SUFFIX, "{alias}");
        }
        for same in [
            "mod:create",
            "mod:balm-15.20.0.106",
            "mixin:pack",
            "config:busca",
            "config:config/create-common.toml#L2",
            "log:2026-10-03_21-10-00/output.log#L3",
            "pack:overview",
        ] {
            assert_eq!(hidden(&redactor, same), same);
        }
    }

    /// O id de uma consulta leva o mod como a IA o citou, que já pode ser um apelido.
    #[test]
    fn apelido_citado_pela_ia_nao_muda_de_novo() {
        let redactor = Redactor::new(RedactionProfile::new().with_player("jogador"));
        let id = hidden(&redactor, "mod:hud-do-jogador");
        assert!(id.starts_with("mod:hud-do-<jogador>~"), "{id}");
        let cited = id.replacen("mod:", "mixin:", 1);
        assert_eq!(hidden(&redactor, &cited), cited);
    }
}
