//! Redação do log de um jogador (SPEC T30, CA-T30-04; ADR-0043 e ADR-0310).
//!
//! Soma à redação do diagnóstico ([`crate::Redactor`]) o que só o log de outra pessoa tem: o
//! nome do jogador nas listas de jogadores, no chat e nas entidades, e o nome da pasta da
//! instância. Nenhuma regra da D-02 muda: os nomes achados aqui entram no mesmo redator, e cada
//! trecho extra se junta aos dela sobre o texto original.
//!
//! Primeiro os nomes são aprendidos em **todos** os arquivos do travamento ([`redactor`]); só
//! depois cada um é redigido ([`redact`]), porque o crash report costuma repetir o nome que só o
//! `latest.log` apresenta.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::modlist;
use crate::postcrash::{strip_codes, text_fixed_regex as fixed_regex};
use crate::redact::{SearchFailed, batches, percent_decoded};
use crate::{ExtraRule, Placeholder, RedactionProfile, Redactor};

/// O maior arquivo aceito, o mesmo limite do download (SPEC T30). Vale também para o texto colado
/// e para o arquivo escolhido.
pub const MAX_INPUT: usize = 10 * 1024 * 1024;

/// Quantos nomes diferentes um travamento pode trazer. O log de um servidor cheio tem centenas.
const MAX_NAMES: usize = 20_000;

/// De quantos jeitos a pasta das instâncias pode estar escrita (`instances/`, `Instances\\`): cada
/// um é uma regra.
const MAX_DIRS: usize = 64;

/// O log não pode ser redigido, e por isso não pode ser mostrado, guardado nem enviado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PlayerRedactError {
    /// O texto passa de [`MAX_INPUT`].
    #[error("o log tem {bytes} bytes; o limite é {MAX_INPUT}")]
    TooLarge {
        /// O tamanho do texto.
        bytes: usize,
    },
    /// O log traz nomes demais para procurar um por um.
    #[error("o log traz mais de {MAX_NAMES} nomes diferentes")]
    TooManyNames,
    /// A busca dos nomes não compilou: a cópia sairia com eles.
    #[error("não foi possível procurar os nomes a esconder")]
    Search,
}

impl From<SearchFailed> for PlayerRedactError {
    fn from(_: SearchFailed) -> Self {
        Self::Search
    }
}

/// O marcador do nome da pasta da instância.
pub const INSTANCE_PLACEHOLDER: &str = "<instância>";

/// Frases em que o jogo escreve o nome de um jogador, além das que a D-02 já lê. O nome é o
/// grupo que participou. Antes dele pode vir o cargo entre colchetes (`[VIP] Nome`) e o ponto dos
/// jogadores do Bedrock (`.Nome`).
static PLAYER_PHRASES: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"(?m)(?:",
        // Entre aspas, a D-02 aprende o nome com a aspa junto.
        r#"(?:Setting user:[ \t]*|--username[,= \t]+)["'](?P<a>[A-Za-z0-9_]{1,16})["']"#,
        r"|\]:?[ ]?\.?(?P<b>[A-Za-z0-9_]{3,16}) (?:joined the game|left the game|lost connection: |has made the advancement \[|has completed the challenge \[|has reached the goal \[)",
        r"|\]:? <(?:\[[^\[\]\r\n]{1,64}\][ ]?)*\.?(?P<c>[A-Za-z0-9_]{3,16})(?:[ ]?\[[^\[\]\r\n]{1,64}\])*> \S",
        r"|\bGameProfile\S*\[id=[^,\]\r\n]*,[ ]?name=(?P<d>[A-Za-z0-9_]{1,16})[,\]]",
        r")",
    ))
});

/// O chat dos plugins de servidor: `[CHAT] [VIP] Nome: oi`. Um mod também escreve assim
/// (`[CHAT] [Mapa] Press: J`), por isso o nome some só dali, e não do log inteiro.
static RANKED_CHAT: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"\[CHAT\] (?:\[[^\[\]\r\n]{1,64}\][ ]?)+\.?",
        r"(?P<name>[A-Za-z0-9_]{3,16})[ ]?[:»>›] ?\S",
    ))
});

/// Um jogador como entidade: `ServerPlayer['Nome'/12, l='…']`, `EntityPlayerMP['Nome'/12`… No
/// Fabric, a classe aparece com o nome intermediário.
static PLAYER_ENTITY: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(
        r#"\b(?P<class>\w*Player(?:Entity|MP|SP)?|class_(?:742|745|746|1657|3222))\[['"](?P<name>[A-Za-z0-9_]{1,16})['"]/"#,
    )
});

