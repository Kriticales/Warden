//! Avaliação pura das regras da ARCHITECTURE §9.2.

use std::collections::{HashMap, HashSet};

use warden_jarmeta::index::PackIndex;
use warden_jarmeta::{
    Dependency, DependencyKind, DescriptorKind, Environment, Loader, LoaderTolerance, MavenFlavor,
    ModMetadata, Side as JarSide, VersionRange,
};
use warden_packwiz::Side;

use crate::Result;
use crate::graph::{
    FABRIC_API, builtin, connector_key, normalize_id, original_fabric_api, runs_through_connector,
    walk_kept,
};
use crate::model::{Evidence, Finding, ItemRef, RuleCode, Severity, SideChoice, SuggestedFix};
use crate::pretest::curated;
use crate::pretest::mc_version::{for_fabric, release_cmp};
use crate::pretest::{ApiRelationKind, Input, PackItem, Pass, ReleaseChannel};

#[derive(Clone, Copy)]
struct SeenMod<'a> {
    item: &'a PackItem,
    meta: &'a ModMetadata,
    /// O mod do próprio jar, e não uma biblioteca embutida (jar-in-jar).
    top: bool,
}

/// Um item que fornece um id: a versão que ele declara é a do mod dono.
#[derive(Clone, Copy)]
struct Owner<'a> {
    item: &'a PackItem,
    version: Option<&'a str>,
    /// O mod do próprio jar, e não uma biblioteca embutida (jar-in-jar).
    top: bool,
}

/// Quem fornece cada id (o próprio, os `provides` e os das bibliotecas embutidas).
#[derive(Default)]
struct Owners<'a> {
    /// Pelo id em minúsculas.
    exact: HashMap<String, Vec<Owner<'a>>>,
    /// Pelo id como o Connector compara ([`connector_key`]).
    normalized: HashMap<String, Vec<Owner<'a>>>,
}

impl<'a> Owners<'a> {
    fn add(&mut self, id: &str, owner: Owner<'a>) {
        self.exact.entry(id.to_lowercase()).or_default().push(owner);
        self.normalized
            .entry(connector_key(id))
            .or_default()
            .push(owner);
    }

    /// Os donos de um id (minúsculo, como nos dados curados).
    fn get(&self, id: &str) -> Option<&Vec<Owner<'a>>> {
        self.exact.get(id)
    }

    /// Quem atende a dependência no lado dela. `connector`: o pedido vem de um mod Fabric no
    /// Forge ou no NeoForge, onde vale o id normalizado (a Forgified Fabric API se chama
    /// `fabric_api`, e os mods Fabric pedem `fabric-api`). As duas grafias podem estar no pack ao
    /// mesmo tempo: a cópia embutida num mod Fabric e a biblioteca nativa.
    fn serving(&self, dep: &Dependency, connector: bool) -> Vec<Owner<'a>> {
        let owners = if connector {
            self.normalized.get(&connector_key(&dep.id))
        } else {
            self.exact.get(&dep.id.to_lowercase())
        };
        owners
            .into_iter()
            .flatten()
            .filter(|owner| side_applies(dep.side, &owner.item.side))
            .copied()
            .collect()
    }
}

