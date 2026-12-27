//! Comparação da lista de mods do jogador com as versões salvas (SPEC T30, ADR-0043 e
//! ADR-0310). Funções puras.
//!
//! Cada mod do jogador é procurado na versão nesta ordem: pelo nome do arquivo; pelo id, com a
//! versão; e, quando só há nomes de arquivo, pelo nome sem os números. O que não se acha é "a
//! mais"; o que sobra na versão está "faltando".

use std::cmp::Reverse;
use std::collections::BTreeMap;

use regex::Captures;
use serde::{Deserialize, Serialize};

use super::{
    Candidate, History, JarMods, ListOrigin, ListedMod, MASK, ModList, Release, SavedMod,
    hides_version, is_hidden, may_be, names_files,
};
use crate::LogLoader;

/// Larguras das colunas de id e de versão do crash report do Forge e do NeoForge desde o 1.16: o
/// que não cabe é cortado. Um texto com exatamente este tamanho pode ser só o começo.
const ID_COLUMN: usize = 30;
const VERSION_COLUMN: usize = 20;

/// Um mod que o jogador tem com outra versão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    /// Nome do mod no pack.
    pub name: String,
    /// A versão (ou o arquivo) do jogador.
    pub player: String,
    /// A versão (ou o arquivo) do pack.
    pub pack: String,
}

/// O jogador comparado com uma versão salva.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    /// A versão.
    pub release: Release,
    /// Outras versões que dão exatamente a mesma comparação (só mudaram configs, por exemplo),
    /// da mais nova para a mais antiga. A escolhida é a publicada mais nova entre elas.
    pub tied: Vec<Release>,
    /// Mods da versão que contam: sem os opcionais desligados nem os `unverified`.
    pub total: u32,
    /// Mods que conferem, com a versão lida.
    pub matched: u32,
    /// Mods presentes com a versão escondida ou não declarada. Não são diferença.
    pub hidden: Vec<String>,
    /// Mods do jogador que não são do pack. Com `unverified`, algum pode ser um deles.
    pub extra: Vec<ListedMod>,
    /// Mods do pack que o jogador não tem.
    pub missing: Vec<String>,
    /// Mods com outra versão.
    pub changed: Vec<Changed>,
    /// Mods opcionais que o jogador não tem. Não são diferença.
    pub optional_off: Vec<String>,
    /// Mods da versão que não dá para procurar no log: falta o jar para saber o id.
    pub unverified: Vec<String>,
}

impl Comparison {
    /// Quantos mods conferem para a tela: os lidos e os de versão escondida.
    #[must_use]
    pub fn agreeing(&self) -> u32 {
        self.matched + count(&self.hidden)
    }

    /// Quantas diferenças há.
    #[must_use]
    pub fn differences(&self) -> u32 {
        count(&self.extra) + count(&self.missing) + count(&self.changed)
    }

    /// Pelo menos `percent`% dos mods da versão conferem.
    fn covers(&self, agreeing: u32, percent: u64) -> bool {
        self.total > 0 && u64::from(agreeing) * 100 >= u64::from(self.total) * percent
    }

    /// A outra versão dá o mesmo resultado: o log não distingue as duas.
    fn looks_like(&self, other: &Self) -> bool {
        self.score() == other.score()
            && self.extra == other.extra
            && self.missing == other.missing
            && self.changed == other.changed
    }

    /// Quanto menor, mais parecida.
    fn score(&self) -> (u32, Reverse<u32>, usize, usize) {
        (
            self.differences(),
            Reverse(self.matched),
            self.hidden.len(),
            self.unverified.len(),
        )
    }
}

fn count<T>(items: &[T]) -> u32 {
    u32::try_from(items.len()).unwrap_or(u32::MAX)
}

/// Qual versão do pack o jogador usa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Verdict {
    /// O `packwiz.json` traz o hash do `pack.toml` desta versão: é ela, sem dúvida.
    Exact {
        /// A versão.
        release: Release,
        /// O que mudou na pasta depois da instalação, quando veio também a lista do jogo.
        comparison: Option<Comparison>,
    },
    /// Todos os mods conferem, ou só faltam opcionais desligados.
    Identified {
        /// A versão e o que foi comparado.
        comparison: Comparison,
    },
    /// 90% ou mais dos mods conferem.
    Near {
        /// A versão e as diferenças.
        comparison: Comparison,
    },
    /// Entre 50% e 90%: é a versão mais parecida, mas não dá para afirmar.
    Unsure {
        /// A versão mais parecida e as diferenças.
        comparison: Comparison,
    },
    /// Menos de 50% em todas as versões: o log não parece ser deste pack.
    OtherPack {
        /// A versão com mais mods em comum, só para dizer "12 de 128 mods conferem".
        closest: Comparison,
    },
    /// O log é de outro Minecraft ou de outro loader.
    OtherContext {
        /// O Minecraft do log.
        minecraft: Option<String>,
        /// O loader do log.
        loader: Option<LogLoader>,
    },
    /// O log não traz a lista de mods, foi cortado no meio dela, ou as versões escondidas (ou os
    /// jars que faltam) não deixam concluir.
    Incomplete,
    /// O pack não tem nenhuma versão salva para comparar.
    NoVersions,
}

