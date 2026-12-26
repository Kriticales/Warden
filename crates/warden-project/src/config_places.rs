//! Onde está cada config (SPEC T12, seção Configs com três colunas; ADR-0067): o pack, a
//! instância de teste e as configs pessoais, juntos numa lista só, com a diferença entre o teste
//! e o pack por chave.
//!
//! Por que juntar: os mods criam as configs na instância de teste quando o jogo abre, e elas
//! só vão para o pack se alguém trouxer. A seção que lia só a pasta do pack mostrava quase nada
//! (só o que o Warden escreveu ao criar o pack). Agora cada arquivo cai num de três grupos
//! ([`ConfigPlace`]):
//!
//! - **No pack**: está no pack (vai para os jogadores), com ou sem cópia no teste;
//! - **Só no teste**: o jogo criou na instância e nunca foi para o pack;
//! - **Só neste computador**: preferência pessoal (`options.txt`, minimapa…), que nunca vai.
//!
//! Funções:
//!
//! - [`overview`]: a lista, com quantas chaves (ou linhas) o teste tem diferentes do pack;
//! - [`personal_in_pack`]: só as configs pessoais que ainda estão no pack, sem montar a lista;
//! - [`compare_places`]: as diferenças de um arquivo, chave a chave, e os dois textos;
//! - [`bring_bytes`] e [`revert_bytes`]: o conteúdo novo do pack (Trazer para o pack) ou do
//!   teste (Voltar ao do pack), de chaves escolhidas ou do arquivo inteiro. Quem grava é o
//!   comando do app (pela [`crate::transaction::PackTransaction`] no pack);
//! - [`bring_files`]: o mesmo de [`bring_bytes`] para vários arquivos inteiros;
//! - [`paths_in_pack`] e [`keep_in_test`]: "Tirar do pack" (ADR-0172) confere os caminhos e, antes
//!   de o arquivo sair do pack, garante a cópia na instância de teste;
//! - [`check_can_be_personal`] e [`is_pack_only`]: "Marcar como pessoal" só vale onde dá para
//!   desfazer (ADR-0171).
//!
//! O caminho é o mesmo nas duas pastas (o índice do pack na raiz, como o editor já supõe).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Serialize;
use warden_configs::{ConfigDocument, ConfigEdit, ConfigFormat, ConfigValue, SemanticChange};
use warden_core::{atomic_write, resolve_inside};

use crate::configs::{ConfigFile, ConfigOrigin, MAX_EDIT_BYTES, Scope, components, list_files};
use crate::{Error, ProjectErrorCode as Code, Result};

/// Acima disso (linhas × linhas), as linhas diferentes são contadas pela posição.
const MAX_LINE_DIFF_CELLS: usize = 4_000_000;

/// A partir de quantas configs nos dois lados a comparação se divide entre threads.
const PARALLEL_FROM: usize = 64;

/// Grupo de uma config na seção.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ConfigPlace {
    /// Está no pack: vai para os jogadores.
    Pack,
    /// Só na instância de teste: o jogo criou e ninguém trouxe.
    Test,
    /// Preferência pessoal: só neste computador.
    Personal,
}

/// Uma config da lista juntada.
#[allow(clippy::struct_excessive_bools)] // marcas independentes do contrato do IPC
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlacedConfig {
    /// Caminho relativo (o mesmo no pack e na instância).
    pub path: String,
    /// Grupo.
    pub place: ConfigPlace,
    /// Existe no pack.
    pub in_pack: bool,
    /// Existe na instância de teste.
    pub in_test: bool,
    /// Tamanho em bytes (do teste, se existe lá; senão do pack).
    pub size: u32,
    /// Última alteração (do teste, se existe lá; senão do pack), em milissegundos Unix.
    pub modified_at_ms: Option<f64>,
    /// Parece binário (sem edição).
    pub binary: bool,
    /// O teste tem valores diferentes do pack (só com os dois; só formatação não conta).
    pub differs: bool,
    /// Quantas chaves diferem (formatos conhecidos) ou quantas linhas (texto). 0 se igual.
    pub differences: u32,
    /// Se as diferenças são por chave (formato conhecido) ou por linha.
    pub by_key: bool,
    /// O arquivo pode ir para o pack ("Trazer para o pack": fica numa pasta que o pack leva).
    pub bringable: bool,
    /// O arquivo pode sair do pack ("Tirar do pack"): está nele e, fora dele, continua na lista
    /// como "Só no teste", com o caminho de volta.
    pub removable: bool,
    /// Só a lista do pack mostra este arquivo (`servers.dat`, `icon.png`, `openloader/`…): o do
    /// teste não aparece nem se abre no editor. Uma config pessoal assim só volta à vista voltando
    /// ao pack.
    pub pack_only: bool,
}

/// A lista juntada da seção Configs.
#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConfigOverview {
    /// A pasta da instância de teste existe. Não quer dizer que já houve um teste: "Deixar de ser
    /// pessoal" pode criá-la antes (ADR-0171).
    pub test_available: bool,
    /// As configs, em ordem de caminho.
    pub files: Vec<PlacedConfig>,
    /// Alguma das listas passou de [`crate::configs::MAX_LISTED_FILES`] e foi cortada.
    pub truncated: bool,
    /// Configs pessoais que ainda estão no pack (a migração do ADR-0067 pergunta antes de
    /// tirar).
    pub personal_in_pack: Vec<String>,
}

/// Uma chave diferente entre o teste e o pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KeyDifference {
    /// A chave, como o formulário mostra (`client.quality.distance`).
    pub key: String,
    /// Valor no pack (`None`: a chave não existe lá).
    pub pack: Option<String>,
    /// Valor no teste (`None`: a chave não existe lá).
    pub test: Option<String>,
    /// Existe nos dois lados: dá para trazer ou voltar só esta chave.
    pub per_key: bool,
}

/// As diferenças de um arquivo entre o teste e o pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ConfigComparison {
    /// Caminho.
    pub path: String,
    /// Formato conhecido: as diferenças vêm por chave.
    pub by_key: bool,
    /// Chaves diferentes, na ordem do arquivo do pack (e as novas no fim).
    pub keys: Vec<KeyDifference>,
    /// Linhas diferentes (formato desconhecido; 0 nos conhecidos).
    pub lines: u32,
    /// Texto do pack (sem o BOM), se existe e cabe no editor.
    pub pack_text: Option<String>,
    /// Texto do teste (sem o BOM), se existe e cabe no editor.
    pub test_text: Option<String>,
}