#[allow(clippy::too_many_lines)] // Uma passagem preserva os índices de mods e evidências entre as regras.
pub(super) fn analyze(input: &Input) -> Result<Vec<Finding>> {
    let catalogs = curated::get()?;
    let mut findings = Vec::new();
    let mut hashes: HashMap<&str, &PackItem> = HashMap::new();
    let mut projects: HashMap<(&str, &str), &PackItem> = HashMap::new();
    let mut cross_source: HashMap<String, (&PackItem, crate::Source)> = HashMap::new();
    // O mesmo projeto por outra fonte: (fonte, ID) do equivalente → item que o declarou.
    let mut equivalent_of: HashMap<(crate::Source, &str), &PackItem> = HashMap::new();
    let mut cross_pairs: HashSet<(&str, &str)> = HashSet::new();
    let mut ids = Owners::default();
    let mut unconfirmed = Vec::new();
    let tolerance = LoaderTolerance::of(
        input.pack.loader,
        &input.pack.minecraft,
        &input.pack.loader_version,
    );
    let connector = has_connector(input);
    let forgified = has_forgified(input);

    for item in &input.items {
        if let Some(hash) = item.file_hash.as_deref().filter(|s| !s.is_empty())
            && let Some(other) = hashes.insert(hash, item)
        {
            findings.push(pair_finding(
                "E_DUPLICATE_FILE",
                Severity::Error,
                other,
                item,
                installed_ev(other, format!("hash dos bytes: {hash}")),
                installed_ev(item, format!("hash dos bytes: {hash}")),
            ));
        }
        if connector {
            findings.extend(original_fabric_api_finding(input, item, forgified));
        }
        if let Some(api) = &item.api {
            let source = source_key(api.source);
            if !api.project_id.is_empty()
                && let Some(other) = projects.insert((source, &api.project_id), item)
            {
                findings.push(pair_finding(
                    "E_DUPLICATE_FILE",
                    Severity::Error,
                    other,
                    item,
                    api_ev(other, "project_id"),
                    api_ev(item, "project_id"),
                ));
            }
            if let Some(slug) = api.project_slug.as_deref().filter(|v| !v.is_empty())
                && let Some((other, source)) =
                    cross_source.insert(slug.to_ascii_lowercase(), (item, api.source))
                && source != api.source
                && cross_pairs.insert(pair_key(other, item))
            {
                findings.push(pair_finding(
                    "E_DUPLICATE_FILE",
                    Severity::Error,
                    other,
                    item,
                    api_ev(other, "slug"),
                    api_ev(item, "slug"),
                ));
            }
            // O mesmo projeto por outra fonte, achado pelo hash ou pelo nome (num sentido ou
            // no outro).
            let twin = api
                .equivalents
                .iter()
                .find_map(|(source, id)| projects.get(&(source_key(*source), id.as_str())).copied())
                .or_else(|| {
                    equivalent_of
                        .get(&(api.source, api.project_id.as_str()))
                        .copied()
                })
                .filter(|other| {
                    other
                        .api
                        .as_ref()
                        .is_some_and(|other| other.source != api.source)
                });
            for (source, id) in &api.equivalents {
                equivalent_of.insert((*source, id.as_str()), item);
            }
            if let Some(other) = twin
                && cross_pairs.insert(pair_key(other, item))
            {
                findings.push(pair_finding(
                    "E_DUPLICATE_FILE",
                    Severity::Error,
                    other,
                    item,
                    api_ev(other, "project_id"),
                    api_ev(item, "project_id"),
                ));
            }
            if !api.loaders.is_empty()
                && !api_loader_matches(
                    &api.loaders,
                    input.pack.loader,
                    &input.pack.minecraft,
                    connector,
                )
            {
                // Erro também para um mod `forge` num NeoForge 1.20.2+ (ADR-0061): o NeoForge
                // dessas versões não carrega mods do Forge, como a regra do jar confirma.
                findings.push(with_loader_fixes(
                    single(
                        "E_LOADER",
                        Severity::Error,
                        item,
                        Evidence::Api {
                            source: api.source,
                            url: api.url.clone(),
                            field: "loaders".into(),
                        },
                    ),
                    item,
                ));
            }
            // A etiqueta de um mod do loader do pack segue a tolerância dele (ADR-0084): marcado
            // só como 1.21, o mod carrega no NeoForge 1.21.1. A faixa do jar é conferida à parte.
            let tolerated = api.loaders.contains(&input.pack.loader)
                && tolerance
                    .minecraft
                    .iter()
                    .any(|version| api.game_versions.iter().any(|tag| tag == version));
            if !api.game_versions.is_empty()
                && !api.game_versions.contains(&input.pack.minecraft)
                && !tolerated
            {
                let acceptable = input
                    .pack
                    .acceptable_game_versions
                    .iter()
                    .any(|v| api.game_versions.contains(v));
                findings.push(single(
                    "E_MCVERSION",
                    if acceptable {
                        Severity::Warning
                    } else {
                        Severity::Error
                    },
                    item,
                    Evidence::Api {
                        source: api.source,
                        url: api.url.clone(),
                        field: "game_versions".into(),
                    },
                ));
            }
            if api.release != ReleaseChannel::Release {
                findings.push(single(
                    "I_PRERELEASE",
                    Severity::Info,
                    item,
                    api_ev(item, "version_type"),
                ));
            }
            if api.archived {
                findings.push(single(
                    "W_OBSOLETE",
                    Severity::Warning,
                    item,
                    api_ev(item, "status"),
                ));
            }
            if api.download_blocked {
                findings.push(single(
                    "W_DOWNLOAD_BLOCKED",
                    Severity::Warning,
                    item,
                    api_ev(item, "allow_mod_distribution"),
                ));
            }
            if api.client_side == Some(true)
                && api.server_side == Some(false)
                && item.side.on_server()
            {
                findings.push(
                    single(
                        "W_SIDE",
                        Severity::Warning,
                        item,
                        api_ev(item, "server_side"),
                    )
                    .with_fix(SuggestedFix::SetSide {
                        item: item_ref(item),
                        side: SideChoice::Client,
                    }),
                );
            }
            if api.client_side == Some(false)
                && api.server_side == Some(true)
                && item.side.on_client()
            {
                findings.push(
                    single(
                        "W_SIDE",
                        Severity::Warning,
                        item,
                        api_ev(item, "client_side"),
                    )
                    .with_fix(SuggestedFix::SetSide {
                        item: item_ref(item),
                        side: SideChoice::Server,
                    }),
                );
            }
            // Mod Fabric pelas etiquetas da loja, ou sem etiqueta de loader (há arquivos assim na
            // CurseForge).
            let through_connector = !api.loaders.contains(&input.pack.loader)
                && (api.loaders.is_empty() || api.loaders.contains(&Loader::Fabric));
            for relation in &api.relations {
                // Presente pela mesma fonte ou pelo projeto equivalente noutra fonte.
                let present = input.items.iter().find(|other| {
                    other.api.as_ref().is_some_and(|a| {
                        (a.source == api.source && a.project_id == relation.project_id)
                            || a.equivalents.iter().any(|(source, id)| {
                                *source == api.source && *id == relation.project_id
                            })
                    })
                });
                // A loja só conhece a Fabric API original. Num mod Fabric que passa pelo Connector,
                // que a descarta, quem atende é a Forgified.
                let forgified_serves = connector
                    && through_connector
                    && in_projects(api.source, &relation.project_id, FABRIC_API_PROJECTS);
                let missing = if forgified_serves {
                    !forgified && !listed(input, FORGIFIED_PROJECTS)
                } else {
                    present.is_none()
                        && !listed(input, &[(api.source, relation.project_id.as_str())])
                };
                match (relation.kind, present) {
                    (ApiRelationKind::Incompatible, Some(other)) => findings.push(pair_finding(
                        "W_INCOMPATIBLE_API",
                        Severity::Warning,
                        item,
                        other,
                        Evidence::Api {
                            source: api.source,
                            url: api.url.clone(),
                            field: relation.field.clone(),
                        },
                        api_ev(other, "project_id"),
                    )),
                    (ApiRelationKind::Required, _) if missing => {
                        let confirmed = !input
                            .items
                            .iter()
                            .any(|other| may_be_dependency(item, other, api.source));
                        let (severity, title) = if confirmed {
                            (Severity::Error, key("E_MISSING_DEP"))
                        } else {
                            (Severity::Warning, UNCONFIRMED_DEP_TITLE.to_owned())
                        };
                        let finding = Finding::new(
                            code("E_MISSING_DEP"),
                            severity,
                            title,
                            Evidence::Api {
                                source: api.source,
                                url: api.url.clone(),
                                field: relation.field.clone(),
                            },
                        )
                        .with_item(item_ref(item))
                        .with_fix(SuggestedFix::AddDependency {
                            mod_id: if forgified_serves {
                                FORGIFIED_SLUG.to_owned()
                            } else {
                                relation.project_id.clone()
                            },
                            version_range: None,
                        });
                        if confirmed {
                            findings.push(finding);
                        } else {
                            unconfirmed.push((item, api.source, finding));
                        }
                    }
                    _ => {}
                }
            }
        }
        if let (Some(actual), Some(expected)) =
            (item.resource_pack_format, input.pack.resource_pack_format)
            && actual != expected
        {
            findings.push(single(
                "I_PACK_FORMAT",
                Severity::Info,
                item,
                installed_ev(
                    item,
                    format!("pack_format = {actual}; esperado = {expected}"),
                ),
            ));
        }
    }

    if let Some(minimum) = input
        .pack
        .minimum_java_major
        .filter(|v| *v > input.pack.java_major)
    {
        findings.push(
            Finding::new(
                code("E_JAVA"),
                Severity::Error,
                key("E_JAVA"),
                Evidence::PackFile {
                    path: "pack.toml".into(),
                    excerpt: format!(
                        "Minecraft {} / {:?} exige Java {minimum}; escolhido {}",
                        input.pack.minecraft, input.pack.loader, input.pack.java_major
                    ),
                },
            )
            .with_fix(SuggestedFix::ChangeJava {
                major: Some(minimum.into()),
            }),
        );
    }
    let mut seen = Vec::new();
    if input.pass == Pass::Complete {
        for item in &input.items {
            let Some(jar) = &item.jar else { continue };
            let optifine = item.filename.to_ascii_lowercase().starts_with("optifine_");
            if optifine {
                ids.add(
                    "optifine",
                    Owner {
                        item,
                        version: None,
                        top: true,
                    },
                );
            }
            let mods = jar.effective_mods_for_loader(input.pack.loader);
            let fabric_only = !mods.is_empty()
                && mods
                    .iter()
                    .all(|m| runs_through_connector(input.pack.loader, m));
            let wrong_neoforge_descriptor = input.pack.loader == Loader::NeoForge
                && release_cmp(&input.pack.minecraft, "1.20.2")
                    .is_some_and(std::cmp::Ordering::is_ge)
                && mods.iter().any(|m| m.source == DescriptorKind::ModsToml)
                && !jar.descriptors.contains(&DescriptorKind::NeoForgeModsToml);
            let library = jar
                .manifest
                .as_ref()
                .and_then(|m| m.fml_mod_type.as_deref())
                .is_some_and(|t| matches!(t, "LIBRARY" | "GAMELIBRARY" | "LANGPROVIDER"));
            let coremod = jar
                .manifest
                .as_ref()
                .is_some_and(warden_jarmeta::ManifestInfo::is_coremod);
            if (mods.is_empty()
                && !library
                && !coremod
                && !optifine
                && jar.loader_services.is_empty())
                || (fabric_only && !connector)
                || wrong_neoforge_descriptor
            {
                let desc = mods.first().map(|m| m.source.path());
                let evidence = desc.map_or_else(
                    || installed_ev(item, format!("sem descritor para {:?}", input.pack.loader)),
                    |path| {
                        jar_ev(
                            item,
                            path,
                            format!(
                                "loader do pack: {:?}; descritor encontrado: {path}",
                                input.pack.loader
                            ),
                        )
                    },
                );
                findings.push(with_loader_fixes(
                    single("E_LOADER", Severity::Error, item, evidence),
                    item,
                ));
            }
            // O que não carrega não fornece nada nem tem o que conferir: o mod Fabric sem o
            // Connector e, com ele, a Fabric API original.
            let discarded = mods
                .iter()
                .any(|m| original_fabric_api(input.pack.loader, m));
            if !(fabric_only && !connector || discarded) {
                findings.extend(environment_finding(item, &mods));
                let mut local_ids = HashSet::new();
                // O primeiro de `walk` é o próprio jar; um invólucro (Connector, Kotlin for Forge)
                // já devolve ali os mods do embutido.
                for (index, (_, nested, kept)) in walk_kept(input.pack.loader, jar).enumerate() {
                    if !kept {
                        continue;
                    }
                    for meta in nested.effective_mods_for_loader(input.pack.loader) {
                        if runs_through_connector(input.pack.loader, meta) && !connector {
                            continue;
                        }
                        if input.pack.loader == Loader::NeoForge
                            && release_cmp(&input.pack.minecraft, "1.20.2")
                                .is_some_and(std::cmp::Ordering::is_ge)
                            && meta.source == DescriptorKind::ModsToml
                        {
                            continue;
                        }
                        if local_ids.insert(meta.id.as_str()) {
                            seen.push(SeenMod {
                                item,
                                meta,
                                top: index == 0,
                            });
                        }
                    }
                }
            }
            // A versão predominante, para a qual o mod foi compilado. A máxima pode ser só uma
            // classe esquecida no build, que o Java nunca carrega (JEI da 1.12.2).
            if let Some(major) = jar
                .class_version
                .and_then(warden_jarmeta::ClassVersion::java_feature_version)
                && major > input.pack.java_major
            {
                findings.push(
                    single(
                        "E_JAVA",
                        Severity::Error,
                        item,
                        installed_ev(
                            item,
                            format!(
                                "classe Java {major}; Java escolhido {}",
                                input.pack.java_major
                            ),
                        ),
                    )
                    .with_fix(SuggestedFix::ChangeJava {
                        major: Some(major.into()),
                    }),
                );
            }
            if let Some(manifest) = &jar.manifest
                && manifest.is_coremod()
            {
                findings.push(single(
                    "I_LEGACY_COREMOD",
                    Severity::Info,
                    item,
                    Evidence::JarMetadata {
                        item: item_ref(item),
                        file_in_jar: "META-INF/MANIFEST.MF".into(),
                        excerpt: format!(
                            "FMLCorePlugin={:?}; TweakClass={:?}",
                            manifest.fml_core_plugin, manifest.tweak_class
                        ),
                    },
                ));
            }
            if let Some(language) = &jar.language_loader
                && let Some(version) = input.pack.language_loader_versions.get(&language.name)
            {
                let flavor = match input.pack.loader {
                    Loader::Forge => MavenFlavor::for_forge(&input.pack.loader_version),
                    Loader::NeoForge => MavenFlavor::for_neoforge(&input.pack.loader_version),
                    _ => MavenFlavor::default(),
                };
                if matches_range(&language.version, version, flavor) == Some(false) {
                    let descriptor = if jar.descriptors.contains(&DescriptorKind::NeoForgeModsToml)
                    {
                        DescriptorKind::NeoForgeModsToml.path()
                    } else {
                        DescriptorKind::ModsToml.path()
                    };
                    findings.push(single(
                        "E_LOADERVERSION",
                        Severity::Error,
                        item,
                        jar_ev(
                            item,
                            descriptor,
                            format!(
                                "modLoader = {}; loaderVersion = {:?}; instalado = {version}",
                                language.name, language.version
                            ),
                        ),
                    ));
                }
            }
        }
        for m in &seen {
            let owner = Owner {
                item: m.item,
                version: m.meta.version.as_deref(),
                top: m.top,
            };
            for id in std::iter::once(&m.meta.id).chain(&m.meta.provides) {
                ids.add(id, owner);
            }
        }
        // Só os mods de cima: a mesma biblioteca embutida em vários mods é normal, e o loader
        // escolhe uma das cópias.
        let mut declared: HashMap<&str, Vec<&PackItem>> = HashMap::new();
        for m in seen.iter().filter(|m| m.top) {
            declared.entry(&m.meta.id).or_default().push(m.item);
        }
        for (id, owners) in &declared {
            let unique: HashSet<&str> = owners.iter().map(|item| item.path.as_str()).collect();
            if unique.len() > 1 {
                let first = owners[0];
                for other in owners.iter().skip(1).filter(|i| i.path != first.path) {
                    findings.push(pair_finding(
                        "E_DUPLICATE_ID",
                        Severity::Error,
                        first,
                        other,
                        jar_ev(first, "mod id", *id),
                        jar_ev(other, "mod id", *id),
                    ));
                }
            }
        }
        for m in &seen {
            inspect_mod(input, m, &ids, &mut findings);
        }
    }
    for of_item in unconfirmed.chunk_by(|(a, ..), (b, ..)| a.path == b.path) {
        let served = of_item.first().map_or(0, |(item, source, _)| {
            served_by_unidentified(input, item, *source, &seen, &ids)
        });
        if served < of_item.len() {
            findings.extend(of_item.iter().map(|(_, _, finding)| finding.clone()));
        }
    }

    // Na passagem rápida, IDs fornecidos pelo nome do arquivo são apenas pistas; regras curadas
    // exigem IDs do jar para evitar falsos positivos.
    if input.pass == Pass::Complete {
        for category in &catalogs.categories {
            // Todos os donos de cada membro, uma vez cada: um item pode declarar dois membros (o
            // Embeddium também se declara `rubidium`) e não disputa com ele mesmo.
            let present: Vec<_> = category
                .members
                .iter()
                .filter_map(|id| ids.get(id))
                .collect();
            let mut paths = HashSet::new();
            let matched: Vec<_> = present
                .iter()
                .flat_map(|owners| owners.iter().map(|owner| owner.item))
                .filter(|item| paths.insert(item.path.as_str()))
                .collect();
            if present.len() > 1 && matched.len() > 1 {
                let mut finding = pair_finding(
                    "E_EXCLUSIVE",
                    Severity::Error,
                    matched[0],
                    matched[1],
                    Evidence::Curated {
                        rule_id: category.id.clone(),
                        note: category.note.clone(),
                    },
                    jar_ev(matched[1], "mod id", category.members.join(", ")),
                );
                for item in matched.iter().skip(2) {
                    finding = finding.with_item(item_ref(item));
                }
                findings.push(finding);
            }
        }
        for conflict in &catalogs.conflicts {
            let (Some(firsts), Some(seconds)) =
                (ids.get(&conflict.first), ids.get(&conflict.second))
            else {
                continue;
            };
            let in_range = |version: Option<&str>| {
                conflict.second_min_version.as_ref().is_none_or(|min| {
                    version.is_some_and(|version| {
                        warden_jarmeta::version::flexver::compare(version, min).is_ge()
                    })
                })
            };
            // Dois itens diferentes: o Sodium que fornece `indium` não conflita com ele mesmo.
            let pair = seconds
                .iter()
                .filter(|second| in_range(second.version))
                .find_map(|second| {
                    firsts
                        .iter()
                        .find(|first| first.item.path != second.item.path)
                        .map(|first| (first.item, second.item))
                });
            let Some((first, second)) = pair else {
                continue;
            };
            findings.push(pair_finding(
                if conflict.severity == "error" {
                    "E_KNOWN_CONFLICT"
                } else {
                    "W_KNOWN_CONFLICT"
                },
                if conflict.severity == "error" {
                    Severity::Error
                } else {
                    Severity::Warning
                },
                first,
                second,
                Evidence::Curated {
                    rule_id: conflict.id.clone(),
                    note: conflict.note.clone(),
                },
                jar_ev(second, "mod id", &conflict.second),
            ));
        }
        for entry in &catalogs.obsolete {
            if entry
                .loader
                .as_deref()
                .is_some_and(|l| l != loader_name(input.pack.loader))
                || !release_cmp(&input.pack.minecraft, &entry.min_minecraft)
                    .is_some_and(std::cmp::Ordering::is_ge)
            {
                continue;
            }
            if let Some(Owner { item, .. }) = ids.get(&entry.mod_id).and_then(|v| v.first()) {
                let mut finding = single(
                    "W_OBSOLETE",
                    Severity::Warning,
                    item,
                    Evidence::Curated {
                        rule_id: entry.id.clone(),
                        note: entry.note.clone(),
                    },
                );
                if let Some(replacement) = &entry.replacement {
                    finding = finding.with_param("replacement", replacement);
                }
                findings.push(finding);
            }
        }
    }
    merge_repeated_findings(&mut findings);
    Ok(findings)
}