/// O jogador nos detalhes do crash report, que pode vir sem a lista "All players".
static CRASHED_PLAYER: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"(?m)Entity Type:[ \t]*(?P<class>minecraft:player\b[^\r\n]*",
        r"|[^\r\n]*(?:Player(?:Entity|MP|SP)?|class_(?:742|745|746|1657|3222))\)[^\r\n]*)\r?\n",
        r"(?:[^\r\n]*\r?\n)?[ \t]*Entity Name:[ \t]*\.?(?P<name>[A-Za-z0-9_]{1,16})[ \t]*\r?$",
    ))
});

/// Onde o jogo escreve o UUID da conta, além do que a D-02 já lê. Uma consulta pública leva dele
/// ao nome. O UUID do próprio crash report (grupo `report`) não é de ninguém.
static ACCOUNT_UUID: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"(?i)(?:\bGameProfile\S*\[id=",
        r#"|(?P<report>\bReport )?\bUUID(?:[ \t]*[:=])?[ \t]*["']?"#,
        r"|\b(?:playerdata|stats|advancements|profile)[/\\]+)",
        r"(?P<uuid>[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12})",
    ))
});

/// Onde o Linux monta os discos de cada usuário: `/run/media/<usuário>/Disco` e, no Ubuntu,
/// `/media/<usuário>/Disco`. Sem o `run`, o nome pode ser o do próprio disco, e some só dali.
static RUN_MEDIA: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r#"/run/media/(?P<name>[^/\\\r\n"'*?<>|:]{1,64})/"#));
static MEDIA: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"(?m)(?:^|[^\w/\\.-]|file://)/media/",
        r#"(?P<name>[^/\\\r\n"'*?<>|:]{1,64})/"#,
    ))
});

/// A resposta do `/list`: na mesma linha ou, até o Minecraft 1.12, na linha seguinte.
static PLAYER_LIST: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"(?m)There are [1-9]\d*(?:/\d+| of a max(?: of)? \d+) players online:[ \t]*",
        r"(?:\r?\n[^\r\n]*\]:[ \t]+)?",
        r"(?P<names>\.?[A-Za-z0-9_]{1,16}(?:,[ \t]*\.?[A-Za-z0-9_]{1,16})*)[ \t]*\r?$",
    ))
});

/// As pastas em que os launchers guardam as instâncias (Prism, `MultiMC`, CurseForge,
/// `ATLauncher`, `GDLauncher`, Technic e Modrinth App).
const INSTANCES_DIR: &str = r"\b(?:instances|profiles|modpacks)[/\\]+";

/// Num caminho completo, o que vem depois da pasta das instâncias é o nome.
static INSTANCE_IN_PATH: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(&format!(
        concat!(
            r"(?im)(?:\b[a-z]:[/\\]+|~[/\\]+|\\\\[\w.-]+\\",
            r"|(?:^|[^\w/\\.])[/\\]+(?:home|users|mnt|media|run|var|opt|srv|data|root|volumes|storage)[/\\]+)",
            r#"(?:[^\r\n"|:?]*?[/\\])??(?P<dir>{dir})"#,
            r#"(?:(?P<name>[^/\\\r\n"*?<>|:]{{1,255}})[/\\]|(?P<last>[^/\\\r\n"*?<>|:]{{1,255}}))"#,
        ),
        dir = INSTANCES_DIR,
    ))
});

/// Num caminho relativo, só com uma pasta do jogo logo depois: `flywheel/instances/x.json` é um
/// recurso de um mod.
static INSTANCE_BEFORE_GAME_DIR: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(&format!(
        concat!(
            r#"(?i)(?P<dir>{dir})(?P<name>[^/\\\r\n"*?<>|:]{{1,255}})[/\\]+(?:\.?minecraft|instance"#,
            r"|mods|config|logs|crash-reports|saves|resourcepacks|shaderpacks|libraries|natives",
            r"|versions|kubejs|defaultconfigs|scripts|options\.txt|instance\.cfg",
            r"|minecraftinstance\.json)\b",
        ),
        dir = INSTANCES_DIR,
    ))
});

