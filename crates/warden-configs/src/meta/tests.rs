//! Testes do formulário: camadas, trechos em texto, queda para texto e edição.

use super::*;

fn form(path: &str, text: &str) -> ConfigForm {
    build_form(path, text.as_bytes(), None)
}

fn fields(form: &ConfigForm) -> Vec<&ConfigField> {
    form.items
        .iter()
        .filter_map(|item| match item {
            FormItem::Field(field) => Some(field.as_ref()),
            _ => None,
        })
        .collect()
}

fn field<'f>(form: &'f ConfigForm, key: &str) -> &'f ConfigField {
    fields(form)
        .into_iter()
        .find(|field| field.key == key)
        .unwrap_or_else(|| panic!("{key} não está no formulário"))
}

fn keys(parts: &[&str]) -> Vec<FieldKey> {
    parts
        .iter()
        .map(|part| FieldKey::Name((*part).to_owned()))
        .collect()
}

#[test]
fn controles_pelo_valor_e_pelos_metadados_do_toml() {
    let text = "[geral]\n\t#Liga a geração.\n\tenabled = true\n\t# Velocidade. Default: 16\n\t# Range: 1 ~ 64\n\tspeed = 16\n\t#Fator.\n\tfactor = 0.5\n\t#Allowed Values: A, B\n\tmode = \"A\"\n\tnames = [\"x\", \"y\"]\n\tcolor = \"#ff00aa\"\n\twhen = 1979-05-27\n";
    let form = form("config/teste-common.toml", text);
    assert_eq!(form.availability, FormAvailability::Ready);
    assert!(matches!(&form.items[0], FormItem::Section(section) if section.key == "geral"));

    let enabled = field(&form, "geral.enabled");
    assert_eq!(enabled.control, FieldControl::Toggle);
    assert_eq!(enabled.value, FormValue::Bool(true));
    assert_eq!(enabled.description.as_deref(), Some("Liga a geração."));
    assert_eq!(enabled.line, 3);

    let speed = field(&form, "geral.speed");
    assert_eq!(
        speed.control,
        FieldControl::Number {
            integer: true,
            min: Some(1.0),
            max: Some(64.0)
        }
    );
    assert_eq!(speed.confidence, Confidence::High);
    assert_eq!(
        speed.description.as_deref(),
        Some("Velocidade. Default: 16")
    );
    assert_eq!(
        speed.range.as_ref().map(|range| range.inferred),
        Some(false)
    );

    let factor = field(&form, "geral.factor");
    assert_eq!(factor.value, FormValue::Float("0.5".into()));
    assert_eq!(factor.confidence, Confidence::Medium);

    let mode = field(&form, "geral.mode");
    assert_eq!(
        mode.control,
        FieldControl::Options {
            values: vec!["A".into(), "B".into()]
        }
    );
    assert_eq!(
        field(&form, "geral.names").control,
        FieldControl::List {
            item: ListItemKind::Text
        }
    );
    let color = field(&form, "geral.color");
    assert_eq!(color.control, FieldControl::Color);
    assert_eq!(color.confidence, Confidence::Low);
    assert_eq!(field(&form, "geral.when").control, FieldControl::Text);
}

#[test]
fn padrao_explicito_e_deduzido() {
    let text = "# Velocidade\n# Default: 2.0\n# Range: 0.0 ~ 100.0\na = 3.0\n#Alcance. Defaults to 20.\nb = 20\n#Sem padrão\nc = 1\n";
    let form = form("config/x-common.toml", text);
    assert_eq!(
        field(&form, "a").default,
        Some(FieldDefault {
            value: "2.0".into(),
            inferred: false,
            source: DefaultSource::SpecComment,
        })
    );
    assert_eq!(field(&form, "a").description.as_deref(), Some("Velocidade"));
    assert_eq!(
        field(&form, "b").default,
        Some(FieldDefault {
            value: "20".into(),
            inferred: true,
            source: DefaultSource::CommentPhrase,
        })
    );
    assert_eq!(field(&form, "c").default, None);
    // Só o padrão da camada A conta para "alterado" (C-06, CA-T12-09).
    assert_eq!(field(&form, "a").default_state, DefaultState::Changed);
    assert_eq!(field(&form, "b").default_state, DefaultState::Unknown);
    assert_eq!(field(&form, "c").default_state, DefaultState::Unknown);
}