/// Frase do `E_MISSING_DEP` que não dá para confirmar: a dependência pode ser um dos itens que o
/// Warden não ligou à loja.
pub const UNCONFIRMED_DEP_TITLE: &str = "diagnostico.achados.dependenciaNaoConfirmada";

/// Algum item é um destes projetos, mesmo sem os metadados da loja ([`PackItem::projects`]).
fn listed(input: &Input, projects: &[(crate::Source, &str)]) -> bool {
    input
        .items
        .iter()
        .flat_map(|item| &item.projects)
        .any(|(source, id)| in_projects(*source, id, projects))
}

/// Não se sabe que projeto este item é na loja `source`: arquivo do computador, link direto ou
/// item de outra loja que não respondeu.
fn unidentified(item: &PackItem, source: crate::Source) -> bool {
    item.api.is_none() && item.projects.iter().all(|(known, _)| *known != source)
}

/// A pasta do item na raiz do pack (`mods`, `resourcepacks`...).
fn folder(item: &PackItem) -> Option<&str> {
    item.path.split_once('/').map(|(folder, _)| folder)
}

/// `other` pode ser o projeto da loja `source` que `item` exige e que não foi achado no pack: ele
/// não foi identificado e fica numa pasta que serve, a dos mods ou a do próprio `item`.
fn may_be_dependency(item: &PackItem, other: &PackItem, source: crate::Source) -> bool {
    let place = folder(other);
    other.path != item.path
        && unidentified(other, source)
        && (place == Some("mods") || place == folder(item))
}

