//! Camada B: abre uma classe de mixin com o `cafebabe` (sem decodificar o bytecode) e lê a
//! `@Mixin` (alvos e prioridade) e os injetores de cada método (método-alvo, `@At`, seletor e
//! `require`), traduzidos pelo refmap.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::AssertUnwindSafe;

use cafebabe::attributes::{Annotation, AnnotationElementValue, AttributeData, AttributeInfo};
use cafebabe::constant_pool::{ConstantPoolItem, LiteralConstant};
use cafebabe::descriptors::FieldType;
use cafebabe::{ClassFile, ParseOptions, parse_class_with_options};

use crate::depth::refusal;
use crate::model::{At, Change, ChangeKind, IssueKind, MixinClass};
use crate::refmap::{Refmap, method_name};

const MIXIN: &str = "org/spongepowered/asm/mixin/Mixin";

/// Quantas alterações (alvos × métodos × `@At`) uma classe pode ter. Um pack inteiro de 500 mods
/// fica perto de 10 mil; sem teto, uma classe pequena feita de propósito pediria gigabytes.
const MAX_CHANGES: usize = 50_000;

/// Quanto texto os alvos e as alterações de uma classe podem guardar. A conferência da classe já
/// limita o que ela aponta; isto limita o que o refmap acrescenta e o que alvos × métodos × `@At`
/// repetem.
const MAX_CLASS_TEXT: usize = 8 * 1024 * 1024;

/// Quanto ainda pode ser guardado, em bytes.
pub(crate) struct TextBudget(usize);

impl TextBudget {
    pub(crate) fn new(bytes: usize) -> Self {
        Self(bytes)
    }

    fn take(&mut self, bytes: usize) -> Result<(), IssueKind> {
        self.0 = self.0.checked_sub(bytes).ok_or(IssueKind::TooLarge)?;
        Ok(())
    }

    /// Desconta um texto que vai ficar guardado sozinho, com a estrutura que o segura.
    pub(crate) fn keep(&mut self, bytes: usize) -> Result<(), IssueKind> {
        self.take(bytes.saturating_add(size_of::<String>()))
    }

    /// Desconta o que o refmap fez um nome crescer, antes de copiá-lo.
    pub(crate) fn grown(&mut self, written: &str, mapped: &str) -> Result<(), IssueKind> {
        self.take(mapped.len().saturating_sub(written.len()))
    }
}

/// O que a config diz sobre as classes dela.
pub(crate) struct ConfigDefaults<'a> {
    pub(crate) name: &'a str,
    pub(crate) priority: i32,
    pub(crate) plugin: bool,
    pub(crate) default_require: Option<i32>,
    pub(crate) refmap: &'a Refmap,
}

/// O que uma classe lida ocupa além do texto das alterações, que já foi cobrado: as próprias
/// alterações, o nome, a config, os alvos e as classes citadas.
fn kept_bytes(class: &MixinClass) -> usize {
    let strings = [&class.name, &class.config]
        .into_iter()
        .chain(&class.targets)
        .chain(&class.refs)
        .map(|text| text.len() + size_of::<String>())
        .sum::<usize>();
    size_of::<MixinClass>() + strings + class.changes.len() * size_of::<Change>()
}

/// Lê a classe `internal` (nome interno). Erro: classe ilegível, sem `@Mixin` ou com alterações
/// ou textos demais. `jar` é o que o jar ainda pode guardar.
pub(crate) fn parse_mixin_class(
    bytes: &[u8],
    internal: &str,
    config: &ConfigDefaults<'_>,
    counts: &mut BTreeMap<String, u32>,
    jar: &mut TextBudget,
) -> Result<MixinClass, IssueKind> {
    // O leitor não deveria entrar em pânico com bytes estranhos, mas a entrada não é confiável:
    // um jar corrompido nunca derruba a análise do pack.
    let mut local_counts = BTreeMap::new();
    let allowed = jar.0.min(MAX_CLASS_TEXT);
    let mut text = TextBudget::new(allowed);
    let parsed = std::panic::catch_unwind(AssertUnwindSafe(|| {
        read_class(bytes, internal, config, &mut local_counts, &mut text)
    }))
    .unwrap_or(Err(IssueKind::UnreadableClass))?;
    jar.take((allowed - text.0).saturating_add(kept_bytes(&parsed)))?;
    for (name, count) in local_counts {
        *counts.entry(name).or_default() += count;
    }
    Ok(parsed)
}