/// Uma config que não se conseguiu ler ou gravar. O caminho vai na frase da interface: numa ação
/// com vários arquivos, é o que diz qual falhou.
fn file_failed(path: &str, action: &str, error: &dyn std::fmt::Display) -> Error {
    Error::new(Code::ConfigFileFailed, format!("{action} {path}: {error}"))
        .param("path", path.to_owned())
}

/// Lê `path` (relativo) em `root`. `None` se não existe.
fn read_optional(root: &Path, path: &str) -> Result<Option<Vec<u8>>> {
    match fs::read(root.join(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(file_failed(path, "ler a config", &error)),
    }
}

/// Sem o BOM do UTF-8.
fn without_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

/// Texto que cabe no editor, sem o BOM.
fn text_of(bytes: Option<&[u8]>) -> Option<String> {
    let bytes = bytes?;
    if bytes.len() as u64 > MAX_EDIT_BYTES || bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(without_bom(bytes))
        .ok()
        .map(str::to_owned)
}

/// Valor para mostrar (`true`, `128`, `MEDIUM`, `[a, b]`).
fn shown(value: &ConfigValue) -> String {
    value.as_plain_text().unwrap_or_else(|| value.to_string())
}

/// As mudanças de valor do pack para o teste, num formato conhecido. `None`: formato
/// desconhecido ou um dos lados não se lê.
fn semantic(path: &str, pack: &[u8], test: &[u8]) -> Option<(ConfigFormat, Vec<SemanticChange>)> {
    let format = ConfigFormat::detect(Path::new(path), test)
        .or_else(|| ConfigFormat::detect(Path::new(path), pack))?;
    let diff = warden_configs::compare(format, pack, test).ok()?;
    Some((format, diff.changes))
}

/// Linhas do texto, sem o `\r` do fim.
fn lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// Quantas linhas do teste não estão no pack (maior subsequência comum; pela posição quando os
/// textos são grandes demais para isso). Pelo menos 1 se os textos diferem.
pub(crate) fn changed_lines(pack: &str, test: &str) -> u32 {
    if pack == test {
        return 0;
    }
    let old = lines(pack);
    let new = lines(test);
    let count = if old.len().saturating_mul(new.len()) <= MAX_LINE_DIFF_CELLS {
        let mut row = vec![0_u32; new.len() + 1];
        for line in &old {
            let mut diagonal = 0;
            for (index, other) in new.iter().enumerate() {
                let above = row[index + 1];
                row[index + 1] = if line == other {
                    diagonal + 1
                } else {
                    above.max(row[index])
                };
                diagonal = above;
            }
        }
        let common = row[new.len()] as usize;
        old.len().max(new.len()) - common
    } else {
        let same = old.iter().zip(&new).filter(|(a, b)| a == b).count();
        old.len().max(new.len()) - same
    };
    u32::try_from(count.max(1)).unwrap_or(u32::MAX)
}

/// Quantas diferenças e se são por chave. `(0, _)`: iguais nos valores.
fn differences(path: &str, pack: &[u8], test: &[u8]) -> (u32, bool) {
    if pack == test {
        return (0, true);
    }
    if let Some((_, changes)) = semantic(path, pack, test) {
        return (u32::try_from(changes.len()).unwrap_or(u32::MAX), true);
    }
    match (text_of(Some(pack)), text_of(Some(test))) {
        (Some(pack), Some(test)) => (changed_lines(&pack, &test), false),
        // Binário ou grande demais: diferente, sem contar.
        _ => (1, false),
    }
}

/// Lê os dois lados de uma config da lista e conta as [`differences`]. Um lado que sumiu depois
/// da listagem conta como igual (não há o que comparar). Um lado que não se lê (preso por outro
/// programa, sem permissão) não derruba a lista: conta como diferente, sem contar, e abrir a
/// comparação ([`compare_places`]) mostra o erro.
fn place_differences(pack_root: &Path, game_dir: &Path, path: &str) -> (u32, bool) {
    let sides =
        read_optional(pack_root, path).and_then(|pack| Ok((pack, read_optional(game_dir, path)?)));
    match sides {
        Ok((Some(pack), Some(test))) => differences(path, &pack, &test),
        Ok(_) => (0, true),
        Err(error) => {
            tracing::debug!(%error, path, "config que não se lê: fica como diferente na lista");
            (1, false)
        }
    }
}

/// Compara cada config de `paths` uma vez (`compare`) e devolve os resultados na mesma ordem.
/// Com mais de um leitor (`workers`), cada um pega a próxima config da fila: uma config grande
/// não segura as outras, e só um par por leitor fica na memória.
fn compare_all(
    paths: &[&str],
    workers: usize,
    compare: impl Fn(&str) -> (u32, bool) + Sync,
) -> Vec<(u32, bool)> {
    if workers <= 1 {
        return paths.iter().map(|path| compare(path)).collect();
    }
    let next = AtomicUsize::new(0);
    let mut slots: Vec<Option<(u32, bool)>> = vec![None; paths.len()];
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let position = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = paths.get(position) else {
                            break done;
                        };
                        done.push((position, compare(path)));
                    }
                })
            })
            .collect();
        for handle in handles {
            // Uma comparação não entra em pânico (QUALITY §2); se entrar, as configs daquele
            // leitor ficam como diferentes, sem contar (abaixo), em vez de sumir da lista.
            let done = handle.join().unwrap_or_else(|_| {
                tracing::warn!("uma thread da comparação das configs parou");
                Vec::new()
            });
            for (position, result) in done {
                if let Some(slot) = slots.get_mut(position) {
                    *slot = Some(result);
                }
            }
        }
    });
    slots
        .into_iter()
        .map(|slot| slot.unwrap_or((1, false)))
        .collect()
}

/// Se o arquivo pode trocar de lado: a lista da origem de `scope` o mostra. No pack é uma pasta que
/// ele leva, fora do que o packwiz gerencia; no teste, uma pasta de configs ou as opções do jogo
/// (um `servers.dat` tirado do pack sumiria da tela). Configs de mundo
/// (`saves/<mundo>/serverconfig/`) não: vão para `defaultconfigs/` pelo "O que mudou durante o
/// teste".
fn fits(scope: &Scope, path: &str) -> bool {
    components(path).is_ok_and(|parts| {
        !parts
            .first()
            .is_some_and(|first| first.eq_ignore_ascii_case("saves"))
            && scope.is_listed(&parts)
    })
}