/// Quantos mods que o jar de `item` exige são atendidos só por itens não identificados na loja
/// `source`: são eles as dependências que a loja declara e que não foram achadas pelo projeto.
/// Zero na passagem rápida, que não lê os jars.
fn served_by_unidentified(
    input: &Input,
    item: &PackItem,
    source: crate::Source,
    seen: &[SeenMod<'_>],
    ids: &Owners<'_>,
) -> usize {
    seen.iter()
        .filter(|m| m.top && m.item.path == item.path)
        .flat_map(|m| m.meta.dependencies.iter().map(move |dep| (m.meta, dep)))
        .filter(|(_, dep)| {
            dep.kind == DependencyKind::Required && side_applies(dep.side, &item.side)
        })
        .filter(|(meta, dep)| {
            let owners = ids.serving(dep, runs_through_connector(input.pack.loader, meta));
            !owners.is_empty() && owners.iter().all(|owner| unidentified(owner.item, source))
        })
        .map(|(_, dep)| dep.id.to_lowercase())
        .collect::<HashSet<_>>()
        .len()
}

/// As correções de um item de outro loader: trocar pela versão certa (só para item de uma fonte,
/// que tem outras versões) e remover.
fn with_loader_fixes(finding: Finding, item: &PackItem) -> Finding {
    let finding = if item.api.is_some() {
        finding.with_fix(SuggestedFix::ReplaceVersion {
            item: item_ref(item),
        })
    } else {
        finding
    };
    finding.with_fix(SuggestedFix::RemoveItem {
        item: item_ref(item),
    })
}

/// O problema que a loja e o jar podem acusar cada um por si: a regra, os itens e, no `W_SIDE`, o
/// lado sugerido. `None`: a regra não se repete, ou cada achado dela é um problema.
///
/// O `E_MISSING_DEP` fica de fora: a loja diz o projeto e o jar, o id do mod, e a passagem rápida
/// só conhece o primeiro. Unidos, quem ignorasse o achado da completa seria barrado na rápida.
fn repeated_problem(finding: &Finding) -> Option<(RuleCode, Vec<ItemRef>, Option<SideChoice>)> {
    let side = match finding.rule().as_str() {
        "E_LOADER" | "E_MCVERSION" | "E_JAVA" => None,
        "W_SIDE" => finding.fixes().iter().find_map(|fix| match fix {
            SuggestedFix::SetSide { side, .. } => Some(*side),
            _ => None,
        }),
        _ => return None,
    };
    Some((finding.rule().clone(), finding.items().to_vec(), side))
}

/// Une os achados do mesmo problema ([`repeated_problem`]) num só: o relatório teria dois cards
/// com o mesmo `finding_id`.
fn merge_repeated_findings(findings: &mut Vec<Finding>) {
    let mut first = HashMap::new();
    let mut merged: Vec<Finding> = Vec::with_capacity(findings.len());
    for finding in findings.drain(..) {
        let Some(problem) = repeated_problem(&finding) else {
            merged.push(finding);
            continue;
        };
        if let Some(&index) = first.get(&problem) {
            let target: &mut Finding = &mut merged[index];
            *target = united(target, &finding);
        } else {
            first.insert(problem, merged.len());
            merged.push(finding);
        }
    }
    *findings = merged;
}

/// O achado mais grave dos dois (o primeiro, no empate) com as evidências e as correções de ambos.
fn united(first: &Finding, second: &Finding) -> Finding {
    let (main, other) = if second.severity() < first.severity() {
        (second, first)
    } else {
        (first, second)
    };
    let mut united = main.clone();
    for evidence in other.evidence() {
        united.push_evidence(evidence.clone());
    }
    for fix in other.fixes() {
        // "Trocar o Java", sem dizer qual, sobra ao lado da correção que diz.
        let redundant = matches!(fix, SuggestedFix::ChangeJava { major: None })
            && united
                .fixes()
                .iter()
                .any(|known| matches!(known, SuggestedFix::ChangeJava { .. }));
        if !redundant {
            united = united.with_fix(fix.clone());
        }
    }
    united
}

/// Mod de um lado só marcado para o outro. Vale o que declaram os mods do próprio jar: um módulo
/// embutido só de cliente (a Fabric API tem vários) não muda o lado do item. Com mais de um mod
/// no jar, todos precisam concordar.
fn environment_finding(item: &PackItem, mods: &[&ModMetadata]) -> Option<Finding> {
    let (main, others) = mods.split_first()?;
    if others.iter().any(|m| m.environment != main.environment) {
        return None;
    }
    let (excerpt, side) = match main.environment {
        Environment::Client if item.side.on_server() => ("environment: client", SideChoice::Client),
        Environment::Server if item.side.on_client() => ("environment: server", SideChoice::Server),
        _ => return None,
    };
    Some(
        single(
            "W_SIDE",
            Severity::Warning,
            item,
            jar_ev(item, main.source.path(), excerpt),
        )
        .with_fix(SuggestedFix::SetSide {
            item: item_ref(item),
            side,
        }),
    )
}

#[allow(clippy::too_many_lines)] // As três faixas e as oito relações usam o mesmo contexto do mod.
fn inspect_mod(input: &Input, m: &SeenMod<'_>, ids: &Owners<'_>, out: &mut Vec<Finding>) {
    let meta = m.meta;
    let flavor = match input.pack.loader {
        Loader::Forge => MavenFlavor::for_forge(&input.pack.loader_version),
        Loader::NeoForge => MavenFlavor::for_neoforge(&input.pack.loader_version),
        _ => MavenFlavor::default(),
    };
    let tolerance = LoaderTolerance::of(
        input.pack.loader,
        &input.pack.minecraft,
        &input.pack.loader_version,
    );
    for (range, version, tolerated, rule) in [
        (
            meta.minecraft.as_ref(),
            for_fabric(
                &input.pack.minecraft,
                input.pack.minecraft_release_target.as_deref(),
            ),
            tolerance.minecraft,
            "E_MCVERSION",
        ),
        (
            // Num mod do Connector, a faixa é do Fabric Loader, que não é o loader do pack.
            meta.loader_version
                .as_ref()
                .filter(|_| !runs_through_connector(input.pack.loader, meta)),
            Some(input.pack.loader_version.clone()),
            tolerance.loader,
            "E_LOADERVERSION",
        ),
        (
            meta.java.as_ref(),
            Some(input.pack.java_major.to_string()),
            Default::default(),
            "E_JAVA",
        ),
    ] {
        if let (Some(range), Some(version)) = (range, version)
            && matches_range(range, &version, flavor) == Some(false)
            && !range.tolerates(tolerated, flavor)
        {
            if rule == "E_MCVERSION"
                && m.item
                    .accepted_minecraft_versions
                    .contains(&input.pack.minecraft)
            {
                continue;
            }
            // O `mcversion` de outra correção da mesma linha (1.12.1 na 1.12.2) é só um aviso: o
            // Forge antigo não confere esse campo.
            let acceptable = rule == "E_MCVERSION"
                && (range.same_minecraft_line(&version)
                    || input
                        .pack
                        .acceptable_game_versions
                        .iter()
                        .filter_map(|v| {
                            for_fabric(v, input.pack.minecraft_release_target.as_deref())
                        })
                        .any(|v| matches_range(range, &v, flavor) == Some(true)));
            let mut finding = single(
                rule,
                if acceptable {
                    Severity::Warning
                } else {
                    Severity::Error
                },
                m.item,
                jar_ev(
                    m.item,
                    meta.source.path(),
                    format!("{}: {:?}; recebido {version}", meta.id, range),
                ),
            );
            if rule == "E_JAVA" {
                finding = finding.with_fix(SuggestedFix::ChangeJava { major: None });
            } else {
                finding = finding.with_fix(SuggestedFix::UpdateItem {
                    item: item_ref(m.item),
                });
            }
            out.push(finding);
        }
    }
    for dep in &meta.dependencies {
        if builtin(&dep.id) || !side_applies(dep.side, &m.item.side) {
            continue;
        }
        let owners = ids.serving(dep, runs_through_connector(input.pack.loader, meta));
        let evidence = jar_ev(
            m.item,
            meta.source.path(),
            format!(
                "{} -> {} ({:?}, {:?})",
                meta.id, dep.id, dep.kind, dep.range
            ),
        );
        match dep.kind {
            DependencyKind::Required if owners.is_empty() => out.push(
                single("E_MISSING_DEP", Severity::Error, m.item, evidence).with_fix(
                    SuggestedFix::AddDependency {
                        // Um mod Fabric passa pelo Connector; e com ele no pack, a original não
                        // atende nem o mod do loader.
                        mod_id: forgified_instead_of(&dep.id)
                            .filter(|_| {
                                runs_through_connector(input.pack.loader, meta)
                                    || has_connector(input)
                            })
                            .map_or_else(|| dep.id.clone(), str::to_owned),
                        version_range: Some(format!("{:?}", dep.range)),
                    },
                ),
            ),
            DependencyKind::Required | DependencyKind::Optional => {
                if let Some((other, version)) = outside_range(&owners, &dep.range, flavor) {
                    out.push(
                        pair_finding(
                            "E_DEP_VERSION",
                            Severity::Error,
                            m.item,
                            other,
                            evidence,
                            jar_ev(other, "version", version),
                        )
                        .with_fix(SuggestedFix::UpdateItem {
                            item: item_ref(other),
                        }),
                    );
                }
            }
            DependencyKind::Breaks | DependencyKind::Incompatible => {
                if let Some(other) = refused(&owners, m.item, &dep.range, flavor) {
                    out.push(
                        pair_finding(
                            "E_BREAKS",
                            Severity::Error,
                            m.item,
                            other,
                            evidence,
                            jar_ev(other, "mod id", &dep.id),
                        )
                        .with_fix(SuggestedFix::RemoveItem {
                            item: item_ref(other),
                        }),
                    );
                }
            }
            DependencyKind::Conflicts | DependencyKind::Discouraged => {
                if let Some(other) = refused(&owners, m.item, &dep.range, flavor) {
                    out.push(pair_finding(
                        "W_CONFLICTS",
                        Severity::Warning,
                        m.item,
                        other,
                        evidence,
                        jar_ev(other, "mod id", &dep.id),
                    ));
                }
            }
            DependencyKind::Recommends if owners.is_empty() => {
                out.push(
                    single("W_CONFLICTS", Severity::Warning, m.item, evidence)
                        .with_param("recommended_mod", &dep.id),
                );
            }
            DependencyKind::Recommends => {
                if let Some((other, version)) = outside_range(&owners, &dep.range, flavor) {
                    out.push(pair_finding(
                        "W_CONFLICTS",
                        Severity::Warning,
                        m.item,
                        other,
                        evidence,
                        jar_ev(other, "version", version),
                    ));
                }
            }
            DependencyKind::Suggests => {}
        }
    }
}

/// O item a atualizar quando nenhum dono da dependência serve, com a versão dele: de preferência
/// o que é a própria biblioteca, e não um mod que a embute. `None` se algum dono está na faixa ou
/// não tem versão que se possa comparar.
fn outside_range<'a>(
    owners: &[Owner<'a>],
    range: &VersionRange,
    flavor: MavenFlavor,
) -> Option<(&'a PackItem, &'a str)> {
    let wrong: Option<Vec<_>> = owners
        .iter()
        .map(|owner| {
            let version = owner.version?;
            (matches_range(range, version, flavor) == Some(false)).then_some((owner, version))
        })
        .collect();
    let wrong = wrong?;
    wrong
        .iter()
        .find(|(owner, _)| owner.top)
        .or_else(|| wrong.first())
        .map(|(owner, version)| (owner.item, *version))
}

/// O item que `item` recusa (`breaks`, `conflicts`), nunca ele mesmo. Se a biblioteca está no pack
/// como item próprio, vale a versão dela; só com cópias embutidas, o loader escolhe uma que sirva,
/// e o problema é todas estarem na faixa recusada.
fn refused<'a>(
    owners: &[Owner<'a>],
    item: &PackItem,
    range: &VersionRange,
    flavor: MavenFlavor,
) -> Option<&'a PackItem> {
    let hit = |owner: &Owner<'a>| {
        matches!(range, VersionRange::Any)
            || owner
                .version
                .is_some_and(|version| matches_range(range, version, flavor) == Some(true))
    };
    let other = |owner: &&Owner<'a>| owner.item.path != item.path;
    let found = if owners.iter().any(|owner| owner.top) {
        owners
            .iter()
            .filter(other)
            .find(|owner| owner.top && hit(owner))
    } else if owners.iter().all(hit) {
        owners.iter().find(other)
    } else {
        None
    };
    found.map(|owner| owner.item)
}