/// Abre a classe, sem decodificar o bytecode. É a única porta para o `cafebabe`: a conferência da
/// pilha e da memória vem antes, porque estouro de qualquer uma encerra o app e o `catch_unwind`
/// não o segura.
fn open_class(bytes: &[u8]) -> Result<ClassFile<'_>, IssueKind> {
    if let Some(kind) = refusal(bytes) {
        return Err(kind);
    }
    let mut options = ParseOptions::default();
    options.parse_bytecode(false);
    parse_class_with_options(bytes, &options).map_err(|_| IssueKind::UnreadableClass)
}

#[allow(clippy::too_many_lines)] // uma passagem pela classe, na ordem do formato
fn read_class(
    bytes: &[u8],
    internal: &str,
    config: &ConfigDefaults<'_>,
    counts: &mut BTreeMap<String, u32>,
    text: &mut TextBudget,
) -> Result<MixinClass, IssueKind> {
    let class = open_class(bytes)?;
    let refmap = config.refmap;

    let mut targets = Vec::new();
    let mut priority = config.priority;
    let mut is_mixin = false;
    for annotation in annotations(&class.attributes) {
        if type_name(annotation) != MIXIN {
            continue;
        }
        is_mixin = true;
        match element(annotation, "value") {
            Some(AnnotationElementValue::ArrayValue(values)) => {
                for value in values {
                    if let AnnotationElementValue::ClassLiteral { class_name } = value {
                        targets.push(descriptor_class(class_name));
                    }
                }
            }
            Some(AnnotationElementValue::ClassLiteral { class_name }) => {
                targets.push(descriptor_class(class_name));
            }
            _ => {}
        }
        for target in strings(element(annotation, "targets")) {
            let mapped = refmap.map(internal, &target);
            text.grown(&target, mapped)?;
            targets.push(mapped.replace('.', "/"));
        }
        if let Some(value) = int(element(annotation, "priority")) {
            priority = value;
        }
    }
    if !is_mixin {
        return Err(IssueKind::NotAMixin);
    }
    targets.sort();
    targets.dedup();

    let mut refs: BTreeSet<String> = targets.iter().cloned().collect();
    for item in class.constantpool_iter() {
        match item {
            ConstantPoolItem::ClassInfo(name) => {
                refs.insert(descriptor_class(&name));
            }
            ConstantPoolItem::MethodRef(member)
            | ConstantPoolItem::FieldRef(member)
            | ConstantPoolItem::InterfaceMethodRef(member) => {
                refs.insert(member.class_name.to_string());
            }
            _ => {}
        }
    }

    let mut changes = Vec::new();
    for method in &class.methods {
        let descriptor = method.descriptor.to_string();
        for part in descriptor.split(';') {
            if let Some(start) = part.find('L') {
                refs.insert(part[start + 1..].to_owned());
            }
        }
        for annotation in annotations(&method.attributes) {
            let name = type_name(annotation);
            if let Some(counted) = counted_only(&name) {
                *counts.entry(counted.to_owned()).or_default() += 1;
                continue;
            }
            let Some(kind) = ChangeKind::from_annotation(&name) else {
                continue;
            };
            *counts.entry(kind.annotation().to_owned()).or_default() += 1;
            let require = int(element(annotation, "require"));
            let selector = selector_of(kind, annotation, &descriptor);
            let methods: Vec<(String, String)> = if kind == ChangeKind::Overwrite {
                vec![(method.name.to_string(), String::new())]
            } else {
                strings(element(annotation, "method"))
                    .iter()
                    .map(|written| {
                        let mapped = refmap.map(internal, written);
                        text.grown(written, mapped)?;
                        let runtime = method_name(mapped);
                        let named = method_name(written);
                        let named = if named == runtime {
                            String::new()
                        } else {
                            named
                        };
                        Ok((runtime, named))
                    })
                    .collect::<Result<_, IssueKind>>()?
            };
            let mut ats = Vec::new();
            match element(annotation, "at") {
                Some(AnnotationElementValue::AnnotationValue(at)) => {
                    ats.push(at_of(at, internal, refmap, text)?);
                }
                Some(AnnotationElementValue::ArrayValue(values)) => {
                    for value in values {
                        if let AnnotationElementValue::AnnotationValue(at) = value {
                            ats.push(at_of(at, internal, refmap, text)?);
                        }
                    }
                }
                _ => {}
            }
            if ats.is_empty() {
                let value = match kind {
                    ChangeKind::Overwrite => "OVERWRITE",
                    ChangeKind::ModifyConstant => "CONSTANT",
                    ChangeKind::WrapMethod => "WRAP_METHOD",
                    _ => "?",
                };
                let target = if kind == ChangeKind::ModifyConstant {
                    constant_key(annotation)
                } else {
                    String::new()
                };
                ats.push(At {
                    value: value.to_owned(),
                    target,
                });
            }
            let added = targets
                .len()
                .saturating_mul(methods.len())
                .saturating_mul(ats.len());
            if changes.len().saturating_add(added) > MAX_CHANGES {
                return Err(IssueKind::TooLarge);
            }
            // O que as `added` alterações vão guardar: cada alvo, método e `@At` repetido pelas
            // combinações dos outros dois.
            let times = |bytes: usize, one: usize, other: usize| {
                bytes.saturating_mul(one.saturating_mul(other))
            };
            let target_bytes = targets.iter().map(String::len).sum();
            let method_bytes = methods.iter().map(|(a, b)| a.len() + b.len()).sum();
            let at_bytes = ats.iter().map(|at| at.value.len() + at.target.len()).sum();
            text.take(
                times(target_bytes, methods.len(), ats.len())
                    .saturating_add(times(method_bytes, targets.len(), ats.len()))
                    .saturating_add(times(at_bytes, targets.len(), methods.len()))
                    .saturating_add(selector.len().saturating_mul(added)),
            )?;
            for target_class in &targets {
                for (runtime, named) in &methods {
                    for at in &ats {
                        changes.push(Change {
                            kind,
                            target_class: target_class.clone(),
                            method: runtime.clone(),
                            method_named: named.clone(),
                            at: at.clone(),
                            selector: selector.clone(),
                            require,
                        });
                    }
                }
            }
        }
    }

    Ok(MixinClass {
        name: internal.to_owned(),
        config: config.name.to_owned(),
        plugin: config.plugin,
        priority,
        default_require: config.default_require,
        targets,
        changes,
        refs: refs.into_iter().filter(|r| !r.is_empty()).collect(),
    })
}

