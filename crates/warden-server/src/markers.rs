//! O que o Warden lê na saída do servidor (ARCHITECTURE §7.4 e §7.6):
//!
//! - **pronto:** `Done (12.345s)! For help, type "help"` (de 1.7.10 à mais nova; as antigas
//!   acrescentam ` or "?"`);
//! - **um jogador entrou:** `Nome[/127.0.0.1:54321] logged in with entity id …` e
//!   `Nome joined the game`;
//! - **mod de cliente no servidor** (CA-T27-04): a classe do cliente que um mod tentou carregar
//!   no servidor dedicado (`net/minecraft/client/…` no Forge e no NeoForge, `environment type
//!   SERVER` no Fabric, `NoClassDefFoundError` nos antigos);
//! - o **trecho do log** que o resultado mostra quando o servidor trava.

use std::sync::LazyLock;

use regex::Regex;
use warden_launcher::log::{LogLevel, LogLine};

/// Pronto. O tempo entre parênteses usa ponto ou vírgula conforme a língua do sistema.
static DONE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"Done \((?P<seconds>[\d.,]+)s\)! For help, type "help"(?: or "\?")?"#).ok()
});

/// Um jogador entrou.
static JOINED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?:^|\s|:\s)(?P<name>[A-Za-z0-9_]{1,16})(?:\[[^\]]*\] logged in with entity id| joined the game)",
    )
    .ok()
});

/// Classe do cliente carregada no servidor.
static CLIENT_CLASS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        Attempted\ to\ load\ class\ (?P<a>[\w/$.]+)\ for\ invalid\ dist\ DEDICATED_SERVER
        | Cannot\ load\ class\ (?P<b>[\w/$.]+)\ in\ environment\ type\ SERVER
        | (?:NoClassDefFoundError|ClassNotFoundException):\ (?P<c>net[/.]minecraft[/.]client[\w/$.]*)
        ",
    )
    .ok()
});

/// Se a linha diz que o servidor ficou pronto; devolve o tempo que ele próprio mediu, em ms.
#[must_use]
pub fn ready_line(text: &str) -> Option<Option<u64>> {
    let captures = DONE.as_ref()?.captures(text)?;
    let seconds = captures
        .name("seconds")
        .and_then(|value| value.as_str().replace(',', ".").parse::<f64>().ok())
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // filtrado acima
    Some(seconds.map(|seconds| (seconds * 1000.0).round() as u64))
}

/// Se a linha diz que um jogador entrou; devolve o nome.
#[must_use]
pub fn joined_line(text: &str) -> Option<String> {
    JOINED
        .as_ref()?
        .captures(text)?
        .name("name")
        .map(|name| name.as_str().to_owned())
}

/// A classe do cliente que um mod tentou carregar no servidor (com pontos: `net.minecraft…`).
#[must_use]
pub fn client_class(text: &str) -> Option<String> {
    let captures = CLIENT_CLASS.as_ref()?.captures(text)?;
    ["a", "b", "c"]
        .iter()
        .find_map(|name| captures.name(name))
        .map(|class| class.as_str().replace('/', "."))
}

/// Quantas linhas o trecho do log mostra.
pub const EXCERPT_LINES: usize = 12;

/// A linha do servidor como [`crash_excerpt`] a lê: o supervisor separa o nível do texto, então
/// os erros recebem de volta o `[thread/ERROR]: ` (ou `FATAL`); as outras ficam só com o texto.
#[must_use]
pub fn tail_line(line: &LogLine) -> String {
    let level = match line.level {
        Some(LogLevel::Error) => "ERROR",
        Some(LogLevel::Fatal) => "FATAL",
        _ => return line.text.clone(),
    };
    match &line.thread {
        Some(thread) => format!("[{thread}/{level}]: {}", line.text),
        None => format!("[{level}]: {}", line.text),
    }
}

/// Quantas linhas comuns (fora o stack trace) podem separar dois erros da mesma queda.
const SAME_CRASH_GAP: usize = 5;

/// Se a linha tem o nível de erro.
fn has_error_level(line: &str) -> bool {
    ["/ERROR]", "/FATAL]", "[ERROR]", "[FATAL]"]
        .iter()
        .any(|level| line.contains(level))
}

/// Se a linha fala de um erro, com ou sem o nível.
fn is_error(line: &str) -> bool {
    has_error_level(line)
        || line.contains("Exception")
        || line.contains("Error:")
        || client_class(line).is_some()
}

/// Se a linha é da própria queda, e não de um erro com que o servidor segue abrindo (receita ou
/// tabela de itens que não carregou).
fn is_crash(line: &str) -> bool {
    has_error_level(line)
        && (line.contains("FATAL]")
            || line.contains("Encountered an unexpected exception")
            || line.contains("Failed to start the minecraft server")
            || line.contains("Preparing crash report")
            || client_class(line).is_some())
}

/// Se a linha continua a anterior (stack trace, lista recuada).
fn is_continuation(line: &str) -> bool {
    line.trim().is_empty()
        || line.starts_with(char::is_whitespace)
        || line.starts_with("Caused by:")
}