/// A lista juntada: o pack (`pack_root`), a instância (`game_dir`, a pasta do jogo) e as
/// configs pessoais (`personal`).
///
/// Erros: só os da listagem das duas pastas. Um arquivo que não se lê não derruba a lista:
/// aparece como diferente, sem contar.
pub fn overview(
    pack_root: &Path,
    game_dir: &Path,
    personal: &BTreeSet<String>,
) -> Result<ConfigOverview> {
    let pack = list_files(pack_root, ConfigOrigin::Pack)?;
    let test = list_files(game_dir, ConfigOrigin::Instance)?;
    let pack_scope = Scope::new(pack_root, ConfigOrigin::Pack);
    let test_scope = Scope::new(game_dir, ConfigOrigin::Instance);
    let in_pack: BTreeMap<&str, &ConfigFile> = pack
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let in_test: BTreeMap<&str, &ConfigFile> = test
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let paths: BTreeSet<&str> = in_pack.keys().chain(in_test.keys()).copied().collect();

    // O que se lê e compara: está nos dois lados, não é pessoal e não é binário nos dois.
    let compared: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|path| {
            !personal.contains(*path)
                && matches!(
                    (in_pack.get(path), in_test.get(path)),
                    (Some(pack_file), Some(test_file)) if !pack_file.binary || !test_file.binary
                )
        })
        .collect();
    let workers = if compared.len() < PARALLEL_FROM {
        1
    } else {
        std::thread::available_parallelism()
            .map_or(1, std::num::NonZero::get)
            .min(8)
    };
    let results = compare_all(&compared, workers, |path| {
        place_differences(pack_root, game_dir, path)
    });
    let results: BTreeMap<&str, (u32, bool)> = compared.into_iter().zip(results).collect();

    let mut files = Vec::with_capacity(paths.len());
    let mut personal_in_pack = Vec::new();
    for path in paths {
        let pack_file = in_pack.get(path).copied();
        let test_file = in_test.get(path).copied();
        let is_personal = personal.contains(path);
        if is_personal && pack_file.is_some() {
            personal_in_pack.push(path.to_owned());
        }
        let place = if is_personal {
            ConfigPlace::Personal
        } else if pack_file.is_some() {
            ConfigPlace::Pack
        } else {
            ConfigPlace::Test
        };
        let shown_file = test_file.or(pack_file);
        let Some(shown_file) = shown_file else {
            continue;
        };
        let (differences, by_key) = results.get(path).copied().unwrap_or((0, true));
        files.push(PlacedConfig {
            path: path.to_owned(),
            place,
            in_pack: pack_file.is_some(),
            in_test: test_file.is_some(),
            size: shown_file.size,
            modified_at_ms: shown_file.modified_at_ms,
            binary: shown_file.binary,
            differs: differences > 0,
            differences,
            by_key,
            bringable: !is_personal && fits(&pack_scope, path),
            removable: place == ConfigPlace::Pack && fits(&test_scope, path),
            pack_only: pack_file.is_some() && lists_only_in_pack(&pack_scope, &test_scope, path),
        });
    }
    files.sort_by_cached_key(|file| file.path.to_lowercase());
    Ok(ConfigOverview {
        test_available: test.available,
        files,
        truncated: pack.truncated || test.truncated,
        personal_in_pack,
    })
}

/// Quais das configs pessoais (`personal`) ainda estão no pack: o mesmo que
/// [`ConfigOverview::personal_in_pack`], sem listar nem comparar as duas pastas. É o que decide o
/// aviso da migração, a cada abertura do pack.
///
/// As regras são as da lista: o que o pack não leva fica de fora, e uma pasta que não se lê conta
/// como sem o arquivo.
#[must_use]
pub fn personal_in_pack(pack_root: &Path, personal: &BTreeSet<String>) -> Vec<String> {
    let scope = Scope::new(pack_root, ConfigOrigin::Pack);
    personal
        .iter()
        .filter(|path| {
            components(path)
                .is_ok_and(|parts| scope.is_listed(&parts) && is_plain_file(pack_root, &parts))
        })
        .cloned()
        .collect()
}

/// Se há um arquivo comum em `parts`, a partir de `root`, sem passar por link simbólico (nem nas
/// pastas) e com as mesmas maiúsculas. O nome vem da pasta: perguntar pelo caminho seguiria os
/// links das pastas e, no Windows, aceitaria `Options.txt` no lugar de `options.txt`.
fn is_plain_file(root: &Path, parts: &[&str]) -> bool {
    let mut path = root.to_path_buf();
    let mut kind = None;
    for part in parts {
        let Ok(mut entries) = fs::read_dir(&path) else {
            return false;
        };
        kind = entries
            .find_map(|entry| entry.ok().filter(|entry| entry.file_name() == *part))
            .and_then(|entry| entry.file_type().ok());
        if kind.is_none_or(|kind| kind.is_symlink()) {
            return false;
        }
        path.push(part);
    }
    kind.is_some_and(|kind| kind.is_file())
}

/// Confere o caminho pedido pela interface (relativo, sem `..`) e devolve o normalizado.
fn checked(path: &str) -> Result<String> {
    Ok(components(path)?.join("/"))
}

/// As diferenças de `path` entre o teste (`game_dir`) e o pack (`pack_root`).
///
/// Erros: `INVALID_INPUT` (caminho), disco.
pub fn compare_places(pack_root: &Path, game_dir: &Path, path: &str) -> Result<ConfigComparison> {
    let path = checked(path)?;
    let pack = read_optional(pack_root, &path)?;
    let test = read_optional(game_dir, &path)?;
    let mut comparison = ConfigComparison {
        path: path.clone(),
        by_key: false,
        keys: Vec::new(),
        lines: 0,
        pack_text: text_of(pack.as_deref()),
        test_text: text_of(test.as_deref()),
    };
    let (Some(pack), Some(test)) = (pack, test) else {
        return Ok(comparison);
    };
    if let Some((_, changes)) = semantic(&path, &pack, &test) {
        comparison.by_key = true;
        comparison.keys = changes
            .iter()
            .map(|change| match change {
                SemanticChange::Changed {
                    path,
                    before,
                    after,
                } => KeyDifference {
                    key: path.to_string(),
                    pack: Some(shown(before)),
                    test: Some(shown(after)),
                    per_key: true,
                },
                SemanticChange::Removed { path, value } => KeyDifference {
                    key: path.to_string(),
                    pack: Some(shown(value)),
                    test: None,
                    per_key: false,
                },
                SemanticChange::Added { path, value } => KeyDifference {
                    key: path.to_string(),
                    pack: None,
                    test: Some(shown(value)),
                    per_key: false,
                },
            })
            .collect();
    } else if let (Some(a), Some(b)) = (&comparison.pack_text, &comparison.test_text) {
        comparison.lines = changed_lines(a, b);
    }
    Ok(comparison)
}