/// Os textos (`CONSTANT_String`) de uma classe qualquer (plugin, config, compat), enquanto o jar
/// puder guardar.
pub(crate) fn string_constants(bytes: &[u8], out: &mut BTreeSet<String>, jar: &mut TextBudget) {
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
        if let Ok(class) = open_class(bytes) {
            for item in class.constantpool_iter() {
                if let ConstantPoolItem::LiteralConstant(LiteralConstant::String(text)) = item
                    && text.len() <= 200
                    && !out.contains(text.as_ref())
                    && jar.keep(text.len()).is_ok()
                {
                    out.insert(text.to_string());
                }
            }
        }
    }));
}

fn counted_only(type_name: &str) -> Option<&'static str> {
    if !type_name.starts_with("org/spongepowered/asm/mixin/") {
        return None;
    }
    match type_name.rsplit('/').next().unwrap_or(type_name) {
        "Shadow" => Some("Shadow"),
        "Accessor" => Some("Accessor"),
        "Invoker" => Some("Invoker"),
        _ => None,
    }
}

/// `Lnet/minecraft/class_1;` (ou `[L…;`) → `net/minecraft/class_1`.
fn descriptor_class(descriptor: &str) -> String {
    let trimmed = descriptor.trim_start_matches('[');
    trimmed.strip_prefix('L').map_or_else(
        || trimmed.to_owned(),
        |inner| inner.trim_end_matches(';').to_owned(),
    )
}