fn matches_range(range: &VersionRange, version: &str, flavor: MavenFlavor) -> Option<bool> {
    range.matches_with(version, flavor).ok()
}

fn side_applies(side: JarSide, installed: &Side) -> bool {
    match side {
        JarSide::Both => true,
        JarSide::Client => installed.on_client(),
        JarSide::Server => installed.on_server(),
    }
}

/// Ids que o mod do Sinytra Connector já declarou: `connectormod` no Forge 1.20.1 e `connector`
/// no NeoForge 1.21.1.
const CONNECTOR_IDS: &[&str] = &["connector", "connectormod", "sinytra_connector"];

/// O projeto do Sinytra Connector em cada loja (`connector` no Modrinth, `sinytra-connector` na
/// CurseForge). O id não muda; o slug pode mudar.
const CONNECTOR_PROJECTS: &[(crate::Source, &str)] = &[
    (crate::Source::Modrinth, "u58R1TMW"),
    (crate::Source::CurseForge, "890127"),
];

/// O pack é Forge ou NeoForge e traz o Sinytra Connector, que carrega os mods Fabric. Antes de
/// baixar os jars, vale o projeto da loja; depois, também o mod que o jar declara (nos jars
/// publicados, o mod do Connector vem embutido).
fn has_connector(input: &Input) -> bool {
    let loader = input.pack.loader;
    if !takes_connector(loader) {
        return false;
    }
    input.items.iter().any(|item| {
        let by_jar = || {
            input.pass == Pass::Complete
                && item.jar.as_ref().is_some_and(|jar| {
                    jar.effective_mods_for_loader(loader)
                        .iter()
                        .any(|meta| CONNECTOR_IDS.contains(&meta.id.as_str()))
                })
        };
        is_project(item, CONNECTOR_PROJECTS) || by_jar()
    })
}

