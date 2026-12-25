//! Documento de config: os bytes originais, a árvore e as edições mínimas.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::annotations;
use crate::compare::{SemanticChange, diff_trees};
use crate::error::{ConfigError, Result};
use crate::format::ConfigFormat;
use crate::formats::{self, EditStyle};
use crate::meta;
use crate::path::KeyPath;
use crate::text::DocText;
use crate::tree::{ConfigEntry, ConfigTree, ConfigValue, EntryKind, TextSpan};

/// Pedido de edição: "esta chave passa a valer isto".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigEdit {
    /// Caminho da chave (precisa existir no arquivo).
    pub path: KeyPath,
    /// Valor novo.
    pub value: ConfigValue,
}

impl ConfigEdit {
    /// Edição de `path` para `value`.
    #[must_use]
    pub fn new(path: KeyPath, value: ConfigValue) -> Self {
        Self { path, value }
    }
}

/// Uma chave cujo valor o Warden não consegue reescrever sem mudar o que o jogo lê; o
/// formulário deve mandar o arquivo (ou o trecho) para o editor de texto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RewriteProblem {
    /// Caminho da chave.
    pub path: KeyPath,
    /// O que deu errado.
    pub reason: String,
}

/// Um arquivo de config lido: guarda os bytes exatos e a árvore com as posições dos valores.
#[derive(Debug, Clone)]
pub struct ConfigDocument {
    bytes: Vec<u8>,
    tree: ConfigTree,
    styles: Vec<EditStyle>,
}

#[derive(Clone)]
struct Replacement {
    span: TextSpan,
    text: String,
}