#[test]
fn faixa_deduzida_tem_confianca_baixa() {
    let form = form(
        "config/x.json5",
        "{\n  // Must be between 1 and 8.\n  \"threads\": 4\n}\n",
    );
    let threads = field(&form, "threads");
    assert_eq!(
        threads.range,
        Some(FieldRange {
            min: Some(1.0),
            max: Some(8.0),
            text: "between 1 and 8".into(),
            inferred: true
        })
    );
    assert_eq!(threads.confidence, Confidence::Low);
}

#[test]
fn cfg_antigo_com_prefixos_faixa_e_valores() {
    let text = "general {\n    # Liga [default: true]\n    B:on=true\n\n    # Vento\n    #  [range: 0.0 ~ 0.5, default: 0.25]\n    D:wind=0.25\n\n    # Modo\n    # Valid values:\n    # A\n    # B\n    S:mode=A\n\n    # Limite\n    # Min: 0\n    # Max: 10\n    I:limit=3\n\n    S:list <\n        a\n        b\n     >\n}\n";
    let form = form("config/teste.cfg", text);
    assert_eq!(form.availability, FormAvailability::Ready);
    let on = field(&form, "general.on");
    assert_eq!(on.control, FieldControl::Toggle);
    assert_eq!(on.default.as_ref().map(|d| d.value.as_str()), Some("true"));
    assert_eq!(on.description.as_deref(), Some("Liga"));
    let wind = field(&form, "general.wind");
    assert_eq!(
        wind.control,
        FieldControl::Number {
            integer: false,
            min: Some(0.0),
            max: Some(0.5)
        }
    );
    assert_eq!(
        wind.default.as_ref().map(|d| d.value.as_str()),
        Some("0.25")
    );
    assert_eq!(
        field(&form, "general.mode").control,
        FieldControl::Options {
            values: vec!["A".into(), "B".into()]
        }
    );
    let limit = field(&form, "general.limit");
    assert_eq!(
        limit.control,
        FieldControl::Number {
            integer: true,
            min: Some(0.0),
            max: Some(10.0)
        }
    );
    assert_eq!(
        limit.range.as_ref().map(|r| r.text.as_str()),
        Some("0.0 ~ 10.0")
    );
    assert_eq!(
        field(&form, "general.list").value,
        FormValue::List(vec!["a".into(), "b".into()])
    );
}

#[test]
fn formatos_sem_tipo_deduzem_pelo_texto() {
    let form = form(
        "options.txt",
        "fov:0.5\nrenderDistance:12\nlang:pt_br\nautoJump:false\nrenderDistance:10\n",
    );
    assert!(matches!(
        field(&form, "fov").control,
        FieldControl::Number { integer: false, .. }
    ));
    assert_eq!(field(&form, "autoJump").control, FieldControl::Toggle);
    assert_eq!(field(&form, "lang").control, FieldControl::Text);
    // A chave repetida aparece uma vez, com o valor que o jogo lê (o último).
    let render: Vec<_> = fields(&form)
        .into_iter()
        .filter(|field| field.key == "renderDistance")
        .collect();
    assert_eq!(render.len(), 1);
    assert_eq!(render[0].value, FormValue::String("10".into()));
    assert_eq!(render[0].line, 5);
}

#[test]
fn trechos_que_so_se_editam_como_texto() {
    let text = "{\n  \"lista\": [{\"a\": 1}, {\"a\": 2}],\n  \"mista\": [1, \"x\"],\n  \"funda\": [[1]],\n  \"nada\": null,\n  \"ok\": 1\n}\n";
    let json = form("config/x.json", text);
    let snippets: Vec<(&str, SnippetReason)> = json
        .items
        .iter()
        .filter_map(|item| match item {
            FormItem::Snippet(snippet) => Some((snippet.key.as_str(), snippet.reason)),
            _ => None,
        })
        .collect();
    assert_eq!(
        snippets,
        [
            ("lista", SnippetReason::ListOfObjects),
            ("mista", SnippetReason::ComplexList),
            ("funda", SnippetReason::ComplexList),
            ("nada", SnippetReason::NullValue),
        ]
    );
    assert_eq!(fields(&json).len(), 1);
    assert!(
        !json
            .items
            .iter()
            .any(|item| matches!(item, FormItem::Section(_)))
    );

    let mut deep = String::new();
    for level in 0..=MAX_FORM_DEPTH {
        let names: Vec<String> = (0..=level).map(|n| format!("s{n}")).collect();
        deep.push('[');
        deep.push_str(&names.join("."));
        deep.push_str("]\n");
    }
    deep.push_str("v = 1\n");
    let deep_form = form("config/fundo.toml", &deep);
    assert!(deep_form.items.iter().any(|item| matches!(
        item,
        FormItem::Snippet(FormSnippet {
            reason: SnippetReason::TooDeep,
            ..
        })
    )));
}

