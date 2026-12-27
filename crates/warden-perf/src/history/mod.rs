//! Desempenho entre versões (SPEC T33; ADR-0047): testes comparáveis, atribuídos à versão salva
//! pela árvore testada, com a mediana por versão. As assinaturas e a impressão do computador
//! ficam aqui; só totais, medianas e motivos de exclusão seguem para a interface.

mod lines;

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::heavier::{self, Metric, Sample, Verdict};
pub use lines::{Line, read};
use lines::{Mode, Outcome};

/// Máximo de versões desenhadas. A anterior à primeira barra ainda serve de referência.
const WINDOW: usize = 12;

/// Uma versão salva, da mais antiga para a mais nova.
pub struct Version {
    /// Número da versão.
    pub version: String,
    /// Data da tag, RFC 3339.
    pub date: String,
    /// Hash da árvore, calculado como no Testar. Sem índice legível a barra fica vazia.
    pub tree: Option<String>,
}

/// Uma medida numa versão: quantos testes a têm e a mediana.
#[derive(Debug, Serialize, specta::Type)]
pub struct HistoryMeasure {
    /// Só testes que têm a medida.
    pub tests: u32,
    /// Em ms ou MB.
    #[specta(type = Option<specta_typescript::Number>)]
    pub median: Option<f64>,
    /// Mediana da versão anterior que tem esta medida.
    #[specta(type = Option<specta_typescript::Number>)]
    pub previous: Option<f64>,
}

/// Comparação com a versão salva anterior que tem testes comparáveis.
#[derive(Debug, Serialize, specta::Type)]
pub struct HistoryComparison {
    /// Versão de referência.
    pub version: String,
    /// Quantidade de testes na referência.
    pub tests: u32,
    /// Não há dois testes de cada lado.
    pub few: bool,
    /// Medida que passou do critério de "mais pesada".
    pub heavier: Option<Metric>,
    /// Quanto a mais, em % (arredondado para baixo, como no resto do app).
    pub percent: Option<u32>,
}

/// Os números de uma versão, ou das alterações não salvas.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    /// Número da versão; ausente nas alterações não salvas.
    pub version: Option<String>,
    /// Data da versão; ausente nas alterações não salvas.
    pub date: Option<String>,
    /// Tempo até carregar.
    pub load_time: HistoryMeasure,
    /// Pico de RAM do processo.
    pub memory: HistoryMeasure,
    /// Tempo por tick do spark.
    pub tick: HistoryMeasure,
    /// Veredito da T33. Sempre ausente nas alterações não salvas, que nunca viram versão.
    pub comparison: Option<HistoryComparison>,
    /// O teste pedido (o do resultado na tela) entrou nesta versão.
    pub selected: bool,
}

/// Testes de um perfil que não entraram por terem outros ajustes.
#[derive(Debug, Serialize, specta::Type)]
pub struct ExcludedProfile {
    /// Id do perfil.
    pub id: String,
    /// Nome gravado (vazio no Padrão e quando não se sabe).
    pub name: String,
    /// Quantos testes.
    pub tests: u32,
}

/// Os testes que ficaram de fora. Cada um conta uma única vez.
#[derive(Debug, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryExclusions {
    /// Com o registro detalhado do perfil de desempenho.
    pub performance: u32,
    /// Como servidor ou como o jogador recebe.
    pub other_mode: u32,
    /// Travaram antes de carregar.
    pub crashed: u32,
    /// Fechados ou parados antes de carregar.
    pub not_loaded: u32,
    /// Primeira abertura (caches frios).
    pub first_launch: u32,
    /// Impressão diferente ou ausente.
    pub machine: u32,
    /// Outra assinatura de perfil.
    pub profiles: Vec<ExcludedProfile>,
    /// Alterações não salvas que já não são as de agora.
    pub unsaved: u32,
}

/// A resposta para a tela.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PerfHistory {
    /// Id do perfil usado como referência.
    pub profile: String,
    /// Nome gravado no teste de referência (vazio no Padrão).
    pub profile_name: Option<String>,
    /// Há teste do perfil que carregou neste computador (com ele, "sem testes" não é culpa do
    /// perfil escolhido).
    pub profile_tested: bool,
    /// Até doze versões, da mais antiga à mais nova.
    pub versions: Vec<HistoryPoint>,
    /// Testes da árvore atual, só quando ela não é a de uma versão salva.
    pub now: Option<HistoryPoint>,
    /// Testes descartados.
    pub excluded: HistoryExclusions,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[derive(Default)]
struct Group {
    samples: Vec<Sample>,
    selected: bool,
}

