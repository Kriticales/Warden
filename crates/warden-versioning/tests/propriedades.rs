//! Propriedades do histórico com sequências aleatórias de mudanças (QUALITY §4.1):
//!
//! - depois de salvar, não há alterações não salvas e o ponto de segurança da pasta é igual à
//!   árvore salva;
//! - voltar para qualquer versão salva devolve exatamente os arquivos dela, sem tocar nos
//!   ignorados;
//! - as alterações não salvas batem com um modelo simples (o que mudou desde a última versão);
//! - com commits e mudanças no índice feitos por fora, as alterações desde a última versão são as
//!   da comparação direta da libgit2, que lê todos os arquivos.

#![allow(linker_messages)]
// libgit2 no MSVC exporta símbolos; veja o relatório da V-01
// Auxiliares fora de `#[test]`: falhar com pânico reprova o teste que chamou.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;

use common::{TestPack, at, commit_index, commit_outside, identity, raw};
use proptest::prelude::*;
use warden_versioning::{FileChangeKind, RestoreTarget, SaveVersion};

/// Caminhos possíveis: acentos, espaços, pastas fundas e um ignorado pelo `.gitignore`.
const PATHS: [&str; 8] = [
    "config/ação.toml",
    "config/meu mod/opções.json",
    "mods/sodium.pw.toml",
    "mods/local mod.jar",
    "resourcepacks/a/b/c/fundo.zip",
    "kubejs/server_scripts/receitas.js",
    "README.md",
    "logs/latest.log",
];

const IGNORED: &str = "logs/latest.log";

/// Conteúdos possíveis: vazio, LF, CRLF e binário.
const CONTENTS: [&[u8]; 4] = [b"", b"a = 1\n", b"a = 1\r\nb = 2\r\n", &[0, 255, 13, 10, 0]];

#[derive(Debug, Clone)]
enum Step {
    Write(usize, usize),
    Delete(usize),
    Save,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => (0..PATHS.len(), 0..CONTENTS.len()).prop_map(|(p, c)| Step::Write(p, c)),
        2 => (0..PATHS.len()).prop_map(Step::Delete),
        1 => Just(Step::Save),
    ]
}

/// Arquivos do modelo que não são ignorados.
fn tracked(model: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    model
        .iter()
        .filter(|(path, _)| path.as_str() != IGNORED)
        .map(|(path, bytes)| (path.clone(), bytes.clone()))
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    #[test]
    fn salvar_e_voltar_reproduzem_cada_versao(steps in proptest::collection::vec(step(), 1..25)) {
        let (pack, repo) = TestPack::versioned();
        let mut model: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut last_saved: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut versions: Vec<(String, BTreeMap<String, String>)> = Vec::new();
        let mut minute = 1;

        for step in &steps {
            match step {
                Step::Write(p, c) => {
                    pack.write(PATHS[*p], CONTENTS[*c]);
                    model.insert(PATHS[*p].to_owned(), CONTENTS[*c].to_vec());
                }
                Step::Delete(p) => {
                    if model.remove(PATHS[*p]).is_some() {
                        pack.remove(PATHS[*p]);
                    }
                }
                Step::Save => {
                    if tracked(&model) == last_saved {
                        continue;
                    }
                    let version = format!("0.{}.0", versions.len() + 1);
                    repo.save_version(&SaveVersion {
                        version: &version,
                        tag_message: &version,
                        identity: &identity(),
                        when: at(minute),
                        mark_final: false,
                    })
                    .unwrap();
                    minute += 1;
                    prop_assert!(repo.unsaved_changes().unwrap().is_empty());
                    last_saved = tracked(&model);
                    let mut hashes = pack.hashes();
                    hashes.remove(IGNORED);
                    versions.push((version, hashes));
                }
            }
            // Alterações não salvas = diferença entre o modelo e a última versão salva.
            let expected: Vec<(String, FileChangeKind)> = {
                let now = tracked(&model);
                let mut keys: Vec<&String> = now.keys().chain(last_saved.keys()).collect();
                keys.sort();
                keys.dedup();
                keys.into_iter()
                    .filter_map(|path| match (last_saved.get(path), now.get(path)) {
                        (None, Some(_)) => Some((path.clone(), FileChangeKind::Added)),
                        (Some(_), None) => Some((path.clone(), FileChangeKind::Deleted)),
                        (Some(a), Some(b)) if a != b => Some((path.clone(), FileChangeKind::Modified)),
                        _ => None,
                    })
                    .collect()
            };
            let got: Vec<(String, FileChangeKind)> = repo
                .unsaved_changes()
                .unwrap()
                .into_iter()
                .map(|change| (change.path, change.kind))
                .collect();
            prop_assert_eq!(got, expected);
        }

        let ignored = model.get(IGNORED).cloned();
        for (version, hashes) in versions.iter().rev() {
            repo.restore(&RestoreTarget::Version(version.clone()), &identity(), at(minute))
                .unwrap();
            minute += 1;
            let mut now = pack.hashes();
            now.remove(IGNORED);
            prop_assert_eq!(&now, hashes, "versão {}", version);
            match &ignored {
                Some(bytes) => prop_assert_eq!(&pack.read(IGNORED), bytes),
                None => prop_assert!(!pack.exists(IGNORED)),
            }
        }
    }
}