#[test]
fn queda_para_texto_com_o_motivo() {
    let reason = |path: &str, text: &[u8]| match build_form(path, text, None).availability {
        FormAvailability::TextOnly { reason } => reason,
        FormAvailability::Ready => panic!("{path} abriu no formulário"),
    };
    assert_eq!(
        reason("config/a.yml", b"a: 1"),
        TextOnlyReason::UnsupportedFormat
    );
    assert_eq!(
        reason("config/a.cfg", b"[s]\nk = v\n"),
        TextOnlyReason::NotForgeCfg
    );
    assert_eq!(
        reason("config/a.toml", b"a = \xff"),
        TextOnlyReason::NotUtf8
    );
    assert_eq!(
        reason(
            "config/a.toml",
            &vec![b' '; crate::MAX_STRUCTURED_BYTES + 1]
        ),
        TextOnlyReason::TooLarge
    );
    assert_eq!(
        reason("config/a.toml", b"a = 1\nb = \n"),
        TextOnlyReason::ParseFailed { line: 2, column: 5 }
    );
    assert_eq!(
        reason("config/a.toml", b"# so comentario\n"),
        TextOnlyReason::NoKeys
    );
    assert_eq!(
        reason_of(&ConfigError::DuplicateEdit {
            path: KeyPath::root()
        }),
        TextOnlyReason::UnsupportedFormat
    );
}

#[test]
fn edicao_muda_so_o_valor() {
    let text = "\t#Range: 1 ~ 64\r\n\tmax = 16 # fim\r\nnome = 'x'\r\n";
    let out = apply_form_edits(
        "config/a-common.toml",
        text,
        &[FormEdit {
            path: keys(&["max"]),
            value: FormValue::Integer("32".into()),
        }],
    )
    .unwrap();
    assert_eq!(out, text.replace("16", "32"));
    let same = apply_form_edits("config/a-common.toml", text, &[]).unwrap();
    assert_eq!(same, text);
}

#[test]
fn edicao_converte_para_o_tipo_da_chave() {
    let properties = apply_form_edits(
        "x.properties",
        "a=1\nb=true\n",
        &[
            FormEdit {
                path: keys(&["a"]),
                value: FormValue::Integer("2".into()),
            },
            FormEdit {
                path: keys(&["b"]),
                value: FormValue::Bool(false),
            },
        ],
    )
    .unwrap();
    assert_eq!(properties, "a=2\nb=false\n");
    let toml = apply_form_edits(
        "x.toml",
        "l = [1, 2]\nf = 1.0\nd = 1979-05-27\nb = true\n",
        &[
            FormEdit {
                path: keys(&["l"]),
                value: FormValue::List(vec!["3".into()]),
            },
            FormEdit {
                path: keys(&["f"]),
                value: FormValue::Float("2.5".into()),
            },
            FormEdit {
                path: keys(&["d"]),
                value: FormValue::Datetime("1980-01-01".into()),
            },
            FormEdit {
                path: keys(&["b"]),
                value: FormValue::String("false".into()),
            },
        ],
    )
    .unwrap();
    assert_eq!(toml, "l = [3]\nf = 2.5\nd = 1980-01-01\nb = false\n");
}