impl Verdict {
    /// A versão do jogador, quando o Warden chegou a uma. Em `Unsure`, `OtherPack` e nos outros
    /// casos, nenhuma.
    #[must_use]
    pub fn release(&self) -> Option<&Release> {
        match self {
            Self::Exact { release, .. } => Some(release),
            Self::Identified { comparison } | Self::Near { comparison } => {
                Some(&comparison.release)
            }
            _ => None,
        }
    }
}

/// Compara a lista do jogador com o histórico lido por [`super::read_history`].
#[must_use]
pub fn compare(list: &ModList, history: &History) -> Verdict {
    if let Some(candidate) = list.pack_sha256.as_ref().and_then(|hash| {
        history
            .candidates
            .iter()
            .find(|candidate| candidate.pack_sha256.contains(hash))
    }) {
        // A lista do próprio packwiz.json repete a versão: não diz o que há na pasta.
        let has_game_list = list.origin == ListOrigin::Game && !list.truncated;
        return Verdict::Exact {
            release: candidate.release.clone(),
            comparison: has_game_list.then(|| against(list, candidate)).flatten(),
        };
    }
    let Some(current) = &history.current else {
        return Verdict::NoVersions;
    };
    // Sem candidata, mas do mesmo Minecraft e loader da atual: as versões estão ilegíveis.
    if history.candidates.is_empty() && !current.accepts(list) {
        return Verdict::OtherContext {
            minecraft: list.minecraft.clone(),
            loader: list.loader,
        };
    }
    if history.candidates.is_empty() || list.mods.is_empty() || list.truncated {
        return Verdict::Incomplete;
    }
    let compared: Vec<Comparison> = history
        .candidates
        .iter()
        .filter_map(|candidate| against(list, candidate))
        .filter(|comparison| comparison.total > 0)
        .collect();
    let plausible = compared
        .iter()
        .filter(|comparison| comparison.covers(comparison.agreeing(), 50));
    // As candidatas vêm da mais nova para a mais antiga, e `min_by_key` fica com a primeira.
    let Some(mut best) = plausible
        .min_by_key(|comparison| (comparison.score(), comparison.release.published.is_none()))
        .cloned()
    else {
        let closest = compared
            .iter()
            .min_by_key(|comparison| (Reverse(comparison.agreeing()), comparison.differences()));
        return match closest {
            // Sem os jars de boa parte da versão, "não é deste pack" seria um palpite.
            Some(closest) if count(&closest.unverified) <= closest.total => Verdict::OtherPack {
                closest: closest.clone(),
            },
            _ => Verdict::Incomplete,
        };
    };
    if !best.covers(best.matched, 50) || count(&best.unverified) > best.total {
        return Verdict::Incomplete;
    }
    best.tied = compared
        .iter()
        .filter(|other| other.release.version != best.release.version && other.looks_like(&best))
        .map(|other| other.release.clone())
        .collect();
    if best.differences() == 0 && best.unverified.is_empty() {
        Verdict::Identified { comparison: best }
    } else if best.covers(best.agreeing(), 90) {
        Verdict::Near { comparison: best }
    } else {
        Verdict::Unsure { comparison: best }
    }
}

/// O que se achou de um mod do jogador na versão.
pub(super) enum Found {
    Same,
    Hidden,
    Other { player: String, pack: String },
}

/// Um mod do jogador, com o nome do arquivo já preparado para comparar.
struct Player<'a> {
    listed: &'a ListedMod,
    file: Option<String>,
}

/// Um jar da versão que ninguém da lista do jogador explicou ainda.
struct Slot<'a> {
    saved: Option<&'a SavedMod>,
    file: String,
}