fn element<'b, 'a>(
    annotation: &'b Annotation<'a>,
    name: &str,
) -> Option<&'b AnnotationElementValue<'a>> {
    annotation
        .elements
        .iter()
        .find(|e| e.name == name)
        .map(|e| &e.value)
}

fn strings(value: Option<&AnnotationElementValue<'_>>) -> Vec<String> {
    match value {
        Some(AnnotationElementValue::StringConstant(text)) => vec![text.to_string()],
        Some(AnnotationElementValue::ArrayValue(values)) => values
            .iter()
            .filter_map(|v| match v {
                AnnotationElementValue::StringConstant(text) => Some(text.to_string()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn int(value: Option<&AnnotationElementValue<'_>>) -> Option<i32> {
    match value {
        Some(AnnotationElementValue::IntConstant(number)) => Some(*number),
        _ => None,
    }
}

fn annotations<'x, 'a>(attributes: &'x [AttributeInfo<'a>]) -> Vec<&'x Annotation<'a>> {
    let mut out = Vec::new();
    for attribute in attributes {
        if let AttributeData::RuntimeVisibleAnnotations(list)
        | AttributeData::RuntimeInvisibleAnnotations(list) = &attribute.data
        {
            out.extend(list.iter());
        }
    }
    out
}

fn type_name(annotation: &Annotation<'_>) -> String {
    match &annotation.type_descriptor.field_type {
        FieldType::Object(class) => class.to_string(),
        other => other.to_string(),
    }
}

fn at_of(
    at: &Annotation<'_>,
    internal: &str,
    refmap: &Refmap,
    text: &mut TextBudget,
) -> Result<At, IssueKind> {
    let value = strings(element(at, "value"))
        .into_iter()
        .next()
        .unwrap_or_default();
    let target = match strings(element(at, "target")).into_iter().next() {
        Some(written) => {
            let mapped = refmap.map(internal, &written);
            text.grown(&written, mapped)?;
            mapped.to_owned()
        }
        None => String::new(),
    };
    Ok(At { value, target })
}

fn constant_key(annotation: &Annotation<'_>) -> String {
    let constants: Vec<&Annotation<'_>> = match element(annotation, "constant") {
        Some(AnnotationElementValue::AnnotationValue(constant)) => vec![constant],
        Some(AnnotationElementValue::ArrayValue(values)) => values
            .iter()
            .filter_map(|v| match v {
                AnnotationElementValue::AnnotationValue(constant) => Some(constant),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    constants
        .iter()
        .map(|constant| {
            constant
                .elements
                .iter()
                .map(|e| format!("{}={}", e.name, value_text(&e.value)))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn value_text(value: &AnnotationElementValue<'_>) -> Cow<'static, str> {
    match value {
        AnnotationElementValue::IntConstant(n)
        | AnnotationElementValue::ByteConstant(n)
        | AnnotationElementValue::CharConstant(n)
        | AnnotationElementValue::ShortConstant(n) => n.to_string().into(),
        AnnotationElementValue::BooleanConstant(n) => (*n != 0).to_string().into(),
        AnnotationElementValue::LongConstant(n) => n.to_string().into(),
        AnnotationElementValue::FloatConstant(n) => n.to_string().into(),
        AnnotationElementValue::DoubleConstant(n) => n.to_string().into(),
        AnnotationElementValue::StringConstant(text) => text.to_string().into(),
        AnnotationElementValue::ClassLiteral { class_name } => class_name.to_string().into(),
        AnnotationElementValue::EnumConstant { const_name, .. } => const_name.to_string().into(),
        AnnotationElementValue::AnnotationValue(_) | AnnotationElementValue::ArrayValue(_) => {
            "?".into()
        }
    }
}

/// Seletor do `@ModifyVariable` (`ordinal`, `index`, `name`, `argsOnly` e o tipo do primeiro
/// parâmetro do método, que é o tipo da variável) e do `@ModifyArg` (`index` e o tipo); `*` no
/// `@ModifyArgs`, que mexe em todos os argumentos.
fn selector_of(kind: ChangeKind, annotation: &Annotation<'_>, handler: &str) -> String {
    let get = |name: &str| {
        element(annotation, name)
            .map(|v| value_text(v).into_owned())
            .unwrap_or_default()
    };
    let first = first_parameter(handler);
    match kind {
        ChangeKind::ModifyVariable => format!(
            "ord={};idx={};name={};args={};type={first}",
            get("ordinal"),
            get("index"),
            strings(element(annotation, "name")).join("|"),
            get("argsOnly")
        ),
        ChangeKind::ModifyArg => format!("idx={};type={first}", get("index")),
        ChangeKind::ModifyArgs => "*".to_owned(),
        _ => String::new(),
    }
}

/// O tipo do primeiro parâmetro de um descritor de método (`(I)V` → `I`).
fn first_parameter(descriptor: &str) -> &str {
    let Some(params) = descriptor.strip_prefix('(') else {
        return "";
    };
    let bytes = params.as_bytes();
    let mut end = 0;
    while bytes.get(end) == Some(&b'[') {
        end += 1;
    }
    match bytes.get(end) {
        Some(b'L') => params[end..].find(';').map_or("", |i| &params[..=end + i]),
        Some(b')') | None => "",
        Some(_) => &params[..=end],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primeiro_parametro() {
        assert_eq!(first_parameter("(I)V"), "I");
        assert_eq!(
            first_parameter("([[Ljava/lang/String;I)V"),
            "[[Ljava/lang/String;"
        );
        assert_eq!(first_parameter("()V"), "");
        assert_eq!(first_parameter("V"), "");
        assert_eq!(first_parameter("([J)V"), "[J");
    }

    #[test]
    fn classe_do_descritor() {
        assert_eq!(
            descriptor_class("Lnet/minecraft/class_1;"),
            "net/minecraft/class_1"
        );
        assert_eq!(descriptor_class("[La/B;"), "a/B");
        assert_eq!(descriptor_class("a/B"), "a/B");
    }

    #[test]
    fn bytes_quaisquer_nao_derrubam() {
        let refmap = Refmap::default();
        let config = ConfigDefaults {
            name: "x.mixins.json",
            priority: 1000,
            plugin: false,
            default_require: None,
            refmap: &refmap,
        };
        let mut counts = BTreeMap::new();
        for bytes in [
            &b""[..],
            b"\xCA\xFE\xBA\xBE",
            b"\xCA\xFE\xBA\xBE\x00\x00\x00\x34\xFF\xFF",
            b"PK\x03\x04",
        ] {
            assert_eq!(
                parse_mixin_class(
                    bytes,
                    "a/B",
                    &config,
                    &mut counts,
                    &mut TextBudget::new(MAX_CLASS_TEXT)
                ),
                Err(IssueKind::UnreadableClass)
            );
        }
        let mut out = BTreeSet::new();
        string_constants(b"\xCA\xFE", &mut out, &mut TextBudget::new(MAX_CLASS_TEXT));
        assert!(out.is_empty());
    }
}