/// Os loaders em que o Sinytra Connector existe.
fn takes_connector(loader: Loader) -> bool {
    matches!(loader, Loader::Forge | Loader::NeoForge)
}

/// Com o Sinytra Connector, o que atende `dependency` quando ela é a Fabric API, que o Connector
/// não carrega: o endereço da Forgified. `None`: a dependência fica como está.
fn forgified_instead_of(dependency: &str) -> Option<&'static str> {
    (connector_key(dependency) == FABRIC_API).then_some(FORGIFIED_SLUG)
}

/// A mesma regra depois de um travamento: o padrão do log traz o id que o jogo disse
/// (`fabric_api`), que levaria à original. Com o Connector no pack, reconhecido pelo projeto na
/// loja (`projects`, os dos itens do pack) ou pelo mod de um jar de `index`, as correções
/// "Adicionar dependência" passam à Forgified.
pub fn redirect_to_forgified<'a, 'f>(
    findings: impl IntoIterator<Item = &'f mut Finding>,
    index: &PackIndex,
    projects: impl IntoIterator<Item = (crate::Source, &'a str)>,
) {
    let Some(loader) = index.loader().filter(|loader| takes_connector(*loader)) else {
        return;
    };
    let by_jar = || {
        index.items().iter().any(|(_, jar)| {
            jar.jars.iter().flat_map(|jar| &jar.mods).any(|module| {
                module.loaders.contains(&loader) && CONNECTOR_IDS.contains(&module.id.as_str())
            })
        })
    };
    let by_store = projects
        .into_iter()
        .any(|(source, project)| in_projects(source, project, CONNECTOR_PROJECTS));
    if !by_store && !by_jar() {
        return;
    }
    for finding in findings {
        finding.redirect_dependencies(forgified_instead_of);
    }
}

/// Se o achado manda adicionar a Fabric API original, que o Connector descarta.
#[must_use]
pub fn asks_for_original_fabric_api(finding: &Finding) -> bool {
    finding.fixes().iter().any(|fix| {
        matches!(fix, SuggestedFix::AddDependency { mod_id, .. }
            if forgified_instead_of(mod_id).is_some())
    })
}

/// O projeto da Fabric API original em cada loja.
const FABRIC_API_PROJECTS: &[(crate::Source, &str)] = &[
    (crate::Source::Modrinth, "P7dR8mSH"),
    (crate::Source::CurseForge, "306612"),
];

/// O projeto da Forgified Fabric API em cada loja.
const FORGIFIED_PROJECTS: &[(crate::Source, &str)] = &[
    (crate::Source::Modrinth, "Aqlf1Shp"),
    (crate::Source::CurseForge, "889079"),
];

/// O endereço da Forgified no Modrinth, por onde "Adicionar dependência" a encontra. O id do mod
/// (`fabric_api`) levaria à original.
const FORGIFIED_SLUG: &str = "forgified-fabric-api";

/// Título do `E_LOADER` da Fabric API original num pack com o Sinytra Connector.
const ORIGINAL_FABRIC_API_TITLE: &str = "diagnostico.achados.fabricApiOriginal";

/// O mesmo, quando a Forgified também está no pack e a original não faz falta.
const LEFTOVER_FABRIC_API_TITLE: &str = "diagnostico.achados.fabricApiOriginalSobrando";

/// O item é um destes projetos na loja de onde veio.
fn is_project(item: &PackItem, projects: &[(crate::Source, &str)]) -> bool {
    item.api
        .as_ref()
        .is_some_and(|api| in_projects(api.source, &api.project_id, projects))
}

/// O projeto `project_id` da loja `source` é um destes.
fn in_projects(
    source: crate::Source,
    project_id: &str,
    projects: &[(crate::Source, &str)],
) -> bool {
    projects.contains(&(source, project_id))
}

/// O pack já tem a Forgified Fabric API, pelo projeto da loja ou por um jar.
fn has_forgified(input: &Input) -> bool {
    let loader = input.pack.loader;
    input.items.iter().any(|item| {
        is_project(item, FORGIFIED_PROJECTS)
            || input.pass == Pass::Complete
                && item.jar.as_ref().is_some_and(|jar| {
                    jar.walk().iter().any(|(_, nested)| {
                        nested.mods_for_loader(loader).iter().any(|meta| {
                            normalize_id(&meta.id) == FABRIC_API
                                && !original_fabric_api(loader, meta)
                        })
                    })
                })
    })
}

/// A Fabric API original num pack com o Sinytra Connector, que nunca a carrega: reconhecida pelo
/// projeto da loja e, depois de baixar os jars, pelo mod do próprio jar. O mod Fabric que a traz
/// embutida carrega normalmente. É erro só sem a Forgified: com ela (`forgified`), os mods Fabric
/// estão atendidos e a original é um arquivo sem efeito.
fn original_fabric_api_finding(input: &Input, item: &PackItem, forgified: bool) -> Option<Finding> {
    let loader = input.pack.loader;
    let by_store = is_project(item, FABRIC_API_PROJECTS).then(|| api_ev(item, "project_id"));
    let by_jar = item
        .jar
        .as_ref()
        .filter(|_| input.pass == Pass::Complete)
        .and_then(|jar| {
            jar.mods_for_loader(loader)
                .into_iter()
                .find(|meta| original_fabric_api(loader, meta))
        })
        .map(|meta| jar_ev(item, meta.source.path(), format!("id = {}", meta.id)));
    let mut evidence = by_store.into_iter().chain(by_jar);
    let (severity, title) = if forgified {
        (Severity::Warning, LEFTOVER_FABRIC_API_TITLE)
    } else {
        (Severity::Error, ORIGINAL_FABRIC_API_TITLE)
    };
    let mut finding =
        Finding::new(code("E_LOADER"), severity, title, evidence.next()?).with_item(item_ref(item));
    for more in evidence {
        finding = finding.with_evidence(more);
    }
    if !forgified {
        finding = finding.with_fix(SuggestedFix::AddDependency {
            mod_id: FORGIFIED_SLUG.to_owned(),
            version_range: None,
        });
    }
    Some(finding.with_fix(SuggestedFix::RemoveItem {
        item: item_ref(item),
    }))
}

/// `connector`: o pack traz o Sinytra Connector, que carrega os mods Fabric ([`has_connector`]).
fn api_loader_matches(
    loaders: &[Loader],
    loader: Loader,
    minecraft: &str,
    connector: bool,
) -> bool {
    loaders.contains(&loader)
        || connector && loaders.contains(&Loader::Fabric)
        || loader == Loader::NeoForge
            && loaders.contains(&Loader::Forge)
            && release_cmp(minecraft, "1.20.2").is_some_and(std::cmp::Ordering::is_lt)
}

fn loader_name(loader: Loader) -> &'static str {
    match loader {
        Loader::Fabric => "fabric",
        Loader::Quilt => "quilt",
        Loader::Forge => "forge",
        Loader::NeoForge => "neoforge",
    }
}