impl Group {
    /// `previous` são os pontos das versões anteriores; `before`, os testes da última delas que
    /// tem algum.
    fn point(
        &self,
        version: Option<&Version>,
        previous: &[HistoryPoint],
        before: &[Sample],
    ) -> HistoryPoint {
        let measure = |value: fn(&Sample) -> Option<f64>,
                       field: fn(&HistoryPoint) -> &HistoryMeasure| {
            let values: Vec<_> = self.samples.iter().filter_map(value).collect();
            HistoryMeasure {
                tests: count(values.len()),
                median: heavier::median(&values),
                previous: previous.iter().rev().find_map(|p| field(p).median),
            }
        };
        // A T33 compara versões salvas; alterações não salvas não recebem veredito.
        let comparison = version
            .filter(|_| !self.samples.is_empty())
            .and_then(|_| previous.iter().rev().find(|p| p.load_time.tests > 0))
            .and_then(|reference| {
                let verdict = heavier::compare(&self.samples, before);
                let heavier = match verdict {
                    Verdict::Heavier(found) => Some(found),
                    Verdict::FewTests | Verdict::NotHeavier => None,
                };
                Some(HistoryComparison {
                    version: reference.version.clone()?,
                    tests: reference.load_time.tests,
                    few: verdict == Verdict::FewTests,
                    heavier: heavier.map(|h| h.metric),
                    percent: heavier.map(|h| h.percent()),
                })
            });
        HistoryPoint {
            version: version.map(|v| v.version.clone()),
            date: version.map(|v| v.date.clone()),
            load_time: measure(|s| Some(f64::from(s.loaded_ms)), |p| &p.load_time),
            memory: measure(|s| s.ram_peak_mb.map(f64::from), |p| &p.memory),
            tick: measure(|s| s.tick_ms, |p| &p.tick),
            comparison,
            selected: self.selected,
        }
    }
}

/// Monta o relatório a partir das linhas do histórico, da mais antiga à mais nova.
///
/// A assinatura de referência é a do último teste normal que carregou, neste computador, com o
/// perfil `profile`; com `session` (o resultado de um teste na tela), a daquele teste, mesmo que
/// o usuário já tenha trocado de perfil.
#[must_use]
pub fn compare(
    lines: &[Line],
    versions: &[Version],
    current: Option<&str>,
    profile: &str,
    machine: &str,
    session: Option<&str>,
) -> PerfHistory {
    let reference = lines.iter().rev().find(|line| {
        line.modo == Mode::Normal
            && line.carregou_ms.is_some()
            && line.computador.as_deref() == Some(machine)
            && line.perfil.assinatura.is_some()
            && session.map_or(line.perfil.id == profile, |id| id == line.sessao)
    });
    let signature = reference.and_then(|line| line.perfil.assinatura.as_deref());
    let by_tree: HashMap<_, _> = versions
        .iter()
        .enumerate()
        .filter_map(|(i, v)| Some((v.tree.as_deref()?, i)))
        .collect();
    let mut groups: Vec<Group> = versions.iter().map(|_| Group::default()).collect();
    let mut now = Group::default();
    let mut excluded = HistoryExclusions::default();
    let mut profiles: BTreeMap<(&str, &str), u32> = BTreeMap::new();
    for line in lines {
        let loaded = match line.carregou_ms {
            _ if line.modo == Mode::Performance => {
                excluded.performance += 1;
                continue;
            }
            _ if line.modo != Mode::Normal => {
                excluded.other_mode += 1;
                continue;
            }
            None if line.resultado == Outcome::Crashed => {
                excluded.crashed += 1;
                continue;
            }
            None => {
                excluded.not_loaded += 1;
                continue;
            }
            Some(loaded) => loaded,
        };
        if line.primeira_abertura {
            excluded.first_launch += 1;
        } else if line.computador.as_deref() != Some(machine) {
            excluded.machine += 1;
        } else if signature.is_none() || line.perfil.assinatura.as_deref() != signature {
            let name = line.perfil.nome.as_deref().unwrap_or_default();
            *profiles.entry((&line.perfil.id, name)).or_default() += 1;
        } else {
            let tree = line.arvore.as_deref();
            let group = match tree.and_then(|tree| by_tree.get(tree)) {
                Some(&index) => &mut groups[index],
                None if tree.is_some() && tree == current => &mut now,
                None => {
                    excluded.unsaved += 1;
                    continue;
                }
            };
            group.selected |= session == Some(line.sessao.as_str());
            group.samples.push(Sample {
                loaded_ms: loaded,
                ram_peak_mb: line.ram_pico_mb,
                tick_ms: line.tick_medio_ms,
            });
        }
    }
    excluded.profiles = profiles
        .into_iter()
        .map(|((id, name), tests)| ExcludedProfile {
            id: id.to_owned(),
            name: name.to_owned(),
            tests,
        })
        .collect();
    let mut points = Vec::new();
    let mut before: &[Sample] = &[];
    for (group, version) in groups.iter().zip(versions) {
        points.push(group.point(Some(version), &points, before));
        if !group.samples.is_empty() {
            before = &group.samples;
        }
    }
    let now = (!now.samples.is_empty()).then(|| now.point(None, &points, before));
    points.drain(..points.len().saturating_sub(WINDOW));
    PerfHistory {
        profile: reference.map_or_else(|| profile.to_owned(), |line| line.perfil.id.clone()),
        profile_name: reference.and_then(|line| line.perfil.nome.clone()),
        profile_tested: reference.is_some(),
        versions: points,
        now,
        excluded,
    }
}

#[cfg(test)]
mod tests;