#[test]
fn edicao_recusa_valores_que_nao_servem() {
    let text = "i = 1\nf = 1.0\nb = true\nl = [1]\ns = \"x\"\n[t]\nk = 1\n";
    let edit = |key: &str, value: FormValue| {
        apply_form_edits(
            "x.toml",
            text,
            &[FormEdit {
                path: keys(&key.split('.').collect::<Vec<_>>()),
                value,
            }],
        )
    };
    assert!(matches!(
        edit("i", FormValue::Integer("1.5".into())),
        Err(ConfigError::InvalidValue { .. })
    ));
    assert!(matches!(
        edit("f", FormValue::Float("NaN".into())),
        Err(ConfigError::InvalidValue { .. })
    ));
    assert!(matches!(
        edit("b", FormValue::String("talvez".into())),
        Err(ConfigError::InvalidValue { .. })
    ));
    assert!(matches!(
        edit("l", FormValue::String("1".into())),
        Err(ConfigError::InvalidValue { .. })
    ));
    assert!(matches!(
        edit("l", FormValue::List(vec!["x".into()])),
        Err(ConfigError::InvalidValue { .. })
    ));
    assert!(matches!(
        edit("s", FormValue::List(vec![])),
        Err(ConfigError::InvalidValue { .. })
    ));
    assert!(matches!(
        edit("t", FormValue::Integer("1".into())),
        Err(ConfigError::NotEditable { .. })
    ));
    assert!(matches!(
        edit("y", FormValue::Integer("1".into())),
        Err(ConfigError::PathNotFound { .. })
    ));
    assert!(matches!(
        apply_form_edits("x.yml", "a: 1", &[]),
        Err(ConfigError::EditNotConfirmed { .. })
    ));
    assert!(matches!(
        apply_form_edits(
            "x.json",
            "{\"n\": null}",
            &[FormEdit {
                path: keys(&["n"]),
                value: FormValue::String("a".into())
            }]
        ),
        Err(ConfigError::InvalidValue { .. })
    ));
    let mixed = to_config_value(
        &KeyPath::root(),
        &ConfigValue::List(vec![ConfigValue::Integer(1), ConfigValue::Bool(true)]),
        &FormValue::List(vec![]),
    );
    assert!(mixed.is_err());
    assert_eq!(
        item_value(&KeyPath::root(), ListItemKind::Bool, "true").unwrap(),
        ConfigValue::Bool(true)
    );
}

#[test]
fn caminhos_vao_e_voltam() {
    let path = KeyPath::from_keys(["a"]).child_index(2);
    let back = from_keys(&to_keys(&path));
    assert_eq!(back, path);
    let json = serde_json::to_string(&to_keys(&path)).unwrap();
    assert_eq!(json, "[\"a\",2]");
}

fn snippet_reasons(form: &ConfigForm) -> Vec<(&str, SnippetReason)> {
    form.items
        .iter()
        .filter_map(|item| match item {
            FormItem::Snippet(snippet) => Some((snippet.key.as_str(), snippet.reason)),
            _ => None,
        })
        .collect()
}

#[test]
fn valores_que_o_formulario_nao_regrava_sem_perder_o_jeito() {
    // Linha continuada com `\` e chave sozinha, sem `=`: só no texto.
    let properties = form(
        "config/x.properties",
        "a=1\r\nsozinha\r\nlonga=um \\\r\n    dois\r\nvazia=\r\n",
    );
    assert_eq!(
        snippet_reasons(&properties),
        [
            ("sozinha", SnippetReason::KeyWithoutValue),
            ("longa", SnippetReason::MultilineValue),
        ]
    );
    assert_eq!(fields(&properties).len(), 2);
    // Texto de várias linhas do TOML.
    let toml = form("config/x.toml", "t = \"\"\"\num\ndois\"\"\"\nn = 1\n");
    assert_eq!(
        snippet_reasons(&toml),
        [("t", SnippetReason::MultilineValue)]
    );
}

#[test]
fn tirar_itens_separados_mantem_o_comentario_de_cada_item() {
    let text = "{\n  \"lista\": [\n    \"a\", // do a\n    \"b\", // do b\n    \"c\", // do c\n    \"d\" // do d\n  ]\n}\n";
    let list =
        |items: &[&str]| FormValue::List(items.iter().map(|item| (*item).to_owned()).collect());
    let edit = |text: &str, value: FormValue| {
        apply_form_edits(
            "config/x.json5",
            text,
            &[FormEdit {
                path: keys(&["lista"]),
                value,
            }],
        )
        .unwrap()
    };
    let out = edit(text, list(&["b", "d"]));
    assert_eq!(
        out,
        "{\n  \"lista\": [\n    \"b\", // do b\n    \"d\" // do d\n  ]\n}\n"
    );
    // Trocar dois itens separados também mexe só nas linhas deles.
    let out = edit(text, list(&["x", "b", "y", "d"]));
    assert_eq!(
        out,
        "{\n  \"lista\": [\n    \"x\", // do a\n    \"b\", // do b\n    \"y\", // do c\n    \"d\" // do d\n  ]\n}\n"
    );
    assert_eq!(edit(&out, list(&["a", "b", "c", "d"])), text);
}