/// Copia o valor de cada chave de `keys` de `from` para `into` (as duas existem nos dois
/// lados). Só os bytes desses valores mudam em `into`; o resto (comentários, ordem, outras
/// chaves) fica como está.
///
/// Erros: `CONFIG_NOT_EDITABLE` (formato desconhecido, chave que não existe dos dois lados, ou
/// a edição não pôde ser confirmada).
pub fn copy_keys(path: &str, from: &[u8], into: &[u8], keys: &[String]) -> Result<Vec<u8>> {
    let not_editable =
        |detail: String| Error::new(Code::ConfigNotEditable, detail).param("path", path.to_owned());
    let (format, changes) = semantic(path, into, from)
        .ok_or_else(|| not_editable(format!("{path}: formato sem leitura por chave")))?;
    let wanted: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
    let mut edits = Vec::new();
    let mut found = BTreeSet::new();
    for change in &changes {
        if let SemanticChange::Changed { path, after, .. } = change {
            let key = path.to_string();
            if wanted.contains(key.as_str()) {
                found.insert(key);
                edits.push(ConfigEdit::new(path.clone(), after.clone()));
            }
        }
    }
    if let Some(missing) = wanted.iter().find(|key| !found.contains(**key)) {
        return Err(not_editable(format!(
            "a chave {missing} não é diferente nos dois lados"
        )));
    }
    let document =
        ConfigDocument::parse(format, into).map_err(|error| not_editable(error.to_string()))?;
    let edited = document
        .apply(&edits)
        .map_err(|error| not_editable(error.to_string()))?;
    Ok(edited.into_bytes())
}

/// O conteúdo novo do **pack** para "Trazer para o pack": o arquivo inteiro do teste (sem
/// `keys`) ou só os valores dessas chaves (o resto do arquivo do pack fica igual).
///
/// Erros: `CONFIG_NOT_FOUND` (o teste não tem o arquivo; ou, com `keys`, o pack não tem),
/// `INVALID_INPUT` (caminho que o pack não leva), e os de [`copy_keys`].
pub fn bring_bytes(
    pack_root: &Path,
    game_dir: &Path,
    path: &str,
    keys: Option<&[String]>,
) -> Result<(String, Vec<u8>)> {
    let path = checked(path)?;
    if !fits(&Scope::new(pack_root, ConfigOrigin::Pack), &path) {
        return Err(Error::new(
            Code::InvalidInput,
            format!("{path} não fica numa pasta que o pack leva"),
        )
        .param("field", "path"));
    }
    let test = read_optional(game_dir, &path)?.ok_or_else(|| not_found(&path))?;
    let bytes = match keys {
        None => test,
        Some(keys) => {
            let pack = read_optional(pack_root, &path)?.ok_or_else(|| not_found(&path))?;
            copy_keys(&path, &test, &pack, keys)?
        }
    };
    Ok((path, bytes))
}

/// O conteúdo novo do **teste** para "Voltar ao do pack": o arquivo inteiro do pack (sem
/// `keys`) ou só os valores dessas chaves.
///
/// Erros: `CONFIG_NOT_FOUND` e os de [`copy_keys`].
pub fn revert_bytes(
    pack_root: &Path,
    game_dir: &Path,
    path: &str,
    keys: Option<&[String]>,
) -> Result<(String, Vec<u8>)> {
    let path = checked(path)?;
    let pack = read_optional(pack_root, &path)?.ok_or_else(|| not_found(&path))?;
    let bytes = match keys {
        None => pack,
        Some(keys) => {
            let test = read_optional(game_dir, &path)?.ok_or_else(|| not_found(&path))?;
            copy_keys(&path, &pack, &test, keys)?
        }
    };
    Ok((path, bytes))
}

/// O conteúdo novo do **pack** para trazer vários arquivos inteiros do teste: só os que mudam o
/// pack, em ordem de caminho e sem repetição. Um que não dá para trazer falha a lista toda, antes
/// de qualquer gravação.
///
/// Erros: os de [`bring_bytes`], com o caminho em `path`.
pub fn bring_files(
    pack_root: &Path,
    game_dir: &Path,
    paths: &[String],
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut writes = BTreeMap::new();
    for path in paths {
        let (path, bytes) = bring_bytes(pack_root, game_dir, path, None)?;
        if read_optional(pack_root, &path)?.as_deref() != Some(bytes.as_slice()) {
            writes.insert(path, bytes);
        }
    }
    Ok(writes)
}

/// Os caminhos pedidos em "Tirar do pack", normalizados e sem repetição. Só passa o que a seção
/// Configs lista no pack (o `pack.toml`, o índice e os itens de `mods/` nunca saem por aqui) e
/// continuaria mostrando no teste ([`PlacedConfig::removable`]).
///
/// Erros: `INVALID_INPUT` (caminho, ou o arquivo sumiria da lista), `CONFIG_NOT_FOUND` (não é uma
/// config que está no pack).
pub fn paths_in_pack(pack_root: &Path, paths: &[String]) -> Result<Vec<String>> {
    let scope = Scope::new(pack_root, ConfigOrigin::Pack);
    let test_scope = Scope::new(pack_root, ConfigOrigin::Instance);
    let mut found = BTreeSet::new();
    for path in paths {
        let parts = components(path)?;
        let path = parts.join("/");
        if !scope.is_listed(&parts) || !is_plain_file(pack_root, &parts) {
            return Err(not_found(&path));
        }
        if !fits(&test_scope, &path) {
            return Err(Error::new(
                Code::InvalidInput,
                format!("{path} sumiria da lista das configs se saísse do pack"),
            )
            .param("field", "path"));
        }
        found.insert(path);
    }
    Ok(found.into_iter().collect())
}