/// A lista do jogador contra uma versão. `None`: os mods da versão não foram lidos.
fn against(list: &ModList, candidate: &Candidate) -> Option<Comparison> {
    let mods = candidate.mods.as_ref()?;
    let mut result = Comparison {
        release: candidate.release.clone(),
        tied: Vec::new(),
        total: 0,
        matched: 0,
        hidden: Vec::new(),
        extra: Vec::new(),
        missing: Vec::new(),
        changed: Vec::new(),
        optional_off: Vec::new(),
        unverified: Vec::new(),
    };
    let mut slots: Vec<Slot<'_>> = mods
        .iter()
        .map(|saved| Slot {
            saved: Some(saved),
            file: plain_file(&saved.filename),
        })
        .collect();
    let (mut nested, mut players): (Vec<Player<'_>>, Vec<Player<'_>>) = list
        .mods
        .iter()
        .map(|listed| Player {
            listed,
            file: listed.filename.as_deref().map(plain_file),
        })
        .partition(|player| player.listed.nested);

    // Um arquivo com o nome exato vale antes de qualquer outra pista.
    settle(&mut players, &mut slots, &mut result, by_exact_file);
    settle(&mut players, &mut slots, &mut result, by_id);
    by_part_of_id(&mut players, &mut slots, &mut result);
    settle(&mut players, &mut slots, &mut result, by_part_of_file);
    by_stem(&mut players, &mut slots, &mut result);
    for player in players {
        if !candidate.embedded.has(player.listed) {
            result.extra.push(player.listed.clone());
        }
    }
    // Os embutidos só valem para um mod do pack que ninguém mais explicou.
    settle(&mut nested, &mut slots, &mut result, by_id);
    by_part_of_id(&mut nested, &mut slots, &mut result);

    let ids_only = !names_files(&list.mods);
    for saved in slots.into_iter().filter_map(|slot| slot.saved) {
        let name = saved.name.clone();
        match &saved.jar {
            // O loader não lista este jar: uma biblioteca, ou um mod de outro loader.
            JarMods::Unlisted => {}
            JarMods::Unread if ids_only => result.unverified.push(name),
            _ if saved.optional => result.optional_off.push(name),
            _ => result.missing.push(name),
        }
    }
    result.total =
        result.matched + count(&result.hidden) + count(&result.changed) + count(&result.missing);
    Some(result)
}