#[test]
fn esvaziar_lista_com_comentario_de_bloco_nao_deixa_linha_em_branco() {
    let text = "{\n  \"lista\": [\n    \"a\", /* um */\n    \"b\"\n  ]\n}\n";
    let out = apply_form_edits(
        "config/x.json5",
        text,
        &[FormEdit {
            path: keys(&["lista"]),
            value: FormValue::List(Vec::new()),
        }],
    )
    .unwrap();
    assert_eq!(out, "{\n  \"lista\": [\n  ]\n}\n");
}

fn edit_one(path: &str, text: &str, key: &str, value: FormValue) -> String {
    let edit = FormEdit {
        path: keys(&[key]),
        value,
    };
    apply_form_edits(path, text, &[edit]).unwrap()
}

/// configs-10: o que a pessoa digita só vai como está para o `.json` se for número na norma.
#[test]
fn numero_digitado_fora_da_norma_do_json_sai_na_forma_normal() {
    let float = |path: &str, typed: &str| {
        edit_one(path, "{\"a\": 0.25}", "a", FormValue::Float(typed.into()))
    };
    let json = "config/x.json";
    for (typed, written) in [
        (".5", "0.5"),
        ("-.5", "-0.5"),
        ("5.", "5.0"),
        ("+0.5", "0.5"),
        ("00.5", "0.5"),
        ("0.50", "0.50"),
        ("-1e3", "-1e3"),
        ("1.5E+2", "1.5E+2"),
    ] {
        assert_eq!(float(json, typed), format!("{{\"a\": {written}}}"));
    }
    // O JSON5 aceita as formas curtas: fica como foi digitado.
    assert_eq!(float("config/x.json5", ".5"), "{\"a\": .5}");
    assert_eq!(
        edit_one(json, "{\"a\": 1}", "a", FormValue::Integer("+5".into())),
        "{\"a\": 5}"
    );
    let list = FormValue::List(vec![".5".into(), "0.20".into()]);
    assert_eq!(
        edit_one(json, "{\"a\": [0.25]}", "a", list),
        "{\"a\": [0.5, 0.20]}"
    );
}