#[cfg(test)]
thread_local! {
    /// Quantas vezes esta thread leu um arquivo inteiro (cada teste roda na sua).
    pub(crate) static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl ConfigDocument {
    /// Lê os bytes de um arquivo no formato dado.
    ///
    /// Erros: [`ConfigError::TooLarge`], [`ConfigError::NotUtf8`] e [`ConfigError::Parse`]
    /// (com linha e coluna). Nenhuma entrada, por pior que seja, causa pânico.
    pub fn parse(format: ConfigFormat, bytes: &[u8]) -> Result<Self> {
        #[cfg(test)]
        PARSES.with(|parses| parses.set(parses.get() + 1));
        let doc = DocText::new(bytes)?;
        let parsed = formats::parse(format, &doc)?;
        let mut entries = parsed.entries;
        for entry in &mut entries {
            if let Some(span) = entry.value_span.as_mut() {
                span.start += doc.bom_len;
                span.end += doc.bom_len;
            }
            let found = match (format, entry.comment.as_deref()) {
                (ConfigFormat::Toml, Some(comment)) => annotations::from_spec_comment(comment),
                (ConfigFormat::LegacyCfg, Some(comment)) => {
                    annotations::from_legacy_comment(comment)
                }
                _ => continue,
            };
            entry.range = found.range;
            entry.allowed_values = found.allowed_values;
        }
        let tree = ConfigTree {
            format,
            has_bom: doc.bom_len > 0,
            line_ending: doc.line_ending.to_owned(),
            entries,
        };
        Ok(Self {
            bytes: bytes.to_vec(),
            tree,
            styles: parsed.styles,
        })
    }

    /// Formato do documento.
    #[must_use]
    pub fn format(&self) -> ConfigFormat {
        self.tree.format
    }

    /// Árvore com as entradas.
    #[must_use]
    pub fn tree(&self) -> &ConfigTree {
        &self.tree
    }

    /// Bytes do arquivo, exatamente como foram lidos (ou como a edição os deixou). Gravar isto
    /// sem edição reproduz o arquivo byte a byte (CA-T12-01).
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Consome o documento e devolve os bytes.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// Entrada com esse caminho (a última, se a chave se repete).
    #[must_use]
    pub fn get(&self, path: &KeyPath) -> Option<&ConfigEntry> {
        self.tree.get(path)
    }

    /// Aplica as edições e devolve o documento novo.
    ///
    /// Só os bytes do valor de cada chave mudam; uma edição que repete o valor atual não muda
    /// nada. Numa lista, só os itens que mudaram são trocados: as linhas e os comentários dos
    /// outros ficam; a lista é recriada inteira só quando não dá para editá-la item por item.
    /// O resultado é relido e comparado com o original: se algo além das chaves pedidas mudou,
    /// ou se uma chave não ficou com o valor pedido, nada é devolvido
    /// ([`ConfigError::EditNotConfirmed`]).
    ///
    /// Outros erros: [`ConfigError::PathNotFound`], [`ConfigError::NotEditable`] (seções),
    /// [`ConfigError::InvalidValue`] (valor que o formato ou o tipo da chave não aceita) e
    /// [`ConfigError::DuplicateEdit`].
    pub fn apply(&self, edits: &[ConfigEdit]) -> Result<Self> {
        self.apply_inner(edits, false)
    }

    /// Posição, na árvore, da última entrada de cada caminho (seções incluídas): a mesma que
    /// [`get`](Self::get) acha, para quem procura muitos caminhos de uma vez.
    pub(crate) fn last_positions(&self) -> HashMap<&KeyPath, usize> {
        self.tree
            .entries
            .iter()
            .enumerate()
            .map(|(position, entry)| (&entry.path, position))
            .collect()
    }

    /// A entrada de `path`; `last` são as [`last_positions`](Self::last_positions).
    fn locate(
        &self,
        last: &HashMap<&KeyPath, usize>,
        path: &KeyPath,
    ) -> Result<(usize, &ConfigEntry)> {
        let (index, entry) = last
            .get(path)
            .and_then(|&index| Some((index, self.tree.entries.get(index)?)))
            .ok_or_else(|| ConfigError::PathNotFound { path: path.clone() })?;
        if entry.kind == EntryKind::Section {
            return Err(ConfigError::NotEditable {
                path: path.clone(),
                reason: "é uma seção; edite as chaves dentro dela".into(),
            });
        }
        Ok((index, entry))
    }

    fn apply_inner(&self, edits: &[ConfigEdit], force: bool) -> Result<Self> {
        let last = self.last_positions();
        let mut seen = HashSet::new();
        // Os valores inteiros e a versão que troca só os itens das listas que permitem isso.
        let mut replacements = Vec::new();
        let mut by_item = Vec::new();
        let mut has_items = false;
        let mut expected = Vec::new();
        for edit in edits {
            if !seen.insert(&edit.path) {
                return Err(ConfigError::DuplicateEdit {
                    path: edit.path.clone(),
                });
            }
            let (index, entry) = self.locate(&last, &edit.path)?;
            let style = self.styles.get(index).unwrap_or(&EditStyle::Section);
            let rendered = formats::render(
                self.format(),
                style,
                &edit.path,
                &edit.value,
                &self.tree.line_ending,
            )?;
            let unchanged = entry
                .value
                .as_ref()
                .is_some_and(|current| current.same_as(&rendered.expected));
            if unchanged && !force {
                continue;
            }
            let span = entry.value_span.ok_or_else(|| ConfigError::NotEditable {
                path: edit.path.clone(),
                reason: "sem posição de valor no arquivo".into(),
            })?;
            let items = match &rendered.expected {
                ConfigValue::List(wanted) if !force => {
                    meta::edit::list_replacements(self, entry, wanted)
                }
                _ => None,
            };
            let whole = Replacement {
                span,
                text: rendered.text,
            };
            if let Some(items) = items {
                has_items = true;
                by_item.extend(
                    items
                        .into_iter()
                        .map(|(span, text)| Replacement { span, text }),
                );
            } else {
                by_item.push(whole.clone());
            }
            replacements.push(whole);
            if !unchanged {
                expected.push((edit.path.clone(), rendered.expected));
            }
        }
        if replacements.is_empty() {
            return Ok(self.clone());
        }
        // Se a releitura não confirmar a mudança item por item, vale a lista recriada.
        if has_items && let Ok(edited) = self.replaced(by_item, &expected) {
            return Ok(edited);
        }
        self.replaced(replacements, &expected)
    }

    /// Troca os trechos, relê e confere que só as chaves de `expected` mudaram.
    fn replaced(
        &self,
        replacements: Vec<Replacement>,
        expected: &[(KeyPath, ConfigValue)],
    ) -> Result<Self> {
        let bytes = splice(&self.bytes, replacements)?;
        let edited =
            Self::parse(self.format(), &bytes).map_err(|error| ConfigError::EditNotConfirmed {
                detail: format!("o resultado não pôde ser relido: {error}"),
            })?;
        confirm(&self.tree, &edited.tree, expected)?;
        Ok(edited)
    }

    /// Confere se cada valor do arquivo pode ser reescrito pelo Warden sem mudar o que o jogo
    /// lê: escreve de novo todos os valores (com o próprio valor atual), relê e compara. Lista
    /// vazia = o formulário pode editar qualquer chave; senão, as chaves que precisam do editor de
    /// texto (ARCHITECTURE §10.1, "a leitura de teste não volta").
    #[must_use]
    pub fn rewrite_problems(&self) -> Vec<RewriteProblem> {
        let edits = self.rewrite_edits();
        if self.apply_inner(&edits, true).is_ok() {
            return Vec::new();
        }
        edits
            .iter()
            .filter_map(|edit| self.rewrite_problem(edit))
            .collect()
    }

    /// Uma das chaves de [`rewrite_problems`](Self::rewrite_problems), em geral a primeira, ou
    /// `None` se não há nenhuma. Basta para saber que o arquivo só se edita como texto, e relê o
    /// arquivo poucas vezes em vez de uma vez por chave.
    #[must_use]
    pub fn first_rewrite_problem(&self) -> Option<RewriteProblem> {
        let edits = self.rewrite_edits();
        if self.apply_inner(&edits, true).is_ok() {
            return None;
        }
        // Busca binária: as `fine` primeiras chaves se reescrevem juntas, as `broken` primeiras não.
        let (mut fine, mut broken) = (0, edits.len());
        while broken - fine > 1 {
            let middle = fine + (broken - fine) / 2;
            let rewritten = edits
                .get(..middle)
                .is_some_and(|first| self.apply_inner(first, true).is_ok());
            if rewritten {
                fine = middle;
            } else {
                broken = middle;
            }
        }
        // Se a chave achada só falha junto com as outras, resta testar uma por uma.
        edits
            .get(fine)
            .and_then(|edit| self.rewrite_problem(edit))
            .or_else(|| edits.iter().find_map(|edit| self.rewrite_problem(edit)))
    }

    /// Cada valor do arquivo reescrito com ele mesmo (de uma chave repetida, só o último).
    fn rewrite_edits(&self) -> Vec<ConfigEdit> {
        let edits: Vec<ConfigEdit> = self
            .tree
            .values()
            .filter_map(|entry| {
                entry
                    .value
                    .clone()
                    .map(|value| ConfigEdit::new(entry.path.clone(), value))
            })
            .collect();
        dedup_last(edits)
    }

    /// O problema de reescrever só essa chave, se há algum.
    fn rewrite_problem(&self, edit: &ConfigEdit) -> Option<RewriteProblem> {
        let error = self.apply_inner(std::slice::from_ref(edit), true).err()?;
        Some(RewriteProblem {
            path: edit.path.clone(),
            reason: error.to_string(),
        })
    }
}

/// Mantém só a última edição de cada caminho (chaves repetidas no arquivo).
fn dedup_last(edits: Vec<ConfigEdit>) -> Vec<ConfigEdit> {
    let mut seen = HashSet::new();
    let mut kept: Vec<ConfigEdit> = edits
        .into_iter()
        .rev()
        .filter(|edit| seen.insert(edit.path.clone()))
        .collect();
    kept.reverse();
    kept
}

fn splice(original: &[u8], mut replacements: Vec<Replacement>) -> Result<Vec<u8>> {
    replacements.sort_by_key(|replacement| (replacement.span.start, replacement.span.end));
    let mut out = Vec::with_capacity(original.len() + 64);
    let mut cursor = 0;
    for replacement in replacements {
        let TextSpan { start, end } = replacement.span;
        let before = original.get(cursor..start).filter(|_| start <= end);
        let Some(before) = before else {
            return Err(ConfigError::EditNotConfirmed {
                detail: format!("trechos de edição sobrepostos ou inválidos em {start}..{end}"),
            });
        };
        out.extend_from_slice(before);
        out.extend_from_slice(replacement.text.as_bytes());
        cursor = end;
    }
    let rest = original
        .get(cursor..)
        .ok_or_else(|| ConfigError::EditNotConfirmed {
            detail: format!("posição {cursor} fora do arquivo"),
        })?;
    out.extend_from_slice(rest);
    Ok(out)
}

/// Confirma que só as chaves de `expected` mudaram, e para os valores esperados.
fn confirm(
    before: &ConfigTree,
    after: &ConfigTree,
    expected: &[(KeyPath, ConfigValue)],
) -> Result<()> {
    let changes = diff_trees(before, after);
    for change in &changes {
        let wanted = expected.iter().find(|(path, _)| path == change.path());
        let ok = match (change, wanted) {
            (SemanticChange::Changed { after, .. }, Some((_, value))) => after.same_as(value),
            _ => false,
        };
        if !ok {
            return Err(ConfigError::EditNotConfirmed {
                detail: format!("mudança inesperada na releitura: {change:?}"),
            });
        }
    }
    if changes.len() != expected.len() {
        let missing: Vec<String> = expected
            .iter()
            .filter(|(path, _)| !changes.iter().any(|change| change.path() == path))
            .map(|(path, _)| path.to_string())
            .collect();
        return Err(ConfigError::EditNotConfirmed {
            detail: format!(
                "a releitura não encontrou a mudança em: {}",
                missing.join(", ")
            ),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(format: ConfigFormat, text: &str) -> ConfigDocument {
        ConfigDocument::parse(format, text.as_bytes()).unwrap()
    }

    fn key(parts: &[&str]) -> KeyPath {
        KeyPath::from_keys(parts.iter().copied())
    }

    fn edited(document: &ConfigDocument, edits: &[ConfigEdit]) -> String {
        String::from_utf8(document.apply(edits).unwrap().into_bytes()).unwrap()
    }

    #[test]
    fn edicao_muda_so_o_valor() {
        let text = "\u{feff}# topo\r\n[geral]\r\n\t#Range: 1 ~ 64\r\n\tmax = 16 # fim\r\n";
        let document = doc(ConfigFormat::Toml, text);
        assert!(document.tree().has_bom);
        let entry = document.get(&key(&["geral", "max"])).unwrap();
        assert_eq!(entry.range.as_ref().and_then(|r| r.max), Some(64.0));
        let out = edited(
            &document,
            &[ConfigEdit::new(
                key(&["geral", "max"]),
                ConfigValue::Integer(32),
            )],
        );
        assert_eq!(out, text.replace("16", "32"));
    }

    #[test]
    fn mesma_edicao_nao_muda_bytes() {
        let text = "x = 1.50\n";
        let document = doc(ConfigFormat::Toml, text);
        let out = document
            .apply(&[ConfigEdit::new(key(&["x"]), ConfigValue::Float(1.5))])
            .unwrap();
        assert_eq!(out.as_bytes(), text.as_bytes());
        assert_eq!(document.apply(&[]).unwrap().as_bytes(), text.as_bytes());
    }

    #[test]
    fn erros_de_edicao() {
        let document = doc(ConfigFormat::Toml, "[t]\nx = 1\n");
        let missing = document.apply(&[ConfigEdit::new(key(&["y"]), ConfigValue::Integer(1))]);
        assert!(matches!(missing, Err(ConfigError::PathNotFound { .. })));
        let section = document.apply(&[ConfigEdit::new(key(&["t"]), ConfigValue::Integer(1))]);
        assert!(matches!(section, Err(ConfigError::NotEditable { .. })));
        let edit = ConfigEdit::new(key(&["t", "x"]), ConfigValue::Integer(2));
        let twice = document.apply(&[edit.clone(), edit]);
        assert!(matches!(twice, Err(ConfigError::DuplicateEdit { .. })));
        let null = document.apply(&[ConfigEdit::new(key(&["t", "x"]), ConfigValue::Null)]);
        assert!(matches!(null, Err(ConfigError::InvalidValue { .. })));
    }

    #[test]
    fn varias_edicoes_e_chave_repetida() {
        let document = doc(ConfigFormat::Properties, "a=1\nb=2\na=3\n");
        let out = edited(
            &document,
            &[
                ConfigEdit::new(key(&["a"]), ConfigValue::String("x".into())),
                ConfigEdit::new(key(&["b"]), ConfigValue::Bool(true)),
            ],
        );
        assert_eq!(out, "a=1\nb=true\na=x\n");
    }

    /// configs-7: no `.cfg` uma chave e uma categoria podem ter o mesmo caminho; vale a última
    /// ocorrência, seja qual for.
    #[test]
    fn chave_e_secao_com_o_mesmo_caminho_vale_a_ultima() {
        let edit = [ConfigEdit::new(key(&["g", "x"]), ConfigValue::Integer(2))];
        let section_last = doc(
            ConfigFormat::LegacyCfg,
            "g {\n    I:x=1\n    x {\n        I:y=1\n    }\n}\n",
        );
        assert!(matches!(
            section_last.apply(&edit),
            Err(ConfigError::NotEditable { .. })
        ));
        let text = "g {\n    x {\n        I:y=1\n    }\n    I:x=1\n}\n";
        let key_last = doc(ConfigFormat::LegacyCfg, text);
        assert_eq!(edited(&key_last, &edit), text.replace("I:x=1", "I:x=2"));
    }

    #[test]
    fn splice_recusa_trechos_invalidos() {
        let overlapping = vec![
            Replacement {
                span: TextSpan::new(0, 3),
                text: "x".into(),
            },
            Replacement {
                span: TextSpan::new(1, 2),
                text: "y".into(),
            },
        ];
        assert!(splice(b"abcd", overlapping).is_err());
        let outside = vec![Replacement {
            span: TextSpan::new(2, 9),
            text: String::new(),
        }];
        assert!(splice(b"abcd", outside).is_err());
    }

    #[test]
    fn confirmacao_pega_mudanca_errada() {
        let before = doc(ConfigFormat::Properties, "a=1\nb=2\n");
        let after = doc(ConfigFormat::Properties, "a=9\nb=3\n");
        let expected = [(key(&["a"]), ConfigValue::String("9".into()))];
        assert!(confirm(before.tree(), after.tree(), &expected).is_err());
        let wrong_value = [(key(&["a"]), ConfigValue::String("8".into()))];
        let only_a = doc(ConfigFormat::Properties, "a=9\nb=2\n");
        assert!(confirm(before.tree(), only_a.tree(), &wrong_value).is_err());
        let not_applied = [(key(&["b"]), ConfigValue::String("7".into()))];
        assert!(confirm(before.tree(), before.tree(), &not_applied).is_err());
        assert!(confirm(before.tree(), only_a.tree(), &expected).is_ok());
    }

    #[test]
    fn reescrita_sem_problemas_e_com_problema() {
        let fine = doc(ConfigFormat::Properties, "a=1\na=2\nb = x\n");
        assert!(fine.rewrite_problems().is_empty());
        // Um texto cru que parece JSON não pode ser regravado cru no options.txt.
        let tricky = doc(ConfigFormat::OptionsTxt, "a:1\nb:[1,\n");
        assert!(tricky.rewrite_problems().is_empty());
        let mut broken = doc(ConfigFormat::OptionsTxt, "a:1\nb:2\n");
        broken.styles[1] = EditStyle::Section;
        let problems = broken.rewrite_problems();
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].path, key(&["b"]));
    }

    /// configs-6: o problema pode só aparecer na releitura (a escrita da chave dá certo); mesmo
    /// assim ele é achado com poucas leituras do arquivo.
    #[test]
    fn primeiro_problema_de_reescrita_com_poucas_leituras() {
        use std::fmt::Write as _;
        let mut text = String::new();
        for number in 0..500 {
            writeln!(text, "k{number}={number}").unwrap();
        }
        let mut document = doc(ConfigFormat::Properties, &text);
        assert_eq!(document.first_rewrite_problem(), None);
        for bad in [0, 321, 499] {
            let style = document.styles[bad].clone();
            // A chave já tem `=`: mais um muda o valor que o jogo lê.
            document.styles[bad] = EditStyle::Properties {
                needs_separator: true,
                escape_unicode: true,
            };
            let before = PARSES.get();
            let problem = document.first_rewrite_problem().unwrap();
            let parses = PARSES.get() - before;
            assert_eq!(problem.path, key(&[&format!("k{bad}")]));
            assert!(parses <= 12, "{parses} leituras do arquivo");
            assert_eq!(document.rewrite_problems(), [problem]);
            document.styles[bad] = style;
        }
    }

    fn strings(items: &[&str]) -> ConfigValue {
        ConfigValue::List(
            items
                .iter()
                .map(|item| ConfigValue::String((*item).to_owned()))
                .collect(),
        )
    }

    /// configs-4: trazer uma lista muda só os itens que mudaram, em vez de recriar a lista
    /// numa linha.
    #[test]
    fn lista_em_varias_linhas_mantem_linhas_e_comentarios() {
        let toml = "l = [\r\n  \"a\", # do a\r\n  # solto\r\n  \"b\" # do b\r\n]\r\nn = 1\r\n";
        let document = doc(ConfigFormat::Toml, toml);
        let apply =
            |items: &[&str]| edited(&document, &[ConfigEdit::new(key(&["l"]), strings(items))]);
        assert_eq!(
            apply(&["a", "b", "c"]),
            toml.replace("\"b\" # do b\r\n", "\"b\", # do b\r\n  \"c\"\r\n")
        );
        assert_eq!(apply(&["a", "x"]), toml.replace("\"b\"", "\"x\""));
        assert_eq!(apply(&["b"]), toml.replace("  \"a\", # do a\r\n", ""));

        // Itens tirados e trocados em pontos separados, com aspas simples e BOM.
        let json5 = "\u{feff}{\n  l: [\n    'a', // do a\n    'b', // do b\n    'c', // do c\n    'd' // do d\n  ]\n}\n";
        let document = doc(ConfigFormat::Json5, json5);
        let apply =
            |items: &[&str]| edited(&document, &[ConfigEdit::new(key(&["l"]), strings(items))]);
        assert_eq!(
            apply(&["b", "x", "d", "e"]),
            "\u{feff}{\n  l: [\n    'b', // do b\n    'x', // do c\n    'd', // do d\n    'e'\n  ]\n}\n"
        );
    }

    /// configs-4: o JSON lê `1` como inteiro e `1.5` como decimal, então uma lista de números
    /// pode misturar os dois; ela também é editada item por item.
    #[test]
    fn varias_listas_e_valores_no_mesmo_lote() {
        let text = "{\n  \"n\": [\n    1,\n    2.50\n  ],\n  \"x\": 1,\n  \"s\": [\n    \"a\",\n    \"b\"\n  ]\n}\n";
        let document = doc(ConfigFormat::Json, text);
        let numbers = ConfigValue::List(vec![ConfigValue::Float(1.5), ConfigValue::Float(2.5)]);
        let out = edited(
            &document,
            &[
                ConfigEdit::new(key(&["s"]), strings(&["b"])),
                ConfigEdit::new(key(&["x"]), ConfigValue::Integer(2)),
                ConfigEdit::new(key(&["n"]), numbers),
            ],
        );
        assert_eq!(
            out,
            "{\n  \"n\": [\n    1.5,\n    2.50\n  ],\n  \"x\": 2,\n  \"s\": [\n    \"b\"\n  ]\n}\n"
        );
    }

    /// Listas que não dá para ler item por item continuam recriadas inteiras.
    #[test]
    fn lista_vazia_ou_com_listas_dentro_e_recriada() {
        let document = doc(
            ConfigFormat::Toml,
            "v = [\n]\nf = [\n  [1], # um\n  [2],\n]\n",
        );
        let nested = ConfigValue::List(vec![ConfigValue::List(vec![ConfigValue::Integer(3)])]);
        let out = edited(
            &document,
            &[
                ConfigEdit::new(key(&["v"]), strings(&["a"])),
                ConfigEdit::new(key(&["f"]), nested),
            ],
        );
        assert_eq!(out, "v = [\"a\"]\nf = [[3]]\n");
    }
}