/// Tira das duas listas os pares que a regra reconhece.
fn settle(
    players: &mut Vec<Player<'_>>,
    slots: &mut [Slot<'_>],
    result: &mut Comparison,
    rule: impl Fn(&Player<'_>, &SavedMod, &str) -> Option<Found>,
) {
    players.retain(|player| {
        let pair = slots.iter_mut().find_map(|slot| {
            let found = rule(player, slot.saved?, &slot.file)?;
            slot.saved.take().map(|saved| (saved, found))
        });
        let Some((saved, found)) = pair else {
            return true;
        };
        record(result, saved, found);
        false
    });
}

fn record(result: &mut Comparison, saved: &SavedMod, found: Found) {
    let name = saved.name.clone();
    match found {
        Found::Same => result.matched += 1,
        Found::Hidden => result.hidden.push(name),
        Found::Other { player, pack } => result.changed.push(Changed { name, player, pack }),
    }
}

/// O nome de arquivo sem as diferenças que um download pelo navegador faz.
pub(super) fn plain_file(name: &str) -> String {
    name.to_lowercase()
        .replace("%2b", "+")
        .replace("%20", "+")
        .replace(' ', "+")
}

fn by_exact_file(player: &Player<'_>, _: &SavedMod, file: &str) -> Option<Found> {
    (player.file.as_deref()? == file).then_some(Found::Same)
}

/// O nome tem o fim. Sem ele, foi cortado pela coluna do Forge; o tamanho não serve de pista,
/// porque a máscara do mclo.gs muda a largura do que já foi cortado.
fn is_whole(file: &str) -> bool {
    [".jar", ".zip", ".litemod"]
        .iter()
        .any(|suffix| file.ends_with(suffix))
}

/// O nome cortado pela coluna do Forge ou com um pedaço escondido.
fn by_part_of_file(player: &Player<'_>, _: &SavedMod, file: &str) -> Option<Found> {
    file_matches(player.file.as_deref()?, file)
}

/// O nome de arquivo do log é este, inteiro, cortado pela coluna do Forge ou com um pedaço
/// escondido. Os dois já passaram por [`plain_file`].
pub(super) fn file_matches(seen: &str, file: &str) -> Option<Found> {
    let cut = !is_whole(seen);
    if !is_hidden(seen) {
        return (seen == file || (cut && file.starts_with(seen))).then_some(Found::Same);
    }
    may_be(seen, file, cut).then(|| {
        if hides_version(seen) {
            Found::Hidden
        } else {
            Found::Same
        }
    })
}

/// O texto do log é o do mod, inteiro ou cortado na largura da coluna.
fn column_matches(in_log: &str, whole: &str, column: usize) -> bool {
    in_log == whole || (in_log.chars().count() == column && whole.starts_with(in_log))
}

fn by_id(player: &Player<'_>, saved: &SavedMod, _: &str) -> Option<Found> {
    let listed = player.listed;
    let id = listed.id.as_deref()?;
    let JarMods::Listed(modules) = &saved.jar else {
        return None;
    };
    let pack = modules
        .iter()
        .find(|(known, _)| column_matches(id, known, ID_COLUMN))
        .map(|(_, version)| version.as_deref())?;
    Some(same_version(listed, pack))
}

/// O mod é o mesmo: falta comparar a versão.
fn same_version(listed: &ListedMod, pack: Option<&str>) -> Found {
    let (Some(version), Some(pack)) = (listed.version.as_deref(), pack) else {
        return Found::Hidden;
    };
    if column_matches(version, pack, VERSION_COLUMN) {
        Found::Same
    } else if pack.contains("${") {
        Found::Hidden
    } else {
        Found::Other {
            player: version.to_owned(),
            pack: pack.to_owned(),
        }
    }
}

/// Um nome de pessoa dentro do id (`<jogador>smobs`): vale o mod do pack que tem o resto do id.
/// Se mais de um tem, o de mesma versão; sem ele, só dá para dizer que um deles está lá.
fn by_part_of_id(players: &mut Vec<Player<'_>>, slots: &mut [Slot<'_>], result: &mut Comparison) {
    players.retain(|player| {
        let listed = player.listed;
        let Some(id) = listed.id.as_deref().filter(|id| is_hidden(id)) else {
            return true;
        };
        let mut fitting: Vec<(usize, Found)> = slots
            .iter()
            .enumerate()
            .filter_map(|(position, slot)| {
                let JarMods::Listed(modules) = &slot.saved?.jar else {
                    return None;
                };
                let (_, version) = modules.iter().find(|(known, _)| may_be(id, known, false))?;
                Some((position, same_version(listed, version.as_deref())))
            })
            .collect();
        let same = fitting
            .iter()
            .position(|(_, found)| matches!(found, Found::Same));
        let (position, found) = match (same, fitting.as_slice()) {
            (Some(same), _) => fitting.swap_remove(same),
            (None, []) => return true,
            (None, [_]) => fitting.swap_remove(0),
            (None, [(first, _), ..]) => (*first, Found::Hidden),
        };
        let Some(saved) = slots.get_mut(position).and_then(|slot| slot.saved.take()) else {
            return true;
        };
        record(result, saved, found);
        false
    });
}

/// O lugar do nome de uma pessoa, em [`stem`].
const SOMEONE: &str = "<jogador>";

/// O nome (já em minúsculas) sem versões e sem o loader: `create-1.20.1-6.0.8.jar` → `create`. O
/// nome de uma pessoa fica como [`SOMEONE`].
fn stem(file: &str) -> Option<String> {
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    let name = MASK.replace_all(name, |mask: &Captures<'_>| {
        mask.name("name").map_or("", |_| SOMEONE)
    });
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '<' | '>'))
        .filter(|word| {
            !word.is_empty()
                && !word.contains(|c: char| c.is_ascii_digit())
                && !matches!(
                    *word,
                    "mc" | "forge" | "neoforge" | "fabric" | "quilt" | "beta" | "alpha" | "release"
                )
        })
        .collect();
    (!words.is_empty()).then(|| words.join("-"))
}

/// Outra versão do mesmo arquivo, quando nada mais liga os dois. Só vale se o nome sem os
/// números for de um único mod de cada lado.
fn by_stem(players: &mut Vec<Player<'_>>, slots: &mut [Slot<'_>], result: &mut Comparison) {
    let mut left: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (position, slot) in slots.iter().enumerate() {
        if slot.saved.is_some()
            && let Some(stem) = stem(&slot.file)
        {
            left.entry(stem).or_default().push(position);
        }
    }
    let mut wanted: BTreeMap<String, usize> = BTreeMap::new();
    let stem_of = |player: &Player<'_>| player.file.as_deref().and_then(stem);
    for stem in players.iter().filter_map(stem_of) {
        *wanted.entry(stem).or_default() += 1;
    }
    players.retain(|player| {
        let Some(stem) = stem_of(player).filter(|stem| wanted.get(stem) == Some(&1)) else {
            return true;
        };
        let fitting: Vec<usize> = if stem.contains(SOMEONE) {
            let fits = left.iter().filter(|(known, _)| may_be(&stem, known, false));
            fits.flat_map(|(_, positions)| positions).copied().collect()
        } else {
            left.get(&stem).cloned().unwrap_or_default()
        };
        let &[position] = fitting.as_slice() else {
            return true;
        };
        let Some(saved) = slots.get_mut(position).and_then(|slot| slot.saved.take()) else {
            return true;
        };
        let found = if player.listed.hidden {
            Found::Hidden
        } else {
            Found::Other {
                player: player.listed.filename.clone().unwrap_or_default(),
                pack: saved.filename.clone(),
            }
        };
        record(result, saved, found);
        false
    });
}