/// A pasta do jogo nos argumentos: `--gameDir D:\x\Pack`, `--gameDir, D:\x\Pack, --assetsDir`.
static GAME_DIR: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r#"(?m)--gameDir(?:,?[ \t]+|=)(?:"(?P<quoted>[^"\r\n]+)""#,
        r#"|(?P<bare>[^"\r\n]+?)(?:,?[ \t]+--|\]|[ \t]*\r?$))"#,
    ))
});

/// O nome como o launcher o mostra.
static INSTANCE_TITLE: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"(?m)(?:^[ \t]*Instance name:[ \t]*",
        r"|--title[,= \t]+(?:Prism Launcher|MultiMC|PolyMC): )",
        r"(?P<name>[^\r\n]+?)(?:,?[ \t]+--|[ \t]*\r?$)",
    ))
});

/// Palavras que não identificam ninguém e que o log usa o tempo todo. Uma instância chamada
/// `1.20.1`, `Forge 1.20.1` ou `Test` some só do caminho dela: trocada no texto inteiro, levaria
/// junto a versão do Minecraft, o loader e metade das palavras do diagnóstico.
const COMMON_WORDS: [&str; 36] = [
    "client",
    "config",
    "copy",
    "default",
    "fabric",
    "forge",
    "game",
    "install",
    "instance",
    "instancia",
    "instância",
    "java",
    "latest",
    "local",
    "main",
    "mc",
    "minecraft",
    "mod",
    "modded",
    "modpack",
    "mods",
    "my",
    "neoforge",
    "new",
    "optifine",
    "pack",
    "play",
    "quilt",
    "release",
    "render",
    "server",
    "snapshot",
    "test",
    "thread",
    "vanilla",
    "world",
];

/// Pastas que guardam a do jogo sem serem o nome da instância.
const NOT_INSTANCES: [&str; 6] = [
    ".minecraft",
    "minecraft",
    "instance",
    "roaming",
    "application support",
    "home",
];

/// O que o Java escreve no lugar em que o jogo escreve um nome.
const NOT_PLAYERS: [&str; 3] = ["null", "init", "clinit"];

fn is_placeholder(name: &str) -> bool {
    name.is_empty() || name.contains(['<', '*']) || name.starts_with("${")
}

/// Os nomes de jogador que `text` escreve e a D-02 não aprende.
fn players(text: &str) -> BTreeSet<&str> {
    let phrases = PLAYER_PHRASES
        .captures_iter(text)
        .filter_map(|found| {
            ["a", "b", "c", "d"]
                .iter()
                .find_map(|group| found.name(group))
        })
        .map(|name| name.as_str());
    // Os jogadores falsos das máquinas (`DeployerFakePlayer`) têm nome de mod.
    let entities = [&PLAYER_ENTITY, &CRASHED_PLAYER]
        .into_iter()
        .flat_map(|regex| regex.captures_iter(text))
        .filter(|found| !found["class"].contains("Fake"))
        .filter_map(|found| found.name("name").map(|name| name.as_str()));
    let lists = PLAYER_LIST
        .captures_iter(text)
        .filter_map(|found| found.name("names").map(|names| names.as_str()))
        .flat_map(|names| names.split(','))
        .map(|name| name.trim().trim_start_matches('.'));
    phrases.chain(entities).chain(lists).collect()
}