fn lists_only_in_pack(pack_scope: &Scope, test_scope: &Scope, path: &str) -> bool {
    components(path)
        .is_ok_and(|parts| pack_scope.is_listed(&parts) && !test_scope.is_listed(&parts))
}

/// Se só a lista do pack mostra `path` ([`PlacedConfig::pack_only`]), esteja ele no pack ou não.
#[must_use]
pub fn is_pack_only(pack_root: &Path, path: &str) -> bool {
    lists_only_in_pack(
        &Scope::new(pack_root, ConfigOrigin::Pack),
        &Scope::new(pack_root, ConfigOrigin::Instance),
        path,
    )
}

/// Confere se `path` pode ser marcado como pessoal: depois disso, a lista do teste precisa
/// mostrá-lo, e o que está no pack precisa ter a volta ([`PlacedConfig::removable`]). É a mesma
/// pergunta que a tela faz para oferecer a ação.
///
/// Erros: `INVALID_INPUT` (caminho, ou o arquivo sumiria da lista).
pub fn check_can_be_personal(pack_root: &Path, path: &str) -> Result<()> {
    let parts = components(path)?;
    let test_scope = Scope::new(pack_root, ConfigOrigin::Instance);
    let in_pack = Scope::new(pack_root, ConfigOrigin::Pack).is_listed(&parts)
        && is_plain_file(pack_root, &parts);
    let allowed = if in_pack {
        fits(&test_scope, path)
    } else {
        test_scope.is_listed(&parts)
    };
    if allowed {
        return Ok(());
    }
    Err(Error::new(
        Code::InvalidInput,
        format!("{path} não teria como voltar se virasse pessoal"),
    )
    .param("field", "path"))
}

/// Copia do pack para a instância de teste (`game_dir`, criada se faltar) os arquivos de `paths`
/// que ela não tem. O que ela já tem fica como está. Se um falhar, os já copiados ficam: são
/// iguais aos do pack, como a próxima cópia do pack os poria.
///
/// Erros: `CONFIG_NOT_FOUND` (sumiu do pack), `CONFIG_FILE_FAILED` (disco), `INVALID_INPUT`
/// (um atalho leva para fora da instância).
pub fn keep_in_test(pack_root: &Path, game_dir: &Path, paths: &[String]) -> Result<()> {
    for path in paths {
        let target = resolve_inside(game_dir, path)
            .map_err(|error| Error::new(Code::InvalidInput, error.to_string()))?;
        if read_optional(game_dir, path)?.is_some() {
            continue;
        }
        let bytes = read_optional(pack_root, path)?.ok_or_else(|| not_found(path))?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| file_failed(path, "criar a pasta de", &error))?;
        }
        atomic_write(&target, &bytes).map_err(|error| file_failed(path, "gravar", &error))?;
    }
    Ok(())
}

