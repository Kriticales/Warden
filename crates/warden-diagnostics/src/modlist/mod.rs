//! A versão do pack que um jogador usa (SPEC T30, ADR-0043), sem rede.
//!
//! 1. [`extract`] tira a lista de mods do log (ou do `packwiz.json`). A entrada é a cópia já
//!    redigida ([`crate::player_redact`]): o que sai daqui pode ser mostrado e guardado.
//! 2. [`read_history`] lê as versões salvas do pack que podem ser a do jogador.
//! 3. [`compare`] diz qual delas é, quanto confere e o que é diferente.
//!
//! O Warden não abre nenhum caminho escrito no log.

mod compare;
mod extract;
mod history;

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::LogLoader;
use crate::postcrash::text_fixed_regex as fixed_regex;

pub use compare::{Changed, Comparison, Verdict, compare};
pub use extract::extract;
pub(crate) use extract::keeps;
pub use history::{
    Candidate, Embedded, History, JarMods, ReadError, Release, SavedMod, read_history,
};

/// Quantas versões salvas com o mesmo Minecraft e loader são comparadas (SPEC T30).
pub const LIMIT: usize = 20;

/// Um mod da lista do jogador.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ListedMod {
    /// Nome do arquivo, sem a pasta. O crash report do Forge corta em 50 letras,
    /// e aí falta a extensão.
    pub filename: Option<String>,
    /// Identificador do mod. O crash report do Forge corta em 30 letras.
    pub id: Option<String>,
    /// Nome para mostrar, quando o log o traz.
    pub name: Option<String>,
    /// Versão, quando dá para ler. O crash report do Forge corta em 20 letras.
    pub version: Option<String>,
    /// O site de colagem ou a redação escondeu a versão. Um nome escondido no id ou no arquivo
    /// (`<jogador>smobs-1.22.jar`) não conta: a versão está à vista.
    pub hidden: bool,
    /// Veio dentro de outro jar (o Fabric diz): nunca conta como mod a mais.
    pub nested: bool,
}

impl ListedMod {
    /// Como chamar o mod: o nome, o id ou o arquivo.
    #[must_use]
    pub fn label(&self) -> &str {
        [&self.name, &self.id, &self.filename]
            .into_iter()
            .find_map(|value| value.as_deref())
            .unwrap_or_default()
    }
}

/// De onde veio a lista de mods.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ListOrigin {
    /// Nenhuma lista.
    #[default]
    None,
    /// `packwiz.json`: o que o instalador pôs, sem o que o jogador acrescentou ou tirou.
    Installer,
    /// O log do jogo ou do launcher: o que estava mesmo na pasta.
    Game,
}

/// O que um arquivo (ou os vários do mesmo travamento) diz sobre os mods do jogador.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ModList {
    /// Versão do Minecraft.
    pub minecraft: Option<String>,
    /// Loader.
    pub loader: Option<LogLoader>,
    /// SHA-256 do `pack.toml` recebido, do `packwiz.json`.
    pub pack_sha256: Option<String>,
    /// Os mods, um por arquivo (ou por id, quando o log não diz o arquivo). Sem o jogo, o
    /// loader e o Java.
    pub mods: Vec<ListedMod>,
    /// De onde veio `mods`.
    pub origin: ListOrigin,
    /// O log acaba no meio da lista.
    pub truncated: bool,
}

impl ModList {
    /// Junta outro arquivo do mesmo travamento. Vale uma lista só (somar o log e o crash report
    /// contaria tudo duas vezes): a do jogo antes da do instalador, a inteira antes da cortada, a
    /// que diz os arquivos antes da que só tem ids e, no empate, a maior.
    pub fn merge(&mut self, other: Self) {
        self.minecraft = self.minecraft.take().or(other.minecraft);
        self.loader = self.loader.or(other.loader);
        self.pack_sha256 = self.pack_sha256.take().or(other.pack_sha256);
        let quality = |origin: ListOrigin, truncated: bool, mods: &[ListedMod]| {
            (origin, !truncated, names_files(mods), mods.len())
        };
        if quality(other.origin, other.truncated, &other.mods)
            > quality(self.origin, self.truncated, &self.mods)
        {
            self.mods = other.mods;
            self.origin = other.origin;
            self.truncated = other.truncated;
        }
    }
}

/// O texto tem um pedaço escondido: a máscara do mclo.gs (`**.**.**.**`), os pontos trocados
/// pelo Crash Assistant (`1∙20∙1`) ou um marcador da redação (`<ip>`, `<instância>`…).
fn is_hidden(text: &str) -> bool {
    text.contains("**") || text.contains('∙') || text.contains('<')
}

/// Um pedaço escondido de um nome. O grupo `name` é um marcador que esconde o nome de alguém ou
/// da instância; os outros podem esconder uma versão.
static MASK: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(r"(?P<name><(?:jogador|usuário|computador|instância)>)|\*\*(?:\.\*\*)*|<[^<>]*>")
});

/// O que está escondido no nome de arquivo pode ser a versão, e não só o nome de alguém.
fn hides_version(file: &str) -> bool {
    file.contains('∙')
        || MASK
            .captures_iter(file)
            .any(|mask| mask.name("name").is_none())
}

/// O texto com pedaços escondidos pode ser este: o que está à vista aparece nele, na mesma ordem,
/// e sobra alguma coisa no lugar do que foi escondido. `cut`: o fim do texto pode faltar.
fn may_be(hidden: &str, whole: &str, cut: bool) -> bool {
    let hidden = hidden.replace('∙', ".");
    let pieces: Vec<&str> = MASK.split(&hidden).collect();
    let [first, middle @ .., last] = pieces.as_slice() else {
        return hidden == whole; // só os pontos estavam trocados
    };
    let Some(mut rest) = whole.strip_prefix(first) else {
        return false;
    };
    if !cut {
        let Some(before) = rest.strip_suffix(last) else {
            return false;
        };
        rest = before;
    } else if !rest.contains(last) {
        return false;
    }
    for piece in middle {
        let Some(at) = rest.find(piece) else {
            return false;
        };
        rest = &rest[at + piece.len()..];
    }
    !rest.is_empty()
}

/// O id da linha do `OptiFine`, que a leitura acrescenta à lista de qualquer loader.
const OPTIFINE: &str = "optifine";

/// A lista diz os arquivos. A do Fabric só tem ids, e a linha do `OptiFine` não a muda.
fn names_files(mods: &[ListedMod]) -> bool {
    mods.iter()
        .any(|listed| listed.filename.is_some() && listed.id.as_deref() != Some(OPTIFINE))
}

#[cfg(test)]
mod tests;