/// Nome da fonte na chave dos projetos já vistos.
fn source_key(source: crate::Source) -> &'static str {
    match source {
        crate::Source::Modrinth => "modrinth",
        crate::Source::CurseForge => "curseforge",
    }
}

/// O par de itens em ordem estável, para acusar a mesma duplicata uma vez só.
fn pair_key<'a>(a: &'a PackItem, b: &'a PackItem) -> (&'a str, &'a str) {
    if a.path <= b.path {
        (&a.path, &b.path)
    } else {
        (&b.path, &a.path)
    }
}

fn item_ref(item: &PackItem) -> ItemRef {
    ItemRef::Metafile {
        path: item.path.clone(),
    }
}
#[allow(clippy::expect_used)] // Os códigos são literais deste módulo, conferidos pelos testes.
fn code(text: &str) -> RuleCode {
    RuleCode::parse(text).expect("código fixo de regra")
}
fn key(text: &str) -> String {
    format!("diagnostics.pretest.{}", text.to_ascii_lowercase())
}
fn single(rule: &str, severity: Severity, item: &PackItem, evidence: Evidence) -> Finding {
    Finding::new(code(rule), severity, key(rule), evidence).with_item(item_ref(item))
}
fn pair_finding(
    rule: &str,
    severity: Severity,
    first: &PackItem,
    second: &PackItem,
    evidence: Evidence,
    other: Evidence,
) -> Finding {
    single(rule, severity, first, evidence)
        .with_item(item_ref(second))
        .with_evidence(other)
}
fn installed_ev(item: &PackItem, excerpt: impl Into<String>) -> Evidence {
    let path = item.path.rsplit_once('/').map_or_else(
        || item.filename.clone(),
        |(folder, _)| format!("{folder}/{}", item.filename),
    );
    Evidence::PackFile {
        path,
        excerpt: excerpt.into(),
    }
}
#[allow(clippy::expect_used)] // Chamada apenas no ramo que confirmou os metadados de API.
fn api_ev(item: &PackItem, field: &str) -> Evidence {
    let api = item.api.as_ref().expect("chamada só para item com API");
    Evidence::Api {
        source: api.source,
        url: api.url.clone(),
        field: field.into(),
    }
}
fn jar_ev(item: &PackItem, file: &str, excerpt: impl Into<String>) -> Evidence {
    let excerpt = excerpt.into();
    let file = if matches!(file, "mod id" | "version") {
        let Some(meta) = item.jar.as_ref().and_then(|jar| jar.mods.first()) else {
            return installed_ev(item, excerpt);
        };
        meta.source.path()
    } else {
        file
    };
    Evidence::JarMetadata {
        item: item_ref(item),
        file_in_jar: file.into(),
        excerpt,
    }
}