fn not_found(path: &str) -> Error {
    Error::new(Code::ConfigNotFound, format!("{path} não existe")).param("path", path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, relative: &str, text: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    const DH_PACK: &str = "[client.quality]\n\t#Distância\n\tlodDistance = 256\n\tvertical = \"MEDIUM\"\n[client.ssao]\n\tenableSsao = true\n";
    const DH_TEST: &str = "[client.quality]\n\t#Distância\n\tlodDistance = 128\n\tvertical = \"MEDIUM\"\n[client.ssao]\n\tenableSsao = false\n";

    struct Places {
        _dir: tempfile::TempDir,
        pack: std::path::PathBuf,
        game: std::path::PathBuf,
    }

    fn places() -> Places {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("pack");
        let game = dir.path().join("minecraft");
        write(&pack, "config/DistantHorizons.toml", DH_PACK);
        write(
            &pack,
            "config/crash_assistant/config.toml",
            "[general]\nx = 1\n",
        );
        write(&pack, "options.txt", "renderDistance:12\n");
        write(&game, "config/DistantHorizons.toml", DH_TEST);
        write(
            &game,
            "config/crash_assistant/config.toml",
            "[general]\nx = 1\n",
        );
        write(
            &game,
            "config/create-client.toml",
            "[client]\nenableTooltips = true\n",
        );
        write(&game, "options.txt", "renderDistance:16\n");
        write(
            &game,
            "config/jei/jei-client.ini",
            "[a]\nCenterSearch = false\n",
        );
        write(
            &pack,
            "config/jei/jei-client.ini",
            "[a]\nCenterSearch = true\n",
        );
        Places {
            _dir: dir,
            pack,
            game,
        }
    }

    fn personal() -> BTreeSet<String> {
        ["options.txt".to_owned()].into()
    }

    /// O que [`personal_in_pack`] responde, depois de conferir que a lista inteira diz o mesmo.
    fn still_in_pack(p: &Places, personal: &[&str]) -> Vec<String> {
        let personal = personal.iter().map(|path| (*path).to_owned()).collect();
        let found = personal_in_pack(&p.pack, &personal);
        let view = overview(&p.pack, &p.game, &personal).unwrap();
        assert_eq!(found, view.personal_in_pack);
        found
    }

    #[test]
    fn pessoais_no_pack_sem_a_lista_inteira_seguem_as_regras_da_lista() {
        let p = places();
        write(&p.pack, ".packwizignore", "config/fora/\nsolto.txt\n");
        write(&p.pack, "config/fora/minimapa.txt", "a=1\n");
        write(&p.pack, "solto.txt", "a=1\n");
        write(&p.pack, "config/xaerominimap.txt", "a=1\n");
        write(&p.pack, "mods/pessoal.txt", "a=1\n");
        write(&p.pack, "config/pasta.txt/dentro.toml", "a=1\n");
        let found = still_in_pack(
            &p,
            &[
                "options.txt",
                "config/xaerominimap.txt",
                // O pack não leva: ignorados, pasta de itens, uma pasta e o que não existe.
                "config/fora/minimapa.txt",
                "solto.txt",
                "mods/pessoal.txt",
                "config/pasta.txt",
                "config/nada.txt",
                // Só no teste.
                "config/create-client.toml",
                // Outras maiúsculas são outro nome, mesmo onde o disco não diferencia (Windows).
                "Config/DistantHorizons.toml",
                "config/distanthorizons.toml",
                // Fora do pack.
                "../minecraft/options.txt",
            ],
        );
        assert_eq!(found, ["config/xaerominimap.txt", "options.txt"]);

        // Sem a pasta do pack, nada está nela.
        fs::remove_dir_all(&p.pack).unwrap();
        assert!(still_in_pack(&p, &["options.txt"]).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn pessoais_no_pack_nao_seguem_links_no_arquivo_nem_nas_pastas() {
        let p = places();
        fs::remove_file(p.pack.join("options.txt")).unwrap();
        std::os::unix::fs::symlink(p.game.join("options.txt"), p.pack.join("options.txt")).unwrap();
        write(&p.game, "fora/minimapa.txt", "a=1\n");
        std::os::unix::fs::symlink(p.game.join("fora"), p.pack.join("config/link")).unwrap();
        assert!(still_in_pack(&p, &["options.txt", "config/link/minimapa.txt"]).is_empty());
    }

    #[test]
    fn junta_pack_teste_e_pessoais_com_a_diferenca_por_chave() {
        let p = places();
        let view = overview(&p.pack, &p.game, &personal()).unwrap();
        let by_path: BTreeMap<&str, &PlacedConfig> = view
            .files
            .iter()
            .map(|file| (file.path.as_str(), file))
            .collect();
        assert!(view.test_available);

        let dh = by_path["config/DistantHorizons.toml"];
        assert_eq!(dh.place, ConfigPlace::Pack);
        assert!(dh.in_pack && dh.in_test && dh.differs && dh.by_key && dh.removable);
        assert_eq!(dh.differences, 2);

        let ca = by_path["config/crash_assistant/config.toml"];
        assert_eq!((ca.place, ca.differs), (ConfigPlace::Pack, false));

        let create = by_path["config/create-client.toml"];
        assert_eq!(create.place, ConfigPlace::Test);
        assert!(!create.in_pack && create.bringable && !create.removable);

        let options = by_path["options.txt"];
        assert_eq!(options.place, ConfigPlace::Personal);
        assert!(!options.bringable && !options.removable && !options.differs);
        assert_eq!(view.personal_in_pack, ["options.txt"]);

        // .ini não tem leitura por chave: conta as linhas.
        let jei = by_path["config/jei/jei-client.ini"];
        assert!(jei.differs && !jei.by_key);
        assert_eq!(jei.differences, 1);
    }

    /// Impede a leitura de um arquivo, como um programa que o abre em modo exclusivo. Vale
    /// enquanto o arquivo devolvido estiver aberto.
    fn block_reading(path: &Path) -> fs::File {
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            options.share_mode(0);
        }
        let file = options.open(path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        }
        file
    }

    /// proj-busca-registro-5: um arquivo preso por outro programa não derruba a lista.
    #[test]
    #[allow(clippy::print_stderr)] // diz por que foi pulado
    fn config_presa_por_outro_programa_nao_derruba_a_lista() {
        let path = "config/crash_assistant/config.toml";
        for in_pack in [false, true] {
            let p = places();
            let expected = overview(&p.pack, &p.game, &personal()).unwrap();
            let blocked = if in_pack { &p.pack } else { &p.game }.join(path);
            let held = block_reading(&blocked);
            if fs::read(&blocked).is_ok() {
                eprintln!("pulado: este usuário lê qualquer arquivo (root)");
                return;
            }
            let view = overview(&p.pack, &p.game, &personal()).unwrap();
            // O preso aparece como diferente, sem contar; o resto da lista não muda.
            for (file, before) in view.files.iter().zip(&expected.files) {
                if file.path == path {
                    assert!(file.in_pack && file.in_test && file.differs && !file.by_key);
                    assert_eq!(file.differences, 1);
                } else {
                    assert_eq!(file, before);
                }
            }
            assert_eq!(view.files.len(), expected.files.len());
            // Abrir a comparação dele mostra o erro de verdade, com o caminho.
            let error = compare_places(&p.pack, &p.game, path).unwrap_err();
            assert_eq!(error.code, Code::ConfigFileFailed);
            assert_eq!(error.params["path"], path);
            drop(held);
        }
    }

    /// proj-busca-registro-4: as configs se dividem entre as threads, cada uma comparada uma vez
    /// só, e o resultado sai na ordem pedida.
    #[test]
    fn muitas_configs_comparadas_ao_mesmo_tempo_uma_vez_cada() {
        use std::sync::{Condvar, Mutex};
        use std::time::Duration;

        let paths: Vec<String> = (0..200).map(|n| format!("config/c{n:03}.toml")).collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let result_of = |path: &str| (u32::try_from(path.len()).unwrap(), path.contains('7'));
        let seen = Mutex::new(Vec::new());
        let arrived = Condvar::new();
        let results = compare_all(&paths, 4, |path| {
            let mut guard = seen.lock().unwrap();
            guard.push(path.to_owned());
            arrived.notify_all();
            // A primeira só termina quando outra começa: em série, isso nunca acontece.
            let (_guard, waited) = arrived
                .wait_timeout_while(guard, Duration::from_secs(10), |seen| seen.len() < 2)
                .unwrap();
            assert!(!waited.timed_out(), "as configs foram comparadas em série");
            result_of(path)
        });
        let expected: Vec<(u32, bool)> = paths.iter().map(|path| result_of(path)).collect();
        assert_eq!(results, expected);
        let mut seen = seen.into_inner().unwrap();
        seen.sort();
        assert_eq!(seen, paths);
    }

    /// Uma comparação que entra em pânico não some com nenhuma config nem derruba a lista.
    #[test]
    fn comparacao_em_panico_fica_como_diferente_sem_contar() {
        let paths: Vec<String> = (0..100).map(|n| format!("config/c{n:03}.toml")).collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let results = compare_all(&paths, 3, |path| {
            assert!(path != "config/c050.toml", "pânico de propósito");
            (0, true)
        });
        assert_eq!(results.len(), paths.len());
        assert_eq!(results[50], (1, false));
        assert!(
            results
                .iter()
                .all(|result| matches!(result, (0, true) | (1, false)))
        );
    }

    /// A lista de um pack grande (em paralelo) é a mesma de comparar arquivo por arquivo.
    #[test]
    fn lista_grande_igual_a_comparar_uma_por_uma() {
        use std::fmt::Write as _;

        let dir = tempfile::tempdir().unwrap();
        let (pack, game) = (dir.path().join("pack"), dir.path().join("minecraft"));
        let count = PARALLEL_FROM * 2 + 5;
        for n in 0..count {
            // Iguais, com 1 a 4 chaves diferentes, texto (por linha) e binário de um lado só.
            let (mut old, mut new) = (String::new(), String::new());
            for key in 0..4 {
                let _ = writeln!(old, "k{key} = 1");
                let _ = writeln!(new, "k{key} = {}", if key < n % 5 { 2 } else { 1 });
            }
            let name = match n % 7 {
                5 => format!("config/c{n:03}.txt"),
                6 => {
                    new.push('\0');
                    format!("config/c{n:03}.dat")
                }
                _ => format!("config/c{n:03}.toml"),
            };
            write(&pack, &name, &old);
            write(&game, &name, &new);
        }
        let view = overview(&pack, &game, &BTreeSet::new()).unwrap();
        assert_eq!(view.files.len(), count);
        let paths: Vec<&str> = view.files.iter().map(|file| file.path.as_str()).collect();
        assert!(paths.is_sorted());
        for file in &view.files {
            assert_eq!(
                (file.differences, file.by_key),
                place_differences(&pack, &game, &file.path),
                "{}",
                file.path
            );
            assert_eq!(file.differs, file.differences > 0);
        }
        // As três formas de contar apareceram.
        for expected in [(0, true), (4, true), (4, false), (1, false)] {
            assert!(
                view.files
                    .iter()
                    .any(|file| (file.differences, file.by_key) == expected),
                "{expected:?}"
            );
        }
    }

    #[test]
    fn sem_instancia_so_o_pack() {
        let p = places();
        fs::remove_dir_all(&p.game).unwrap();
        let view = overview(&p.pack, &p.game, &BTreeSet::new()).unwrap();
        assert!(!view.test_available);
        assert!(
            view.files
                .iter()
                .all(|file| file.place == ConfigPlace::Pack)
        );
    }

    #[test]
    fn compara_por_chave_com_os_dois_textos() {
        let p = places();
        let comparison = compare_places(&p.pack, &p.game, "config/DistantHorizons.toml").unwrap();
        assert!(comparison.by_key);
        assert_eq!(
            comparison.keys,
            [
                KeyDifference {
                    key: "client.quality.lodDistance".into(),
                    pack: Some("256".into()),
                    test: Some("128".into()),
                    per_key: true,
                },
                KeyDifference {
                    key: "client.ssao.enableSsao".into(),
                    pack: Some("true".into()),
                    test: Some("false".into()),
                    per_key: true,
                },
            ]
        );
        assert_eq!(comparison.pack_text.as_deref(), Some(DH_PACK));
        assert_eq!(comparison.test_text.as_deref(), Some(DH_TEST));
        assert!(compare_places(&p.pack, &p.game, "../fora").is_err());
    }

    #[test]
    fn trazer_uma_chave_muda_so_o_valor_dela_no_pack() {
        let p = places();
        let keys = ["client.quality.lodDistance".to_owned()];
        let (path, bytes) =
            bring_bytes(&p.pack, &p.game, "config/DistantHorizons.toml", Some(&keys)).unwrap();
        assert_eq!(path, "config/DistantHorizons.toml");
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            DH_PACK.replace("lodDistance = 256", "lodDistance = 128")
        );
        // Chave igual nos dois lados: recusada, nada a trazer.
        let same = ["client.quality.vertical".to_owned()];
        assert!(bring_bytes(&p.pack, &p.game, "config/DistantHorizons.toml", Some(&same)).is_err());
    }

    #[test]
    fn trazer_o_arquivo_todo_e_voltar_ao_do_pack() {
        let p = places();
        let (_, bytes) = bring_bytes(&p.pack, &p.game, "config/create-client.toml", None).unwrap();
        assert_eq!(bytes, b"[client]\nenableTooltips = true\n");
        let keys = ["client.ssao.enableSsao".to_owned()];
        let (_, bytes) =
            revert_bytes(&p.pack, &p.game, "config/DistantHorizons.toml", Some(&keys)).unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            DH_TEST.replace("enableSsao = false", "enableSsao = true")
        );
        let (_, bytes) = revert_bytes(&p.pack, &p.game, "config/jei/jei-client.ini", None).unwrap();
        assert_eq!(bytes, b"[a]\nCenterSearch = true\n");
        // O teste não tem o arquivo: nada a trazer.
        assert_eq!(
            bring_bytes(&p.pack, &p.game, "config/nao-existe.toml", None)
                .unwrap_err()
                .code,
            Code::ConfigNotFound
        );
        // Mundo (saves/) não vai para o pack por aqui.
        write(&p.game, "saves/M/serverconfig/a.toml", "a = 1\n");
        assert_eq!(
            bring_bytes(&p.pack, &p.game, "saves/M/serverconfig/a.toml", None)
                .unwrap_err()
                .code,
            Code::InvalidInput
        );
    }

    fn owned(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|path| (*path).to_owned()).collect()
    }

    #[test]
    fn trazer_varios_devolve_so_o_que_muda_e_para_no_que_falha() {
        let p = places();
        let writes = bring_files(
            &p.pack,
            &p.game,
            &owned(&[
                "config/jei/jei-client.ini",
                "config/create-client.toml",
                "config\\create-client.toml",
                // Igual nos dois lados: nada a gravar.
                "config/crash_assistant/config.toml",
            ]),
        )
        .unwrap();
        assert_eq!(
            writes.keys().collect::<Vec<_>>(),
            ["config/create-client.toml", "config/jei/jei-client.ini"]
        );
        assert_eq!(
            writes["config/jei/jei-client.ini"],
            b"[a]\nCenterSearch = false\n"
        );
        let error = bring_files(
            &p.pack,
            &p.game,
            &owned(&["config/create-client.toml", "config/nada.toml"]),
        )
        .unwrap_err();
        assert_eq!(error.code, Code::ConfigNotFound);
        assert_eq!(error.params["path"], "config/nada.toml");
    }

    #[test]
    fn so_uma_config_que_esta_no_pack_pode_sair_dele() {
        let p = places();
        write(&p.pack, "pack.toml", "name = \"Vale\"\n");
        write(&p.pack, "mods/a.pw.toml", "name = \"A\"\n");
        write(&p.pack, "servers.dat", "\0");
        write(&p.pack, "openloader/data/a.json", "{}");
        write(&p.pack, "saves/Mundo/serverconfig/a.toml", "a = 1\n");
        assert_eq!(
            paths_in_pack(
                &p.pack,
                &owned(&[
                    "options.txt",
                    "config\\jei/jei-client.ini",
                    "config/jei/jei-client.ini",
                ]),
            )
            .unwrap(),
            ["config/jei/jei-client.ini", "options.txt"]
        );
        // A lista diz o mesmo que o comando aceita.
        let view = overview(&p.pack, &p.game, &BTreeSet::new()).unwrap();
        let removable: Vec<&str> = view
            .files
            .iter()
            .filter(|file| file.removable)
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(
            removable,
            [
                "config/crash_assistant/config.toml",
                "config/DistantHorizons.toml",
                "config/jei/jei-client.ini",
                "options.txt",
            ]
        );
        assert!(view.files.iter().any(|file| file.path == "servers.dat"));
        for (path, code) in [
            ("config/create-client.toml", Code::ConfigNotFound),
            ("config", Code::ConfigNotFound),
            ("pack.toml", Code::ConfigNotFound),
            ("mods/a.pw.toml", Code::ConfigNotFound),
            // Estão no pack e na lista, mas o app não os mostraria no teste.
            ("servers.dat", Code::InvalidInput),
            ("openloader/data/a.json", Code::InvalidInput),
            ("saves/Mundo/serverconfig/a.toml", Code::InvalidInput),
            ("../minecraft/options.txt", Code::InvalidInput),
        ] {
            let error = paths_in_pack(&p.pack, &owned(&["options.txt", path])).unwrap_err();
            assert_eq!(error.code, code, "{path}");
        }
    }

    #[test]
    fn a_copia_do_teste_so_e_criada_onde_falta() {
        let p = places();
        write(&p.pack, "config/novo/a.toml", "a = 1\n");
        let paths = owned(&["config/jei/jei-client.ini", "config/novo/a.toml"]);
        keep_in_test(&p.pack, &p.game, &paths).unwrap();
        let read = |path: &str| fs::read_to_string(p.game.join(path)).unwrap();
        assert_eq!(read("config/novo/a.toml"), "a = 1\n");
        assert_eq!(
            read("config/jei/jei-client.ini"),
            "[a]\nCenterSearch = false\n"
        );

        // Um arquivo no lugar da pasta: o erro diz qual config falhou.
        write(&p.pack, "config/outra/b.toml", "b = 1\n");
        write(&p.game, "config/outra", "");
        let error = keep_in_test(&p.pack, &p.game, &owned(&["config/outra/b.toml"])).unwrap_err();
        assert_eq!(error.code, Code::ConfigFileFailed);
        assert_eq!(error.params["path"], "config/outra/b.toml");
    }

    #[test]
    fn linhas_diferentes() {
        assert_eq!(changed_lines("a\nb\nc", "a\nb\nc"), 0);
        assert_eq!(changed_lines("a\nb\nc", "a\nx\nc"), 1);
        assert_eq!(changed_lines("a\nb", "a\nb\nc\nd"), 2);
        assert_eq!(changed_lines("a\r\nb", "a\nb\n"), 1);
    }

    /// configs-4 (CA-T12-11): a lista do pack mantém as linhas e os comentários.
    #[test]
    fn trazer_uma_lista_muda_so_as_linhas_dos_itens() {
        let pack = "l = [\n  \"a\", # do a\n  \"b\"\n]\nx = 1\n";
        let test = "l = [\"a\", \"b\", \"c\"]\nx = 2\n";
        let keys = ["l".to_owned()];
        let path = "config/a.toml";
        let brought = copy_keys(path, test.as_bytes(), pack.as_bytes(), &keys).unwrap();
        assert_eq!(
            String::from_utf8(brought.clone()).unwrap(),
            "l = [\n  \"a\", # do a\n  \"b\",\n  \"c\"\n]\nx = 1\n"
        );
        // Voltar a chave devolve os mesmos bytes.
        let back = copy_keys(path, pack.as_bytes(), &brought, &keys).unwrap();
        assert_eq!(String::from_utf8(back).unwrap(), pack);
    }

    /// pa-29: fora do pack, o arquivo precisa continuar na lista, e o que é do pack precisa ter
    /// volta.
    #[test]
    fn pa_29_so_vira_pessoal_o_que_continua_na_lista_e_tem_volta() {
        let p = places();
        write(&p.pack, "servers.dat", "x");
        write(&p.pack, "openloader/data/a.json", "{}");
        write(&p.pack, "saves/Mundo/serverconfig/a.toml", "a = 1\n");
        write(&p.pack, ".packwizignore", "config/fora.toml\n");
        write(&p.pack, "config/fora.toml", "a = 1\n");
        write(&p.game, "servers.dat", "x");
        write(&p.game, "saves/Outro/serverconfig/b.toml", "b = 1\n");

        let view = overview(&p.pack, &p.game, &BTreeSet::new()).unwrap();
        for file in &view.files {
            // A mesma pergunta da tela.
            let offered = file.place == ConfigPlace::Test || file.removable;
            let accepted = check_can_be_personal(&p.pack, &file.path);
            assert_eq!(accepted.is_ok(), offered, "{}", file.path);
            let pack_only = ["servers.dat", "openloader/data/a.json"].contains(&&*file.path);
            assert_eq!(file.pack_only, pack_only, "{}", file.path);
            assert_eq!(
                is_pack_only(&p.pack, &file.path),
                pack_only,
                "{}",
                file.path
            );
        }
        // Os dois lados da regra passaram por aqui.
        for (path, ok) in [
            ("config/create-client.toml", true),
            ("saves/Outro/serverconfig/b.toml", true),
            ("saves/Mundo/serverconfig/a.toml", false),
            ("servers.dat", false),
        ] {
            assert!(view.files.iter().any(|file| file.path == path), "{path}");
            assert_eq!(check_can_be_personal(&p.pack, path).is_ok(), ok, "{path}");
        }
        for path in ["pack.toml", "mods/a.pw.toml", "../a.toml"] {
            let error = check_can_be_personal(&p.pack, path).unwrap_err();
            assert_eq!(error.code, Code::InvalidInput, "{path}");
            assert!(!is_pack_only(&p.pack, path), "{path}");
        }
        // Os que o pack ignora: a lista do pack também não os mostra.
        write(&p.pack, ".packwizignore", "servers.dat\n");
        assert!(!is_pack_only(&p.pack, "servers.dat"));
    }
}