/// Caminhos para o histórico mexido por fora: um nome que é arquivo ou pasta, nomes vizinhos na
/// ordem do git, uma troca de caixa e os que o `.gitignore` exclui (sempre ou às vezes).
const OUTSIDE_PATHS: [&str; 9] = [
    "config/a",
    "config/a/b.toml",
    "config/a.toml",
    "mods/Mod.pw.toml",
    "mods/mod.pw.toml",
    "mods/[x]!.pw.toml",
    "às vezes/ignorado.txt",
    IGNORED,
    "README.md",
];

#[derive(Debug, Clone)]
enum OutsideStep {
    Write(usize, usize),
    Delete(usize),
    /// O `.gitignore` passa a excluir (ou deixa de excluir) a pasta `às vezes`.
    Ignore(bool),
    /// `git add -A` e `git commit`.
    Commit,
    /// `git add -f <arquivo>` (ou `git rm --cached`, se ele não existe), com ou sem commit.
    Stage(usize, bool),
}

fn outside_step() -> impl Strategy<Value = OutsideStep> {
    let path = 0..OUTSIDE_PATHS.len();
    prop_oneof![
        8 => (path.clone(), 0..CONTENTS.len()).prop_map(|(p, c)| OutsideStep::Write(p, c)),
        4 => path.clone().prop_map(OutsideStep::Delete),
        1 => any::<bool>().prop_map(OutsideStep::Ignore),
        3 => Just(OutsideStep::Commit),
        2 => (path, any::<bool>()).prop_map(|(p, commit)| OutsideStep::Stage(p, commit)),
    ]
}

fn apply_outside(pack: &TestPack, git: &git2::Repository, step: &OutsideStep) {
    match step {
        OutsideStep::Write(p, c) => {
            let path = pack.path(OUTSIDE_PATHS[*p]);
            // Uma pasta no lugar do arquivo, ou um arquivo no lugar da pasta, dá lugar a ele.
            if path.is_dir() {
                std::fs::remove_dir_all(&path).unwrap();
            }
            let parent = path.parent().unwrap();
            if parent.is_file() {
                std::fs::remove_file(parent).unwrap();
            }
            pack.write(OUTSIDE_PATHS[*p], CONTENTS[*c]);
        }
        OutsideStep::Delete(p) => {
            if pack.path(OUTSIDE_PATHS[*p]).is_file() {
                pack.remove(OUTSIDE_PATHS[*p]);
            }
        }
        OutsideStep::Ignore(ignore) => {
            let extra = if *ignore { "/às vezes/\n" } else { "" };
            pack.write(".gitignore", format!("/logs/\n{extra}").as_bytes());
        }
        OutsideStep::Commit => {
            commit_outside(git, "por fora");
        }
        OutsideStep::Stage(p, commit) => {
            let path = std::path::Path::new(OUTSIDE_PATHS[*p]);
            let mut index = git.index().unwrap();
            index.read(true).unwrap();
            if pack.path(OUTSIDE_PATHS[*p]).is_file() {
                index.add_path(path).unwrap();
            } else {
                index.remove_path(path).unwrap();
            }
            index.write().unwrap();
            if *commit {
                commit_index(git, &mut index, "só o índice, por fora");
            }
        }
    }
}

/// A comparação direta da árvore da última versão com a pasta, lendo todos os arquivos.
fn direct_changes(pack: &TestPack) -> Vec<(String, FileChangeKind)> {
    let git = raw(pack);
    // Como o Warden: caminhos comparados com a caixa exata, também no Windows.
    let mut index = git2::Index::open(&git.path().join("index")).unwrap();
    git.set_index(&mut index).unwrap();
    let base = git
        .find_reference("refs/tags/v1.0.0")
        .unwrap()
        .peel_to_tree()
        .unwrap();
    let mut options = git2::DiffOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_typechange(true);
    let diff = git
        .diff_tree_to_workdir(Some(&base), Some(&mut options))
        .unwrap();
    let mut changes: Vec<(String, FileChangeKind)> = diff
        .deltas()
        .map(|delta| {
            let kind = match delta.status() {
                git2::Delta::Added | git2::Delta::Untracked => FileChangeKind::Added,
                git2::Delta::Deleted => FileChangeKind::Deleted,
                git2::Delta::Modified | git2::Delta::Typechange => FileChangeKind::Modified,
                other => panic!("{other:?}"),
            };
            let path = delta.new_file().path_bytes().unwrap();
            (String::from_utf8(path.to_vec()).unwrap(), kind)
        })
        .collect();
    changes.sort_by(|a, b| a.0.cmp(&b.0));
    changes
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, ..ProptestConfig::default() })]

    #[test]
    fn mudancas_por_fora_dao_o_mesmo_que_a_comparacao_direta(
        before in proptest::collection::vec(outside_step(), 0..12),
        after in proptest::collection::vec(outside_step(), 1..20),
    ) {
        let (pack, repo) = TestPack::versioned();
        let git = raw(&pack);
        for step in &before {
            apply_outside(&pack, &git, step);
        }
        let base = commit_outside(&git, "a versão");
        git.tag_lightweight("v1.0.0", &git.find_object(base, None).unwrap(), false)
            .unwrap();
        for step in &after {
            apply_outside(&pack, &git, step);
            let got: Vec<(String, FileChangeKind)> = repo
                .files_changed_since_last_version()
                .unwrap()
                .into_iter()
                .map(|change| (change.path, change.kind))
                .collect();
            prop_assert_eq!(got, direct_changes(&pack), "depois de {:?}", step);
        }
    }
}