/// configs-9: num arquivo só ASCII que escreve `§` como `\u00a7`, o texto novo segue igual.
#[test]
fn escape_unicode_do_arquivo_continua_escapado() {
    let text = |value: &str| FormValue::String(value.into());
    let json = r#"{"n": "\u00a7cA"}"#;
    let out = edit_one("config/x.json", json, "n", text("§cB \u{1F600}"));
    assert_eq!(out, r#"{"n": "\u00a7cB \ud83d\ude00"}"#);
    assert_eq!(edit_one("config/x.json", &out, "n", text("§cA")), json);

    let toml = "n = \"\\u00A7cA\"\n";
    let out = edit_one("config/x.toml", toml, "n", text("§cB \u{1F600}"));
    assert_eq!(out, "n = \"\\u00A7cB \\U0001F600\"\n");
    assert_eq!(edit_one("config/x.toml", &out, "n", text("§cA")), toml);

    let list = FormValue::List(vec!["§cB".into()]);
    assert_eq!(
        edit_one("config/x.json", r#"{"n": ["\u00a7cA"]}"#, "n", list),
        r#"{"n": ["\u00a7cB"]}"#
    );

    // Sem escape no valor antigo, ou com o caractere cru no arquivo, nada é escapado.
    for original in [
        r#"{"n": "A"}"#,
        r#"{"n": "\\u00a7A"}"#,
        r#"{"n": "\u0041"}"#,
        r#"{"n": "\u00a7A", "o": "é"}"#,
    ] {
        let out = edit_one("config/x.json", original, "n", text("é"));
        assert!(out.starts_with(r#"{"n": "é""#), "{out}");
    }
}

/// [`edit::gaps`] entre duas listas de números e quantas comparações ele fez.
fn counted_gaps(old: &[usize], new: &[usize]) -> (Vec<edit::Gap>, usize) {
    let compared = std::cell::Cell::new(0);
    let found = edit::gaps(old.len(), new.len(), |i, j| {
        compared.set(compared.get() + 1);
        old[i] == new[j]
    });
    (found, compared.get())
}

/// configs-5: acrescentar no fim de uma lista grande não compara todos os itens com todos.
#[test]
fn mudanca_no_fim_da_lista_grande_compara_cada_item_poucas_vezes() {
    let old: Vec<usize> = (0..1_000).collect();
    let mut new = old.clone();
    new.push(1_000);
    let (found, compared) = counted_gaps(&old, &new);
    assert_eq!(
        found,
        [edit::Gap {
            old: 1_000..1_000,
            new: 1_000..1_001
        }]
    );
    assert!(compared <= 4 * old.len(), "{compared} comparações");
}

/// configs-5: acima do teto, o miolo inteiro vira um trecho só, sem montar a tabela.
#[test]
fn miolo_grande_demais_vira_um_trecho_so() {
    let old: Vec<usize> = (0..2_100).collect();
    // O primeiro e o último ficam; os outros trocam de lugar.
    let mut new = old.clone();
    new[1..2_099].reverse();
    let (found, compared) = counted_gaps(&old, &new);
    assert_eq!(
        found,
        [edit::Gap {
            old: 1..2_099,
            new: 1..2_099
        }]
    );
    assert!(compared <= 4 * old.len(), "{compared} comparações");
}

#[test]
fn trechos_no_miolo_contam_do_comeco_da_lista() {
    let (found, _) = counted_gaps(&[0, 1, 2, 3, 4, 5], &[0, 2, 9, 4, 5]);
    assert_eq!(
        found,
        [
            edit::Gap {
                old: 1..2,
                new: 1..1
            },
            edit::Gap {
                old: 3..4,
                new: 2..3
            },
        ]
    );
}

/// configs-2: a quebra de linha escapada (`\n`) chega à tela como quebra de verdade, e os
/// controles do formulário não a devolvem: o campo de texto a apaga e a lista vira dois itens.
#[test]
fn texto_com_quebra_de_linha_escapada_fica_no_texto() {
    let multiline = |keys: &[&'static str]| -> Vec<(&str, SnippetReason)> {
        keys.iter()
            .map(|key| (*key, SnippetReason::MultilineValue))
            .collect()
    };
    let json = form(
        "config/x.json",
        r#"{"t": "a\nb", "l": ["a\nb", "c"], "r": "a\rb", "ok": "a\tb", "n": ["c"]}"#,
    );
    assert_eq!(snippet_reasons(&json), multiline(&["t", "l", "r"]));
    assert_eq!(fields(&json).len(), 2);
    let toml = form(
        "config/x.toml",
        "t = \"a\\nb\"\nl = [\"a\\nb\"]\nok = 'a\\nb'\n",
    );
    assert_eq!(snippet_reasons(&toml), multiline(&["t", "l"]));
    let properties = form("config/x.properties", "t=a\\nb\nok=a\\\\nb\n");
    assert_eq!(snippet_reasons(&properties), multiline(&["t"]));
}

/// configs-6: uma chave que não se reescreve não faz o arquivo ser relido uma vez por chave.
#[test]
fn chave_malformada_nao_rele_o_arquivo_por_chave() {
    use std::fmt::Write as _;
    let mut text = "geral {\n".to_owned();
    for number in 0..500 {
        writeln!(text, "    I:k{number}={number}").unwrap();
    }
    text.push_str("    I:ruim=\n}\n");
    let before = crate::document::PARSES.get();
    let form = form("config/x.cfg", &text);
    let parses = crate::document::PARSES.get() - before;
    assert_eq!(
        form.availability,
        FormAvailability::TextOnly {
            reason: TextOnlyReason::NotIdentical {
                key: "geral.ruim".to_owned()
            }
        }
    );
    assert!(parses <= 12, "{parses} leituras do arquivo");
}

/// configs-7: chave repetida aparece uma vez, no lugar e com o valor da última ocorrência.
#[test]
fn chave_repetida_mostra_so_a_ultima() {
    let form = form("config/x.properties", "a=1\nb=2\na=3\nc=4\na=5\nb=6\n");
    let shown: Vec<(&str, u32)> = fields(&form)
        .iter()
        .map(|field| (field.key.as_str(), field.line))
        .collect();
    assert_eq!(shown, [("c", 4), ("a", 5), ("b", 6)]);
}