/// O trecho do log do servidor que explica o travamento, até [`EXCERPT_LINES`] linhas, entre as
/// últimas 200 (montadas por [`tail_line`]). Começa no primeiro erro da queda: o que está junto
/// da primeira linha que diz que o servidor caiu, para não gastar o trecho com um erro
/// inofensivo de antes. Sem essa linha, começa no primeiro erro; sem erro, são as últimas linhas.
#[must_use]
pub fn crash_excerpt(lines: &[String]) -> Vec<String> {
    let tail_start = lines.len().saturating_sub(200);
    let tail = &lines[tail_start..];
    let start = match tail.iter().position(|line| is_crash(line)) {
        Some(crash) => Some(first_error_of_crash(tail, crash)),
        None => tail.iter().position(|line| is_error(line)),
    };
    match start {
        Some(start) => tail
            .iter()
            .skip(start)
            .take(EXCERPT_LINES)
            .cloned()
            .collect(),
        None => tail[tail.len().saturating_sub(EXCERPT_LINES)..].to_vec(),
    }
}

/// O primeiro erro do grupo que termina em `crash`: volta pelos erros separados por até
/// [`SAME_CRASH_GAP`] linhas comuns.
fn first_error_of_crash(tail: &[String], crash: usize) -> usize {
    let mut first = crash;
    let mut gap = 0;
    for (index, line) in tail.iter().enumerate().take(crash).rev() {
        if is_error(line) {
            first = index;
            gap = 0;
        } else if !is_continuation(line) {
            gap += 1;
            if gap > SAME_CRASH_GAP {
                break;
            }
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use warden_launcher::log::{LogParser, LogSource};

    use super::*;

    #[test]
    fn pronto_em_todas_as_faixas() {
        assert_eq!(
            ready_line(r#"Done (6.912s)! For help, type "help""#),
            Some(Some(6912))
        );
        assert_eq!(
            ready_line(
                r#"[12:00:01] [Server thread/INFO]: Done (12,5s)! For help, type "help" or "?""#
            ),
            Some(Some(12_500))
        );
        assert_eq!(ready_line("Preparing level \"world\""), None);
        assert_eq!(ready_line("Done (abc)! For help"), None);
    }

    #[test]
    fn jogador_entrou() {
        assert_eq!(
            joined_line("Jogador[/127.0.0.1:54321] logged in with entity id 1 at (0.5, 64.0, 0.5)")
                .as_deref(),
            Some("Jogador")
        );
        assert_eq!(
            joined_line("[Server thread/INFO]: Steve joined the game").as_deref(),
            Some("Steve")
        );
        assert_eq!(joined_line("Starting minecraft server"), None);
    }

    #[test]
    fn ca_t27_04_classe_do_cliente_no_servidor() {
        assert_eq!(
            client_class(
                "java.lang.RuntimeException: Attempted to load class net/minecraft/client/gui/screens/Screen for invalid dist DEDICATED_SERVER"
            )
            .as_deref(),
            Some("net.minecraft.client.gui.screens.Screen")
        );
        assert_eq!(
            client_class(
                "java.lang.RuntimeException: Cannot load class net.minecraft.client.MinecraftClient in environment type SERVER"
            )
            .as_deref(),
            Some("net.minecraft.client.MinecraftClient")
        );
        assert_eq!(
            client_class("java.lang.NoClassDefFoundError: net/minecraft/client/Minecraft")
                .as_deref(),
            Some("net.minecraft.client.Minecraft")
        );
        assert_eq!(
            client_class("java.lang.NoClassDefFoundError: com/example/Outra"),
            None
        );
    }

    #[test]
    fn trecho_comeca_no_erro() {
        let mut lines: Vec<String> = (0..30)
            .map(|n| format!("[Server thread/INFO]: linha {n}"))
            .collect();
        lines.push("[Server thread/ERROR]: Encountered an unexpected exception".into());
        lines.push("java.lang.RuntimeException: Attempted to load class net/minecraft/client/Main for invalid dist DEDICATED_SERVER".into());
        lines.push("\tat com.example.Mod.<init>(Mod.java:1)".into());
        let excerpt = crash_excerpt(&lines);
        assert!(excerpt[0].contains("unexpected exception"), "{excerpt:?}");
        assert!(excerpt[1].contains("Attempted to load class"));
        assert_eq!(excerpt.len(), 3);
        let quiet: Vec<String> = (0..30).map(|n| format!("linha {n}")).collect();
        let excerpt = crash_excerpt(&quiet);
        assert_eq!(excerpt.len(), EXCERPT_LINES);
        assert_eq!(excerpt.last().map(String::as_str), Some("linha 29"));
        assert!(crash_excerpt(&[]).is_empty());
    }

    /// As linhas de um log como os chamadores guardam: lidas pelo supervisor (que separa o
    /// `[thread/NÍVEL]` do texto) e montadas por [`tail_line`].
    fn tail_of_log(text: &str) -> Vec<String> {
        let mut parser = LogParser::new(LogSource::Stdout);
        let mut lines: Vec<LogLine> = text.lines().flat_map(|line| parser.push(line, 0)).collect();
        lines.extend(parser.finish(0));
        lines.iter().map(tail_line).collect()
    }

    #[test]
    fn trecho_ve_o_nivel_que_o_supervisor_separou() {
        let excerpt = crash_excerpt(&tail_of_log(concat!(
            "[12:00:01] [main/INFO] [mojang/]: ModLauncher running\n",
            "[12:00:02] [main/ERROR] [ne.mi.fm.lo.ModSorter/LOADING]: Missing or unsupported mandatory dependencies:\n",
            "\tMod ID: 'create', Requested by: 'addon', Expected range: '[6,)', Actual version: '[MISSING]'\n",
            "[12:00:02] [main/FATAL] [mojang/]: Error during pre-loading phase\n",
            "net.neoforged.fml.ModLoadingException: Loading errors encountered\n",
        )));
        assert_eq!(
            excerpt[0],
            "[main/ERROR]: Missing or unsupported mandatory dependencies:"
        );
        assert!(excerpt[1].contains("Mod ID: 'create'"), "{excerpt:?}");
        assert_eq!(excerpt[2], "[main/FATAL]: Error during pre-loading phase");
        // As outras linhas ficam só com o texto; sem thread, só o nível.
        let lines = tail_of_log("[12:00:01] [main/INFO]: oi\n[12:00:01] [main/WARN]: eita");
        assert_eq!(lines, ["oi", "eita"]);
    }

    #[test]
    fn trecho_pula_o_erro_inofensivo_de_antes_da_queda() {
        let mut log = String::from(concat!(
            "[12:00:00] [main/ERROR] [minecraft/RecipeManager]: Parsing error loading recipe a:b\n",
            "com.google.gson.JsonSyntaxException: Unknown item 'a:c'\n",
            "\tat net.minecraft.util.GsonHelper.m_13874_(GsonHelper.java:10)\n",
        ));
        log.push_str(&"[12:00:01] [main/INFO]: linha comum\n".repeat(8));
        log.push_str(concat!(
            "[12:00:02] [Server thread/ERROR]: Couldn't start the addon\n",
            "[12:00:02] [Server thread/INFO]: Stopping\n",
            "[12:00:02] [Server thread/ERROR]: Encountered an unexpected exception\n",
            "java.lang.IllegalStateException: x\n",
        ));
        let excerpt = crash_excerpt(&tail_of_log(&log));
        assert_eq!(
            excerpt[0],
            "[Server thread/ERROR]: Couldn't start the addon"
        );
        assert_eq!(excerpt.len(), 4);
    }

    /// Logs reais de servidor do corpus da `warden-diagnostics` (origem em `FIXTURES.md`): o
    /// trecho começa na linha que diz a causa.
    #[test]
    fn trecho_dos_servidores_reais_comeca_na_causa() {
        for (log, first) in [
            (
                "corpus/codex-forge-early-crash",
                "ERROR]: Missing mandatory dependencies: dynamicregistries",
            ),
            (
                "corpus/codex-forge-language-provider-version-above",
                "FATAL]: Error during pre-loading phase",
            ),
            (
                "corpus/codex-forge-loading-stage-error",
                "FATAL]: Attempted to load class net/minecraft/client/entity/player/ClientPlayerEntity",
            ),
            (
                "corpus/codex-forge-missing-mods-exception",
                "FATAL]: net.minecraftforge.fml.common.MissingModsException: Mod helicopterpack",
            ),
            (
                "corpus/codex-forge-missing-mods-exception-2",
                "FATAL]: net.minecraftforge.fml.common.MissingModsException: Mod ldoh",
            ),
            (
                "corpus/codex-forge-mod-exception",
                "ERROR]: Fatal errors were detected during the transition",
            ),
            (
                "corpus/codex-forge-mod-fatal-1444",
                "FATAL]: Attempted to load class net/minecraft/client/renderer/texture/AtlasTexture",
            ),
            (
                "corpus/codex-forge-multiple-fatal-problems",
                "ERROR]: Attempted to load class net/minecraft/client/MouseHandler",
            ),
            (
                "corpus/codex-forge-ptrlib-dependency",
                "ERROR]: Encountered an unexpected exception",
            ),
            (
                "corpus/codex-vanilla-aquatic-world-on-older-version",
                "ERROR]: Encountered an unexpected exception",
            ),
            (
                "corpus-assinatura/fabric-26.2-servidor-log-mixin-arcade-replay",
                "ERROR]: Mixin apply for mod arcade-replay failed",
            ),
        ] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../warden-diagnostics/tests")
                .join(log)
                .join("latest.log");
            let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
            let excerpt = crash_excerpt(&tail_of_log(&text));
            assert!(excerpt[0].contains(first), "{log}: {excerpt:#?}");
        }
    }
}