/// A pasta da instância a partir da pasta do jogo (`…/Meu pack/.minecraft` → `Meu pack`).
fn instance_of_game_dir(path: &str) -> Option<&str> {
    path.rsplit(['/', '\\'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .take(2)
        .find(|part| !NOT_INSTANCES.contains(&part.to_lowercase().as_str()))
        .filter(|part| !part.ends_with(':'))
}

/// O nome é feito só de números e de palavras do dia a dia do log.
fn is_common(name: &str) -> bool {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .all(|word| {
            let word = word.to_lowercase();
            word.chars().count() < 3
                || (word.contains(|c: char| c.is_ascii_digit())
                    && word.chars().filter(|c| c.is_alphabetic()).count() < 3)
                || COMMON_WORDS.contains(&word.as_str())
        })
}

fn letters_and_digits(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Os nomes pelos quais o próprio log chama os mods. Uma instância chamada `Create` não pode
/// esconder o mod `create` do diagnóstico.
fn mod_names(text: &str) -> BTreeSet<String> {
    modlist::extract(text)
        .mods
        .iter()
        .flat_map(|listed| [listed.id.as_deref(), listed.name.as_deref()])
        .flatten()
        .map(letters_and_digits)
        .collect()
}

/// Quantos nomes com acento são procurados também nas codificações erradas do console do Windows
/// (cada um é uma regra).
const MAX_ACCENTED: usize = 16;

/// Troca os nomes em qualquer lugar do texto.
fn everywhere(names: &BTreeSet<String>) -> Result<Vec<ExtraRule>, PlayerRedactError> {
    let placeholder = Placeholder::Custom(INSTANCE_PLACEHOLDER.to_owned());
    let accented = names
        .iter()
        .filter(|name| !name.is_ascii())
        .take(MAX_ACCENTED)
        .map(|name| ExtraRule::literal(name, placeholder.clone()));
    let expressions = names.iter().map(|name| {
        let plain_word = name.chars().all(|c| c.is_ascii_alphabetic());
        if plain_word && name.len() < 8 {
            // Uma palavra curta também existe dentro de outras (`Teste` em `testes`).
            format!(r"\b{name}\b")
        } else {
            regex::escape(name).replace(' ', r"(?: |%20|\+)")
        }
    });
    let rules = rules("", expressions.collect(), &placeholder)?;
    Ok(accented.chain(rules).collect())
}

/// Troca os nomes só logo depois da pasta das instâncias (`dir`, com a barra).
fn only_in_path(dir: &str, names: &BTreeSet<&str>) -> Result<Vec<ExtraRule>, PlayerRedactError> {
    let placeholder = Placeholder::Custom(format!("{dir}{INSTANCE_PLACEHOLDER}"));
    let names = names.iter().map(|name| regex::escape(name)).collect();
    rules(&regex::escape(dir), names, &placeholder)
}

fn rules(
    prefix: &str,
    mut names: Vec<String>,
    placeholder: &Placeholder,
) -> Result<Vec<ExtraRule>, PlayerRedactError> {
    // A primeira alternativa que casa vence: `Pack 2` antes de `Pack`.
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    batches(&names)
        .into_iter()
        .map(|names| {
            let expression = format!("(?i){prefix}(?:{})", names.join("|"));
            // Sem o erro da expressão, que cita os nomes.
            ExtraRule::pattern(&expression, placeholder.clone())
                .map_err(|_| PlayerRedactError::Search)
        })
        .collect()
}

/// Numa linha de comando, o caminho acaba no argumento seguinte (`…/Pack, --assetsDir, …`).
fn before_next_argument(name: &str) -> &str {
    let name = name.split_once(" --").map_or(name, |(name, _)| name);
    name.trim().trim_end_matches(',')
}

/// O nome inteiro e, se ele tem um sinal que também acaba uma frase (`Pack, na pasta x/y`), a
/// parte de antes; numa URL, também o nome decodificado.
fn readings(name: &str) -> impl Iterator<Item = String> {
    let cut = name.split(['\'', ',', ';', ')', ']']).next();
    let decoded = percent_decoded(name);
    [Some(name.to_owned()), cut.map(str::to_owned), decoded]
        .into_iter()
        .flatten()
        .map(|name| name.trim().to_owned())
}

/// O texto sem os códigos de cor (`§a`, ANSI), que separariam as letras de um nome. Mantém as
/// linhas.
fn without_codes(text: &str) -> Result<Cow<'_, str>, PlayerRedactError> {
    if text.len() > MAX_INPUT {
        return Err(PlayerRedactError::TooLarge { bytes: text.len() });
    }
    Ok(if text.contains(['§', '\u{1b}']) {
        Cow::Owned(text.split_inclusive('\n').map(strip_codes).collect())
    } else {
        Cow::Borrowed(text)
    })
}

/// Os nomes de instância achados num caminho, por pasta das instâncias (com a barra).
type InPaths<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;

/// Redator que conhece os nomes escritos em `texts`, os arquivos originais do mesmo travamento.
///
/// `profile` leva o que quem chama já sabe (o ambiente e as chaves do cofre). Use o mesmo
/// redator em tudo o que sair desta análise, com [`Redactor::with_known_versions`] quando o texto
/// for para fora do computador.
///
/// # Errors
///
/// Texto grande demais, nomes demais ou uma busca que não compila. Sem o redator, nada do log pode
/// ser mostrado, guardado nem enviado.
pub fn redactor(
    texts: &[&str],
    mut profile: RedactionProfile,
) -> Result<Redactor, PlayerRedactError> {
    let texts: Vec<Cow<'_, str>> = texts
        .iter()
        .map(|text| without_codes(text))
        .collect::<Result<_, _>>()?;
    let mut names = BTreeSet::new();
    let mut in_paths = InPaths::new();
    let mut mods = BTreeSet::new();
    for text in &texts {
        for player in players(text) {
            if !NOT_PLAYERS.contains(&player) {
                profile = profile.with_player(player);
            }
        }
        for found in ACCOUNT_UUID.captures_iter(text) {
            if found.name("report").is_none() {
                profile = profile.with_player_uuid(&found["uuid"]);
            }
        }
        for found in RUN_MEDIA.captures_iter(text) {
            profile = profile.with_username(&found["name"]);
        }
        mods.extend(mod_names(text));
        instances(text, &mut names, &mut in_paths);
    }
    names.retain(|name| {
        !is_placeholder(name) && !is_common(name) && !mods.contains(&letters_and_digits(name))
    });
    // Os sinais da D-02 num arquivo valem também para os outros.
    let learned = texts.iter().fold(Redactor::new(profile), |redactor, text| {
        redactor.learning_from(text)
    });
    let in_path: usize = in_paths.values().map(BTreeSet::len).sum();
    if learned.profile().names() + names.len() + in_path > MAX_NAMES || in_paths.len() > MAX_DIRS {
        return Err(PlayerRedactError::TooManyNames);
    }
    let mut profile = learned
        .profile()
        .clone()
        .with_rule(ExtraRule::only_name(&RANKED_CHAT, Placeholder::Player))
        .with_rule(ExtraRule::only_name(&MEDIA, Placeholder::User));
    for rule in everywhere(&names)? {
        profile = profile.with_rule(rule);
    }
    for (dir, names) in &in_paths {
        for rule in only_in_path(dir, names)? {
            profile = profile.with_rule(rule);
        }
    }
    let redactor = Redactor::new(profile);
    redactor.prepare()?;
    Ok(redactor)
}

/// Os nomes das pastas das instâncias que `text` escreve.
fn instances<'a>(text: &'a str, names: &mut BTreeSet<String>, in_paths: &mut InPaths<'a>) {
    for found in [&INSTANCE_IN_PATH, &INSTANCE_BEFORE_GAME_DIR]
        .into_iter()
        .flat_map(|regex| regex.captures_iter(text))
    {
        let name = found.name("name").or_else(|| found.name("last"));
        if let (Some(dir), Some(name)) = (found.name("dir"), name) {
            let name = before_next_argument(name.as_str());
            if !is_placeholder(name) {
                in_paths.entry(dir.as_str()).or_default().insert(name);
                names.extend(readings(name));
            }
        }
    }
    for found in GAME_DIR.captures_iter(text) {
        let path = found.name("quoted").or_else(|| found.name("bare"));
        if let Some(name) = path.and_then(|path| instance_of_game_dir(path.as_str())) {
            names.extend(readings(name));
        }
    }
    for found in INSTANCE_TITLE.captures_iter(text) {
        names.extend(readings(&found["name"]));
    }
}

/// A cópia sem dados pessoais: a única que o Warden mostra, guarda ou envia. Mantém as linhas (e
/// o número delas), inclusive com CRLF, e sai sem os códigos de cor.
///
/// Cada linha esconde o que o texto inteiro e ela sozinha mandam esconder
/// ([`Redactor::redact_lines`]): no texto inteiro, uma chave sem valor no fim da linha
/// (`token: Bearer`) pode tomar o nome da chave de baixo pelo valor. As versões das listas de mods
/// ficam, mesmo com quatro números, e o hash do `packwiz.json` também.
///
/// # Errors
///
/// Texto grande demais ou uma busca que não compila: nunca devolve um texto com o dado.
pub fn redact(text: &str, redactor: &Redactor) -> Result<String, PlayerRedactError> {
    let text = without_codes(text)?;
    let lines = redactor.try_redact_lines(&text, &|_| true, &modlist::keeps(&text))?;
    let mut output = String::with_capacity(text.len());
    for ((_, line), original) in lines.into_iter().zip(text.split_inclusive('\n')) {
        output.push_str(&line);
        if original.ends_with("\r\n") {
            output.push_str("\r\n");
        } else if original.ends_with('\n') {
            output.push('\n');
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests;
