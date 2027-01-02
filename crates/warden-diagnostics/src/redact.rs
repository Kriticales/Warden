//! Redação de dados pessoais (ARCHITECTURE §9.4; SPEC T14, CA-T14-04).
//!
//! Usada antes de qualquer envio à IA, nas palavras de erro mandadas na busca de issues do
//! GitHub e no "Copiar relatório". O texto mostrado no consentimento é exatamente o que
//! [`Redactor::redact`] devolve.
//!
//! | Dado | Substituição |
//! |---|---|
//! | Nome de usuário do sistema em caminhos (`C:\Users\<x>\`, `/home/<x>/`, `/Users/<x>/`, `\\?\`, barras duplas de JSON, `%5C` de URL), a variável `USERNAME`/`USER` em qualquer lugar e o SID do Windows | `<usuário>` |
//! | Nome do jogador (do perfil e do próprio log: `Setting user:`, `--username`, `logged in with entity id`…) | `<jogador>` |
//! | UUID do jogador (informado, `--uuid`, `UUID of player`, e os UUIDs do jogo offline calculados do nome) | `<uuid>` |
//! | Nome do computador (`COMPUTERNAME`/hostname, nomes padrão `DESKTOP-…`/`LAPTOP-…`, servidor de caminho UNC) | `<computador>` |
//! | IPv4/IPv6, exceto loopback (`127.0.0.0/8`, `::1`) e o endereço vazio (`0.0.0.0`, `::`), e versões de quatro números reconhecidas pelo contexto (`-forge-15.20.0.106.jar`, `neoforge 26.2.0.88`, `[15.20.0.106,)`); depois do nome do loader e um espaço, só a versão conhecida quando quem redige a informa ([`Redactor::with_known_versions`]) | `<ip>` |
//! | E-mails | `<email>` |
//! | Padrões de segredo (`$2a$…`, `ghp_…`, `github_pat_…`, `AIza…`, `sk-…`, JWT, webhook do Discord), valores de `x-api-key`, `token=`, `password=`, `Authorization`, `--accessToken`… (entre aspas, até a aspa que fecha; sem aspas e com espaço, até o fim da linha que a chave abre, menos o comentário; e o que segue nas linhas de baixo dela) e os valores reais das chaves do cofre | `<segredo>` |
//!
//! Como funciona: todas as regras procuram no texto **original** e marcam trechos; trechos que
//! se sobrepõem viram um só (com a substituição mais forte), e o texto de saída é montado uma
//! vez. Nenhuma regra vê a saída de outra, então uma substituição nunca "conserta" um segredo
//! pela metade.
//!
//! Nomes (usuário, jogador, computador) com 4 caracteres ou mais são trocados em **qualquer**
//! lugar, sem diferenciar maiúsculas, mesmo dentro de outra palavra (o spike S-R5-3 achou o
//! nome do usuário do Windows dentro de `StatusConsoleListener`): o texto fica um pouco feio, mas nada
//! vaza. Nomes de 1 a 3 caracteres só são trocados como palavra inteira, senão o texto viraria
//! sopa de marcadores. Cada nome é procurado também em NFD, como o Java no console do Windows
//! o escreve em CP850 e CP1252, como UTF-8 lido como CP1252 (`JosÃ©`) e com `?` no lugar dos
//! acentos, e nas formas de URL (`Jo%C3%A3o%20Silva`).
//!
//! Gancho 1.2 (ADR-0039): [`RedactionProfile::with_rule`] aceita regras extras (expressões ou
//! textos fixos), usadas pela redação de logs de jogadores (nome da pasta da instância etc.).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write as _};
use std::net::{Ipv4Addr, Ipv6Addr};
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use md5::{Digest, Md5};
use regex::Regex;
use secrecy::{ExposeSecret, SecretString};
use unicode_normalization::UnicodeNormalization;

use crate::error::{DiagnosticsError, Result};
use crate::postcrash::text_fixed_regex as fixed_regex;

/// O que um trecho trocado era.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Placeholder {
    /// Nome de usuário do sistema.
    User,
    /// Nome do jogador.
    Player,
    /// UUID do jogador.
    Uuid,
    /// Nome do computador.
    Computer,
    /// Endereço IP.
    Ip,
    /// E-mail.
    Email,
    /// Chave, token ou senha.
    Secret,
    /// Marcador de uma regra extra (gancho 1.2), como `<instância>`.
    Custom(String),
}

impl Placeholder {
    /// Os marcadores de texto fixo (todos menos [`Placeholder::Custom`]), que
    /// [`Redactor::redact_again`] deixa como estão.
    const FIXED: [Self; 7] = [
        Self::User,
        Self::Player,
        Self::Uuid,
        Self::Computer,
        Self::Ip,
        Self::Email,
        Self::Secret,
    ];

    /// O texto que entra no lugar do dado.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::User => "<usuário>",
            Self::Player => "<jogador>",
            Self::Uuid => "<uuid>",
            Self::Computer => "<computador>",
            Self::Ip => "<ip>",
            Self::Email => "<email>",
            Self::Secret => "<segredo>",
            Self::Custom(text) => text,
        }
    }

    /// Força na junção de trechos sobrepostos: o mais forte dá o nome ao trecho todo.
    fn strength(&self) -> u8 {
        match self {
            Self::Secret => 7,
            Self::Email => 6,
            Self::User => 5,
            Self::Player => 4,
            Self::Uuid => 3,
            Self::Computer => 2,
            Self::Ip => 1,
            Self::Custom(_) => 0,
        }
    }
}

/// Regra extra de redação (gancho 1.2, ADR-0039).
#[derive(Clone)]
pub struct ExtraRule {
    kind: ExtraKind,
    placeholder: Placeholder,
}

#[derive(Clone)]
enum ExtraKind {
    Pattern(Regex),
    Literal(String),
}

impl fmt::Debug for ExtraRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match &self.kind {
            ExtraKind::Pattern(_) => "expressão",
            ExtraKind::Literal(_) => "texto fixo",
        };
        f.debug_struct("ExtraRule")
            .field("kind", &kind)
            .field("placeholder", &self.placeholder)
            .finish()
    }
}

impl ExtraRule {
    /// Regra por expressão regular (crate `regex`); o trecho inteiro casado é trocado.
    pub fn pattern(expression: &str, placeholder: Placeholder) -> Result<Self> {
        let regex =
            Regex::new(expression).map_err(|error| DiagnosticsError::InvalidRedactionRule {
                pattern: expression.chars().take(200).collect(),
                reason: error.to_string(),
            })?;
        if regex.is_match("") {
            return Err(DiagnosticsError::InvalidRedactionRule {
                pattern: expression.chars().take(200).collect(),
                reason: "a expressão casa com texto vazio".to_owned(),
            });
        }
        Ok(Self {
            kind: ExtraKind::Pattern(regex),
            placeholder,
        })
    }

    /// Regra por texto fixo, tratado como um nome (sem diferenciar maiúsculas, com as mesmas
    /// variantes de acento e o mesmo limite de 4 caracteres).
    #[must_use]
    pub fn literal(text: &str, placeholder: Placeholder) -> Self {
        Self {
            kind: ExtraKind::Literal(text.to_owned()),
            placeholder,
        }
    }
}

/// O que a redação precisa saber além do próprio texto.
#[derive(Clone, Default)]
pub struct RedactionProfile {
    usernames: Vec<String>,
    players: Vec<String>,
    player_uuids: Vec<String>,
    computers: Vec<String>,
    secrets: Vec<SecretString>,
    rules: Vec<ExtraRule>,
    /// `None`: quem redige não informou versões.
    versions: Option<KnownVersions>,
}

impl fmt::Debug for RedactionProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Nunca mostra os valores: o perfil inteiro é dado pessoal.
        f.debug_struct("RedactionProfile")
            .field("usernames", &self.usernames.len())
            .field("players", &self.players.len())
            .field("player_uuids", &self.player_uuids.len())
            .field("computers", &self.computers.len())
            .field("secrets", &self.secrets.len())
            .field("rules", &self.rules.len())
            .field("versions", &self.versions.is_some())
            .finish()
    }
}

/// Versões que se escrevem como um endereço IP (`26.2.0.88`). As de outra forma (`47.3.0`,
/// `10.13.4.1614`) ficam de fora: elas nunca passam por endereço.
#[derive(Clone, Default)]
struct KnownVersions {
    /// A versão do pack.
    pack: Option<Ipv4Addr>,
    /// Os dois primeiros números das versões do loader: `26.2.0.88` e `26.2.0.95` são da mesma
    /// linha.
    loader_lines: BTreeSet<[u8; 2]>,
}

impl KnownVersions {
    fn add_loader(&mut self, version: Ipv4Addr) {
        let [major, minor, ..] = version.octets();
        self.loader_lines.insert([major, minor]);
    }

    fn is_loader_line(&self, version: Ipv4Addr) -> bool {
        let [major, minor, ..] = version.octets();
        self.loader_lines.contains(&[major, minor])
    }

    /// Aprende as versões que `text` escreve coladas ao nome do loader (`neoforge-26.2.0.88`).
    fn learn(&mut self, text: &str) {
        for captures in LOADER_RELEASE.captures_iter(text) {
            let Some(found) = captures.name("version") else {
                continue;
            };
            let (_, after, after2) = neighbors(text, found.start(), found.end());
            let continues = after == Some('.') && after2.is_some_and(|c| c.is_ascii_digit());
            if !continues
                && !is_address_by_context(text, found.start(), found.end())
                && let Ok(version) = found.as_str().parse()
            {
                self.add_loader(version);
            }
        }
    }
}

/// Os quatro números de uma versão, com ou sem sufixo (`26.2.0.88-beta`).
fn four_numbers_of(version: &str) -> Option<Ipv4Addr> {
    version
        .trim()
        .split(['-', '+'])
        .find_map(|part| part.parse().ok())
}

impl RedactionProfile {
    /// Perfil vazio: só as regras que dependem do texto.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Perfil com os dados do ambiente: `USERNAME`, `USER`, `LOGNAME`, a última pasta de
    /// `USERPROFILE`/`HOME`, `COMPUTERNAME`, `HOSTNAME`, `USERDOMAIN` e, no Linux,
    /// `/etc/hostname`.
    #[must_use]
    pub fn from_environment() -> Self {
        let profile = Self::from_env_vars(|name| std::env::var(name).ok());
        #[cfg(unix)]
        let profile = match std::fs::read_to_string("/etc/hostname") {
            Ok(hostname) => profile.with_computer_name(hostname.trim()),
            Err(_) => profile,
        };
        profile
    }

    /// [`Self::from_environment`] com a leitura das variáveis injetada (testes).
    #[must_use]
    pub fn from_env_vars(get: impl Fn(&str) -> Option<String>) -> Self {
        let mut profile = Self::new();
        for name in ["USERNAME", "USER", "LOGNAME"] {
            if let Some(value) = get(name) {
                profile = profile.with_username(&value);
            }
        }
        for name in ["USERPROFILE", "HOME"] {
            if let Some(value) = get(name)
                && let Some(last) = value
                    .trim_end_matches(['/', '\\'])
                    .rsplit(['/', '\\'])
                    .next()
            {
                profile = profile.with_username(last);
            }
        }
        for name in ["COMPUTERNAME", "HOSTNAME", "USERDOMAIN"] {
            if let Some(value) = get(name) {
                profile = profile.with_computer_name(&value);
            }
        }
        profile
    }

    /// Acrescenta um nome de usuário do sistema.
    #[must_use]
    pub fn with_username(mut self, name: &str) -> Self {
        push_name(&mut self.usernames, name);
        self
    }

    /// Acrescenta o nome de um jogador (os UUIDs dele no jogo offline também são redigidos).
    #[must_use]
    pub fn with_player(mut self, name: &str) -> Self {
        push_name(&mut self.players, name);
        self
    }

    /// Acrescenta o UUID de um jogador (com ou sem hífens).
    #[must_use]
    pub fn with_player_uuid(mut self, uuid: &str) -> Self {
        if let Some(compact) = compact_uuid(uuid)
            && !self.player_uuids.contains(&compact)
        {
            self.player_uuids.push(compact);
        }
        self
    }

    /// Acrescenta um nome de computador.
    #[must_use]
    pub fn with_computer_name(mut self, name: &str) -> Self {
        push_name(&mut self.computers, name);
        self
    }

    /// Acrescenta o valor real de uma chave do cofre. Valores com menos de 4 caracteres são
    /// ignorados (casariam com texto comum).
    #[must_use]
    pub fn with_secret(mut self, secret: &SecretString) -> Self {
        if secret.expose_secret().trim().chars().count() >= 4 {
            self.secrets.push(secret.clone());
        }
        self
    }

    /// Acrescenta uma regra extra (gancho 1.2).
    #[must_use]
    pub fn with_rule(mut self, rule: ExtraRule) -> Self {
        self.rules.push(rule);
        self
    }
}

fn push_name(list: &mut Vec<String>, name: &str) {
    let name = name.trim();
    if !name.is_empty() && !list.iter().any(|known| known.eq_ignore_ascii_case(name)) {
        list.push(name.to_owned());
    }
}

/// Os nomes e UUIDs que um texto revela (caminhos, `Setting user:`, `--uuid`…). A conversa da IA
/// os guarda, no computador, para as perguntas seguintes continuarem redigidas quando o log de
/// onde vieram já não existe. É dado pessoal: o `Debug` só mostra quantos são.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LearnedNames {
    usernames: Vec<String>,
    players: Vec<String>,
    player_uuids: Vec<String>,
    computers: Vec<String>,
}

impl LearnedNames {
    /// O que `text` revela. Nada do ambiente, das configurações nem do cofre entra.
    #[must_use]
    pub fn revealed_by(text: &str) -> Self {
        let found = Redactor::new(RedactionProfile::new()).discover(text);
        Self {
            usernames: found.usernames,
            players: found.players,
            player_uuids: found.player_uuids,
            computers: found.computers,
        }
    }

    /// Nenhum nome nem UUID.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Junta os de `other`, sem repetir.
    pub fn add(&mut self, other: Self) {
        for (list, more) in [
            (&mut self.usernames, other.usernames),
            (&mut self.players, other.players),
            (&mut self.player_uuids, other.player_uuids),
            (&mut self.computers, other.computers),
        ] {
            for name in more {
                push_name(list, &name);
            }
        }
    }
}

impl fmt::Debug for LearnedNames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LearnedNames")
            .field("usernames", &self.usernames.len())
            .field("players", &self.players.len())
            .field("player_uuids", &self.player_uuids.len())
            .field("computers", &self.computers.len())
            .finish()
    }
}

/// Texto redigido e quantos trechos de cada tipo foram trocados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redacted {
    /// O texto que pode sair do computador.
    pub text: String,
    /// Trechos trocados por marcador (`<usuário>` → 3).
    pub counts: BTreeMap<String, u32>,
}

/// Redator pronto para usar, montado a partir de um [`RedactionProfile`].
#[derive(Clone)]
pub struct Redactor {
    profile: RedactionProfile,
    finders: Arc<NameFinders>,
}

impl fmt::Debug for Redactor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // As buscas guardadas trazem os nomes.
        f.debug_struct("Redactor")
            .field("profile", &self.profile)
            .finish_non_exhaustive()
    }
}

/// Atalho: redige com um perfil.
#[must_use]
pub fn redact(text: &str, profile: &RedactionProfile) -> Redacted {
    Redactor::new(profile.clone()).redact(text)
}

// ---------------------------------------------------------------------------------------------
// Regras fixas
// ---------------------------------------------------------------------------------------------

/// Pasta de usuário em caminhos Windows, Unix e macOS, com barras simples, duplas (JSON),
/// `\\?\` e `%5C`/`%2F` de URL. O grupo `name` é o nome, que numa URL vem com o espaço e os
/// acentos em porcentagem (`Jo%C3%A3o%20Silva`); os caracteres que o Windows não aceita num nome
/// de usuário terminam o nome também quando codificados.
static USER_PATH: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r#"(?i)(?:[\\/]|%5c|%2f)(?:users|home|documents and settings)(?:[\\/]|%5c|%2f)+"#,
        r#"(?P<name>(?:[^\\/%\r\n\t"<>|:*?,;\[\]=+]"#,
        r"|%(?:2[013-9de]|3[0-9]|[46][0-9a-f]|5[0-9ef]|7[0-9abde]|[89a-f][0-9a-f]))+)",
    ))
});

/// Nomes de pasta de usuário que não identificam ninguém.
const SHARED_PROFILES: [&str; 6] = [
    "public",
    "default",
    "default user",
    "all users",
    "shared",
    "guest",
];

/// A pasta é de todos (`Public`, `All%20Users`…), não de uma pessoa.
fn is_shared_profile(name: &str) -> bool {
    let decoded = percent_decoded(name);
    let name = decoded.as_deref().unwrap_or(name).trim().to_lowercase();
    SHARED_PROFILES.contains(&name.as_str())
}

static USER_PROPERTY: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r#"(?i)\buser\.name\s*[=:]\s*"?(?P<name>[^\s",;\]]+)"#));

static WINDOWS_SID: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r"\bS-1-5-21-\d{5,}-\d{5,}-\d{5,}(?:-\d+)?\b"));

static PLAYER_SIGNALS: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"(?:Setting user: (?P<a>[^\s,\]]+)",
        r"|--username[,=\s]+(?P<b>[^\s,\]=]+)",
        r"|UUID of player (?P<c>\S+) is ",
        r"|(?:^|[\s:\]>])(?P<d>[A-Za-z0-9_]{2,16})\[(?:local:E:[0-9a-fA-F]+|/[^\]]+)\] logged in with entity id",
        r"|(?:^|[\s:\]>])(?P<e>[A-Za-z0-9_]{2,16}) joined the game",
        r")",
    ))
});

/// Onde cabe um UUID: 32 ou mais caracteres seguidos dos que ele usa.
static UUID_CHARS: LazyLock<Regex> = LazyLock::new(|| fixed_regex(r"[0-9A-Fa-f-]{32,}"));

static UUID_SIGNALS: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"(?i)(?:--uuid[,=\s]+|UUID of player \S+ is |player[_ ]?uuid[=:\s]+)",
        r"(?P<uuid>[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12})",
    ))
});

static COMPUTER_SIGNALS: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(
        r#"(?i)\b(?:computername|hostname)\s*[=:]\s*"?(?P<name>[A-Za-z0-9][A-Za-z0-9._-]{0,62})"#,
    )
});

static DEFAULT_COMPUTER: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r"(?i)\b(?:DESKTOP|LAPTOP)-[A-Z0-9]{5,15}\b"));

/// Servidor de um caminho de rede (`\\servidor\pasta`, ou com as barras dobradas do JSON). Só no
/// começo do caminho: as barras duplas de `D:\\Games\\x` separam pastas. Os dois-pontos valem
/// depois de uma palavra (`file:\\srv\x`), não da letra de uma unidade.
static UNC_SERVER: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r#"(?m)(?:^|[\s"'`=(,;|<>\[{]|[A-Za-z]{2}:)"#,
        r"\\{2}(?:\\{2})?(?P<name>[A-Za-z0-9][A-Za-z0-9._-]{0,62})\\",
    ))
});

/// O "servidor" das pastas do WSL, igual em todos os computadores.
const WSL_SERVER: &str = "wsl.localhost";

static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(
        r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9](?:[A-Za-z0-9\-]*[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9\-]*[A-Za-z0-9])?)*\.[A-Za-z]{2,}",
    )
});

/// Segredos reconhecíveis pela forma. A chave é o grupo `any` ou o `word`: o `_` de antes, que
/// só serve para reconhecer o começo, fica no texto.
static SECRET_SHAPES: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r"(?P<any>\$2[abxy]?\$\d{2}\$[./A-Za-z0-9]{20,}",
        // Um começo que o acaso não produz: vale até com letra ou número colados.
        r"|github_pat_[A-Za-z0-9_]{20,}",
        // Webhook do Discord: quem tem o link publica no canal.
        r"|(?i:(?:https?:)?(?:\\?/){0,2}(?:(?:canary|ptb)\.)?discord(?:app)?\.com\\?/api",
        r"(?:\\?/v\d+)?\\?/webhooks\\?/\d+\\?/[a-z0-9_\-]+)",
        // Os outros pedem começo de palavra: senão `task-…` seria uma chave `sk-…`, e um texto
        // longo em base64 traz `AIza…` ou `ghp_…` por acaso (ADR-0348). O `_` conta como letra
        // para o `\b`, por isso vem à parte.
        r")|(?:\b|_)(?P<word>gh[pousr]_[A-Za-z0-9]{20,}",
        r"|AIza[0-9A-Za-z_\-]{20,}",
        r"|sk-[A-Za-z0-9_\-]{20,}",
        r"|eyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,})",
    ))
});

/// O que separa o nome de uma chave do valor, na mesma linha (`=`, `": "`, `\":\"`).
const KEY_SEPARATOR: &str = r#"(?:\\?["'])?[^\S\r\n]*[:=][^\S\r\n]*"#;

/// Valor entre aspas, até a aspa que fecha na mesma linha: com aspas escapadas (JSON dentro de
/// texto), duplas e simples. Entre aspas simples, `\'` e `''` (YAML) são uma aspa do valor; por
/// isso a que fecha não tem outra em seguida.
const QUOTED_VALUE: &str = concat!(
    r#"\\"(?P<escaped>(?:[^"\\\r\n]|\\\\(?:\\[^\r\n]|[^"\\\r\n]))+)\\""#,
    r#"|"(?P<double>(?:[^"\\\r\n]|\\[^\r\n])+)""#,
    r#"|'(?P<single>(?:[^'\\\r\n]|\\[^\r\n]|'')+)'(?:[^']|$)"#,
    // Sem fechar assim, a barra não escapa a aspa (TOML literal, YAML): `'a b\'`.
    r#"|'(?P<literal>(?:[^'\r\n]|'')+)'"#,
);

/// Os grupos com o valor em [`SECRET_VALUES`] e [`AUTHORIZATION`] (a crate `regex` não aceita
/// dois grupos com o mesmo nome).
const VALUE_GROUPS: [&str; 5] = ["escaped", "double", "single", "literal", "value"];

/// Nomes de chave com um segredo no valor.
const SECRET_KEYS: &str = concat!(
    r"(?:x-goog-api-key|x-api-key|api[_-]?key|access[_-]?token|auth[_-]?token",
    r"|refresh[_-]?token|client[_-]?secret|secret|password|passwd|senha|token|session[_-]?id)",
);

/// Valores depois de nomes de chave (`token=…`, `"accessToken": "…"`, `x-api-key: …`). Sem
/// aspas, ou sem a aspa que fecha, o valor vai até o primeiro separador; quando a chave abre a
/// linha, [`secret_line_spans`] esconde o resto.
static SECRET_VALUES: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(&format!(
        concat!(
            r#"(?i){keys}{separator}(?:{quoted}"#,
            r#"|(?:\\?["'])?(?:bearer\s+|token:)?(?P<value>[^\s"',;&\]\[{{}}<>]+))"#,
        ),
        keys = SECRET_KEYS,
        separator = KEY_SEPARATOR,
        quoted = QUOTED_VALUE,
    ))
});

/// Linha de config que uma chave de segredo abre. Antes do nome só há a margem (o recuo e o `- `
/// de um item de lista YAML), o tipo do Forge (`S:`) e o começo do próprio nome (`rcon.password`,
/// `"Bot Token"`). O grupo `list` é o `<` que abre uma lista do Forge.
static SECRET_LINE: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(&format!(
        concat!(
            r#"(?im)^(?P<margin>[^\S\r\n]*(?:-[^\S\r\n]+)*)(?:[a-z]:)?"#,
            r#"(?:"[^"\r\n:=]*|'[^'\r\n:=]*|[\w.\-]*){keys}"#,
            r#"(?:{separator}(?P<quoted>{quoted})?|["']?[^\S\r\n]*(?P<list><)[^\S\r\n]*\r?$)"#,
        ),
        keys = SECRET_KEYS,
        separator = KEY_SEPARATOR,
        quoted = QUOTED_VALUE,
    ))
});

/// Bloco de texto do YAML (`senha: |`, `senha: >-`): o valor são as linhas mais recuadas.
static YAML_BLOCK: LazyLock<Regex> = LazyLock::new(|| fixed_regex(r"^[|>][0-9+\-]*$"));

/// Linha que tem a própria chave: `nome: valor`, `nome = valor` ou `nome=valor` (grupo `tight`).
/// Um `=` no fim é de um valor em base64.
static CONFIG_ENTRY: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(concat!(
        r#"^(?:-\s+)*(?:"[^"]*"|'[^']*'|[\w.\-]+)"#,
        r"(?:\s*:(?:\s|$)|\s+=\s|(?P<tight>\s*=[^=]))",
    ))
});

/// Cabeçalho `Authorization`: o esquema (`Basic`, `Bearer`, `token`…) some junto com a
/// credencial. A do `Digest` é uma lista de campos e vai até o fim da linha.
static AUTHORIZATION: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(&format!(
        concat!(
            r#"(?i)authorization{separator}\[?(?:{quoted}"#,
            r#"|(?:\\?["'])?(?P<value>digest[^\S\r\n][^\r\n]+"#,
            r#"|(?:[a-z][a-z0-9_-]*[^\S\r\n]+)?[^\s"',;&\]\[{{}}<>]+))"#,
        ),
        separator = KEY_SEPARATOR,
        quoted = QUOTED_VALUE,
    ))
});

/// Argumentos de lançamento com dado de conta.
static LAUNCH_SECRETS: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(r"--(?:accessToken|session|xuid|clientId)[,=\s]+(?P<value>[^\s,\]]+)")
});

static IPV4: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b"));

/// O loader com a versão colada, como no nome do arquivo dele (`neoforge-26.2.0.88-universal.jar`).
/// Com algo colado antes (`jei-1.18.2-forge-10.2.0.7.jar`), o número é a versão de um mod.
static LOADER_RELEASE: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(
        r"(?i)(?:^|[^\w.+-])(?:neoforge|forge|fabric|quilt)[-_+](?P<version>\d{1,3}(?:\.\d{1,3}){3})\b",
    )
});

static IPV6: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(r"(?i)[0-9a-f]{0,4}(?::[0-9a-f]{0,4}){2,7}(?:\.\d{1,3}){0,3}(?:%[0-9a-z]+)?")
});

// ---------------------------------------------------------------------------------------------
// Variantes de nomes
// ---------------------------------------------------------------------------------------------

/// CP850 (console do Windows em pt-BR) das letras acentuadas mais comuns.
const CP850: [(char, u8); 48] = [
    ('á', 0xA0),
    ('à', 0x85),
    ('â', 0x83),
    ('ã', 0xC6),
    ('ä', 0x84),
    ('é', 0x82),
    ('è', 0x8A),
    ('ê', 0x88),
    ('ë', 0x89),
    ('í', 0xA1),
    ('ì', 0x8D),
    ('î', 0x8C),
    ('ï', 0x8B),
    ('ó', 0xA2),
    ('ò', 0x95),
    ('ô', 0x93),
    ('õ', 0xE4),
    ('ö', 0x94),
    ('ú', 0xA3),
    ('ù', 0x97),
    ('û', 0x96),
    ('ü', 0x81),
    ('ç', 0x87),
    ('ñ', 0xA4),
    ('Á', 0xB5),
    ('À', 0xB7),
    ('Â', 0xB6),
    ('Ã', 0xC7),
    ('Ä', 0x8E),
    ('É', 0x90),
    ('È', 0xD4),
    ('Ê', 0xD2),
    ('Ë', 0xD3),
    ('Í', 0xD6),
    ('Ì', 0xDE),
    ('Î', 0xD7),
    ('Ï', 0xD8),
    ('Ó', 0xE0),
    ('Ò', 0xE3),
    ('Ô', 0xE2),
    ('Õ', 0xE5),
    ('Ö', 0x99),
    ('Ú', 0xE9),
    ('Ù', 0xEB),
    ('Û', 0xEA),
    ('Ü', 0x9A),
    ('Ç', 0x80),
    ('Ñ', 0xA5),
];

/// Como um texto aparece no log quando o Java o escreve numa página de código e o Warden lê
/// a linha como Windows-1252 (o recuo de `text::decode_line`).
fn cp850_as_cp1252(name: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(name.len());
    for character in name.chars() {
        if character.is_ascii() {
            bytes.push(u8::try_from(u32::from(character)).ok()?);
        } else {
            bytes.push(CP850.iter().find(|(c, _)| *c == character)?.1);
        }
    }
    Some(
        encoding_rs::WINDOWS_1252
            .decode_without_bom_handling(&bytes)
            .0
            .into_owned(),
    )
}

/// O texto sem a porcentagem de URL; `None` quando não há nenhuma.
fn percent_decoded(text: &str) -> Option<String> {
    let mut decoded = Vec::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some((before, after)) = rest.split_once('%') {
        decoded.extend_from_slice(before.as_bytes());
        let byte = after
            .get(..2)
            .filter(|hex| hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(byte) = byte {
            decoded.push(byte);
            changed = true;
            rest = after.get(2..).unwrap_or_default();
        } else {
            decoded.push(b'%');
            rest = after;
        }
    }
    decoded.extend_from_slice(rest.as_bytes());
    changed.then(|| String::from_utf8_lossy(&decoded).into_owned())
}

/// O espaço em porcentagem e, com `accents`, também o que não é ASCII (UTF-8).
fn percent_encoded(name: &str, accents: bool) -> String {
    let mut encoded = String::with_capacity(name.len());
    for character in name.chars() {
        if character == ' ' || (accents && !character.is_ascii()) {
            for byte in character.encode_utf8(&mut [0; 4]).bytes() {
                // Escrever numa `String` não falha.
                let _ = write!(encoded, "%{byte:02X}");
            }
        } else {
            encoded.push(character);
        }
    }
    encoded
}

/// As formas em que um nome pode aparecer no texto.
fn name_variants(name: &str) -> Vec<String> {
    if name.trim().is_empty() {
        return Vec::new();
    }
    let nfc: String = name.nfc().collect();
    let mut variants = vec![nfc.clone(), name.nfd().collect(), name.to_owned()];
    if !nfc.is_ascii() {
        // UTF-8 lido como Windows-1252 ("JosÃ©").
        variants.push(
            encoding_rs::WINDOWS_1252
                .decode_without_bom_handling(nfc.as_bytes())
                .0
                .into_owned(),
        );
        if let Some(cp850) = cp850_as_cp1252(&nfc) {
            variants.push(cp850);
        }
        // Acentos trocados por '?' (página de código sem a letra).
        let question: String = nfc
            .chars()
            .map(|character| if character.is_ascii() { character } else { '?' })
            .collect();
        if question.chars().filter(char::is_ascii_alphanumeric).count() >= 3 {
            variants.push(question);
        }
        // Sem acento ("Jose" para "José"), comum em nomes de pasta.
        let plain: String = name.nfd().filter(char::is_ascii).collect();
        if plain.chars().count() >= 3 {
            variants.push(plain);
        }
    }
    // Dentro de uma URL: o Java codifica o espaço e pode manter os acentos.
    let nfd: String = name.nfd().collect();
    variants.extend([
        percent_encoded(&nfc, false),
        percent_encoded(&nfc, true),
        percent_encoded(&nfc, true).replace("%20", " "),
        percent_encoded(&nfd, false),
        percent_encoded(&nfd, true),
    ]);
    variants.retain(|variant| !variant.trim().is_empty());
    variants.sort();
    variants.dedup();
    variants
}

fn compact_uuid(uuid: &str) -> Option<String> {
    let compact: String = uuid
        .chars()
        .filter(|c| *c != '-')
        .collect::<String>()
        .to_lowercase();
    (compact.len() == 32 && compact.chars().all(|c| c.is_ascii_hexdigit())).then_some(compact)
}

fn dashed_uuid(compact: &str) -> String {
    format!(
        "{}-{}-{}-{}-{}",
        &compact[0..8],
        &compact[8..12],
        &compact[12..16],
        &compact[16..20],
        &compact[20..32]
    )
}

/// UUID offline do Minecraft: MD5 de `OfflinePlayer:<nome>` com versão 3 e variante IETF
/// (`UUID.nameUUIDFromBytes`).
#[must_use]
pub fn offline_uuid(player: &str) -> String {
    let compact =
        offline_uuid_bytes(player)
            .iter()
            .fold(String::with_capacity(32), |mut text, byte| {
                // Escrever numa `String` não falha.
                let _ = write!(text, "{byte:02x}");
                text
            });
    dashed_uuid(&compact)
}

/// Os UUIDs com que o jogador do Warden aparece nos textos: o do próprio jogo (também o que um
/// servidor offline dá ao nome) e os que o launcher entrega para a skin ser o Steve clássico
/// (ADR-0350). A `warden-launcher` é a dona da regra; o teste
/// `uuids_do_launcher_sao_redigidos` confere que as duas dizem o mesmo.
fn launcher_uuids(player: &str) -> [u128; 3] {
    let bytes = offline_uuid_bytes(player);
    let natural = u128::from_be_bytes(bytes);
    let (words, _) = bytes.as_chunks::<4>();
    let hash = words
        .iter()
        .fold(0, |hash, word| hash ^ i32::from_be_bytes(*word));
    let with_hash = |wanted: i32| natural ^ u128::from((hash ^ wanted).cast_unsigned());
    let step = 15 - hash.rem_euclid(18);
    let eighteen = hash
        .checked_add(step)
        .unwrap_or_else(|| hash.wrapping_add(step - 18 * step.signum()));
    [natural, with_hash(hash & !1), with_hash(eighteen)]
}

fn offline_uuid_bytes(player: &str) -> [u8; 16] {
    let mut digest: [u8; 16] = Md5::digest(format!("OfflinePlayer:{player}").as_bytes()).into();
    digest[6] = (digest[6] & 0x0f) | 0x30;
    digest[8] = (digest[8] & 0x3f) | 0x80;
    digest
}

/// O UUID escrito em todo o `text`: 32 dígitos hexadecimais, seguidos ou com os quatro hífens no
/// lugar.
fn parse_uuid(text: &[u8]) -> Option<u128> {
    let dashed = match text.len() {
        32 => false,
        36 => true,
        _ => return None,
    };
    let mut value = 0;
    for (index, &byte) in text.iter().enumerate() {
        if dashed && matches!(index, 8 | 13 | 18 | 23) {
            if byte != b'-' {
                return None;
            }
        } else {
            value = value << 4 | u128::from(char::from(byte).to_digit(16)?);
        }
    }
    Some(value)
}

// ---------------------------------------------------------------------------------------------
// Trechos
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Span {
    start: usize,
    end: usize,
    placeholder: Placeholder,
}

fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Quantas buscas de nomes ficam guardadas. Um redator usa meia dúzia; só passa disso quem
/// redige muitos textos que revelam nomes diferentes.
const MAX_FINDERS: usize = 64;

/// As expressões que procuram os nomes, já compiladas: redigir linha por linha não as refaz. Quem
/// procura usa a mesma expressão, não uma cópia, que recomeçaria com a memória de busca vazia. A
/// chave é a alternância com os nomes, que são dados pessoais: sem `Debug` de propósito.
#[derive(Default)]
struct NameFinders {
    compiled: Mutex<HashMap<String, Arc<Regex>>>,
    #[cfg(test)]
    compilations: AtomicUsize,
}

impl NameFinders {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Arc<Regex>>> {
        self.compiled.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A busca, sem diferenciar maiúsculas, por qualquer texto da `alternation`.
    fn get(&self, alternation: String) -> std::result::Result<Arc<Regex>, regex::Error> {
        if let Some(regex) = self.lock().get(&alternation) {
            return Ok(Arc::clone(regex));
        }
        #[cfg(test)]
        self.compilations.fetch_add(1, Ordering::Relaxed);
        let regex = Arc::new(Regex::new(&format!("(?i)(?:{alternation})"))?);
        let mut compiled = self.lock();
        if compiled.len() >= MAX_FINDERS {
            compiled.clear();
        }
        compiled.insert(alternation, Arc::clone(&regex));
        Ok(regex)
    }
}

/// Procura um conjunto de textos (sem diferenciar maiúsculas). Textos curtos (menos de 4
/// caracteres) só casam como palavra inteira.
fn literal_spans(
    finders: &NameFinders,
    text: &str,
    literals: &[String],
    placeholder: &Placeholder,
    out: &mut Vec<Span>,
) {
    let mut long: Vec<&str> = Vec::new();
    let mut short: Vec<&str> = Vec::new();
    for literal in literals {
        let literal = literal.trim();
        if literal.is_empty() {
            continue;
        }
        if literal.chars().count() >= 4 {
            long.push(literal);
        } else {
            short.push(literal);
        }
    }
    for (group, bounded) in [(long, false), (short, true)] {
        if group.is_empty() {
            continue;
        }
        let names = group.len();
        let mut sorted = group;
        sorted.sort_by_key(|literal| std::cmp::Reverse(literal.len()));
        let alternation = sorted
            .iter()
            .map(|literal| regex::escape(literal))
            .collect::<Vec<_>>()
            .join("|");
        let Ok(regex) = finders.get(alternation) else {
            // Sem o erro da expressão, que pode citar os nomes.
            tracing::warn!(
                names,
                "redação: a busca de nomes não compilou; eles não somem"
            );
            continue;
        };
        let mut position = 0;
        while let Some(found) = regex.find_at(text, position) {
            let before = text[..found.start()].chars().next_back();
            let after = text[found.end()..].chars().next();
            let ok =
                !bounded || (!before.is_some_and(is_word_char) && !after.is_some_and(is_word_char));
            if ok {
                out.push(Span {
                    start: found.start(),
                    end: found.end(),
                    placeholder: placeholder.clone(),
                });
                position = found.end();
            } else {
                position = found.start()
                    + text[found.start()..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
            }
            if position >= text.len() {
                break;
            }
        }
    }
}

/// Procura os UUIDs conhecidos, com ou sem hífens, em maiúsculas ou minúsculas, também colados em
/// outro texto. `known` só é calculado se houver onde procurar.
///
/// Consulta um conjunto em vez de montar uma expressão com todos, como [`literal_spans`]: um log
/// de servidor traz centenas de jogadores, a expressão passava do tamanho que a `regex` aceita e
/// nenhum UUID sumia (ADR-0350).
fn uuid_spans(text: &str, known: impl FnOnce() -> HashSet<u128>, out: &mut Vec<Span>) {
    let mut runs = UUID_CHARS.find_iter(text).peekable();
    if runs.peek().is_none() {
        return;
    }
    let known = known();
    for run in runs {
        let bytes = run.as_str().as_bytes();
        let mut position = 0;
        while position + 32 <= bytes.len() {
            let length = [36, 32].into_iter().find(|length| {
                bytes
                    .get(position..position + length)
                    .and_then(parse_uuid)
                    .is_some_and(|uuid| known.contains(&uuid))
            });
            if let Some(length) = length {
                let start = run.start() + position;
                out.push(Span {
                    start,
                    end: start + length,
                    placeholder: Placeholder::Uuid,
                });
            }
            position += length.unwrap_or(1);
        }
    }
}

/// Marca, em cada trecho casado, o primeiro dos `groups` que participou.
fn group_spans(
    regex: &Regex,
    groups: &[&str],
    text: &str,
    placeholder: &Placeholder,
    out: &mut Vec<Span>,
) {
    for captures in regex.captures_iter(text) {
        if let Some(found) = groups.iter().find_map(|group| captures.name(group)) {
            let value = found.as_str();
            let trimmed = value.trim_end();
            if trimmed.is_empty() {
                continue;
            }
            out.push(Span {
                start: found.start(),
                end: found.start() + trimmed.len(),
                placeholder: placeholder.clone(),
            });
        }
    }
}

/// O valor de uma linha de config sem o comentário do fim: `#` ou `//` depois de um espaço.
/// `after_space`: há um espaço antes do valor.
fn before_comment(value: &str, after_space: bool) -> &str {
    let mut after_space = after_space;
    for (index, character) in value.char_indices() {
        let rest = &value[index..];
        if after_space && (rest.starts_with('#') || rest.starts_with("//")) {
            return &value[..index];
        }
        after_space = character.is_whitespace();
    }
    value
}

/// As linhas de `text` a partir de `start`, com a posição de cada uma e sem a quebra.
fn lines_from(text: &str, start: usize) -> impl Iterator<Item = (usize, &str)> {
    let mut next = start;
    text[start..].split_inclusive('\n').map(move |line| {
        let position = next;
        next += line.len();
        let line = line.strip_suffix('\n').unwrap_or(line);
        (position, line.strip_suffix('\r').unwrap_or(line))
    })
}

/// O recuo de uma linha, em caracteres.
fn indentation(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).count()
}

/// A linha termina numa barra invertida que não é o par de outra: no `.properties`, o valor segue
/// na linha de baixo.
fn continues_below(line: &str) -> bool {
    (line.len() - line.trim_end_matches('\\').len()) % 2 == 1
}

/// Como o valor de uma chave segue nas linhas de baixo.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ValueBelow {
    /// Barra invertida no fim: a linha seguinte, qualquer que seja o recuo.
    Continued,
    /// Bloco do YAML ou lista do Forge: tudo o que está mais recuado que a chave.
    Block,
    /// Chave sem valor: as linhas mais recuadas que não têm a própria chave. Depois de `:`
    /// (`yaml`), também os itens de lista na coluna da chave.
    Nested { yaml: bool },
}

/// As linhas depois da chave que são o valor dela, uma a uma (a quebra de linha fica). `column` é
/// a coluna da chave. Devolve onde parou de olhar.
fn value_below_spans<'a>(
    lines: impl Iterator<Item = (usize, &'a str)>,
    column: usize,
    below: ValueBelow,
    out: &mut Vec<Span>,
) -> usize {
    let mut seen = 0;
    for (position, line) in lines {
        let mut value = line.trim();
        if below != ValueBelow::Continued {
            if value.is_empty() {
                continue;
            }
            let yaml = below == ValueBelow::Nested { yaml: true };
            let item = value.strip_prefix("- ").filter(|_| yaml);
            let indent = indentation(line);
            let own_key = || {
                below != ValueBelow::Block
                    && CONFIG_ENTRY
                        .captures(value)
                        .is_some_and(|entry| !yaml || entry.name("tight").is_none())
            };
            if indent < column
                || (indent == column && item.is_none())
                || (below == ValueBelow::Block && value == ">")
                || own_key()
            {
                break;
            }
            value = item.map_or(value, str::trim_start);
        }
        seen = position + line.len();
        if !value.is_empty() {
            let end = position + line.trim_end().len();
            out.push(Span {
                start: end - value.len(),
                end,
                placeholder: Placeholder::Secret,
            });
        }
        if below == ValueBelow::Continued && !continues_below(line) {
            break;
        }
    }
    seen
}

/// Valor de uma linha de config ([`SECRET_LINE`]). Sem aspas e com espaço, some até o fim da
/// linha, menos o comentário (sem espaço, vale o trecho de [`SECRET_VALUES`]). Some também o que
/// está nas linhas de baixo ([`ValueBelow`]).
fn secret_line_spans(text: &str, out: &mut Vec<Span>) {
    // Até onde as linhas já sumiram: uma chave no meio delas não as percorre de novo.
    let mut hidden = 0;
    for captures in SECRET_LINE.captures_iter(text) {
        let Some(key) = captures.get(0) else {
            continue;
        };
        let quoted = captures.name("quoted");
        let start = quoted.map_or(key.end(), |quoted| quoted.start());
        let mut lines = lines_from(text, start);
        let Some((_, line)) = lines.next() else {
            continue;
        };
        let name = &text[key.start()..start];
        let value = before_comment(line, name.ends_with(char::is_whitespace)).trim_end();
        if quoted.is_none() {
            // A aspa que não fecha fica.
            let secret = value.strip_prefix('\\').unwrap_or(value);
            let secret = secret.strip_prefix(['"', '\'']).unwrap_or(value);
            if secret.contains(char::is_whitespace) {
                let end = start + value.len();
                out.push(Span {
                    start: end - secret.len(),
                    end,
                    placeholder: Placeholder::Secret,
                });
            }
        }
        if start < hidden {
            continue;
        }
        let below = if captures.name("list").is_some() || YAML_BLOCK.is_match(value) {
            ValueBelow::Block
        } else if continues_below(line) {
            ValueBelow::Continued
        } else if value.is_empty() {
            ValueBelow::Nested {
                yaml: name.trim_end().ends_with(':'),
            }
        } else {
            continue;
        };
        let column = captures
            .name("margin")
            .map_or(0, |margin| margin.as_str().chars().count());
        hidden = hidden.max(value_below_spans(lines, column, below, out));
    }
}

fn user_path_spans(text: &str, out: &mut Vec<Span>) {
    for captures in USER_PATH.captures_iter(text) {
        if let Some(name) = captures.name("name") {
            let trimmed = name.as_str().trim_end();
            if !trimmed.is_empty() && !is_shared_profile(trimmed) {
                out.push(Span {
                    start: name.start(),
                    end: name.start() + trimmed.len(),
                    placeholder: Placeholder::User,
                });
            }
        }
    }
}

/// O texto termina num marcador (`<usuário>`): o `>` é dele, não de quem escreveu o texto.
fn ends_with_marker(text: &str) -> bool {
    Placeholder::FIXED
        .iter()
        .any(|marker| text.ends_with(marker.text()))
}

/// Tira de `spans` o que cai nos marcadores que o texto já traz. Um trecho que contém um marcador
/// inteiro (uma senha entre aspas) fica.
fn keep_markers(text: &str, spans: &mut [Span]) {
    for marker in Placeholder::FIXED {
        for (start, marker) in text.match_indices(marker.text()) {
            let end = start + marker.len();
            for span in &mut *spans {
                if (start..end).contains(&span.start) {
                    span.start = end;
                } else if span.start < start && span.end > start && span.end <= end {
                    span.end = start;
                }
            }
        }
    }
}

fn unc_server_spans(text: &str, out: &mut Vec<Span>) {
    for captures in UNC_SERVER.captures_iter(text) {
        if let Some(name) = captures.name("name")
            && !name.as_str().eq_ignore_ascii_case(WSL_SERVER)
            // `C:\\Users\\<usuário>\\AppData`: o caminho começou antes do marcador.
            && !ends_with_marker(text[..name.start()].trim_end_matches('\\'))
        {
            out.push(Span {
                start: name.start(),
                end: name.end(),
                placeholder: Placeholder::Computer,
            });
        }
    }
}

fn match_spans(regex: &Regex, text: &str, placeholder: &Placeholder, out: &mut Vec<Span>) {
    for found in regex.find_iter(text) {
        if !found.as_str().is_empty() {
            out.push(Span {
                start: found.start(),
                end: found.end(),
                placeholder: placeholder.clone(),
            });
        }
    }
}

/// As chaves reconhecidas pela forma ([`SECRET_SHAPES`]), sem o `_` de antes.
fn secret_shape_spans(text: &str, out: &mut Vec<Span>) {
    let groups = ["any", "word"];
    group_spans(&SECRET_SHAPES, &groups, text, &Placeholder::Secret, out);
}

/// Caractere antes e depois de um trecho.
fn neighbors(text: &str, start: usize, end: usize) -> (Option<char>, Option<char>, Option<char>) {
    let before = text[..start].chars().next_back();
    let mut rest = text[end..].chars();
    (before, rest.next(), rest.next())
}

/// IPv6 com os oito grupos escritos, sem `::`.
fn is_full_ipv6(address: &str) -> bool {
    address.split(':').count() == 8 && address.split(':').all(|group| !group.is_empty())
}

/// `:51234` logo depois do endereço, como o Java antigo escreve a porta do IPv6 (sem colchetes).
fn starts_with_port(rest: &str) -> bool {
    let Some(rest) = rest.strip_prefix(':') else {
        return false;
    };
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    (1..=5).contains(&(rest.len() - after.len()))
        && !after.starts_with(|c: char| is_word_char(c) || c == ':')
}

/// Quanto a regra de IPv4 confia que quatro números são uma versão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FourNumbers {
    /// Texto livre: são um endereço, a não ser que o vizinho mostre versão.
    Address,
    /// Texto que traz versões: são uma versão, a não ser que o vizinho mostre endereço.
    Version,
}

/// Palavras que vêm antes de uma versão (`neoforge-26.2.0.88`, `neoforge 26.2.0.88`) ou depois dela
/// (`26.2.0.88-beta`).
const LOADER_WORDS: [&str; 4] = ["forge", "neoforge", "fabric", "quilt"];
const RELEASE_WORDS: [&str; 6] = ["alpha", "beta", "rc", "snapshot", "installer", "universal"];

/// Parâmetros de um achado que trazem uma versão ou uma faixa de versões (do padrão do log).
/// Neles, os quatro números de `15.20.0.106` não são um endereço.
pub const VERSION_PARAMS: [&str; 5] = ["range", "actual", "needed", "found", "mod_version"];

/// O texto depois de `start` está no valor de um dos [`VERSION_PARAMS`], no JSON de um achado
/// (`"params":{"actual":"15.20.0.106"}`, sem espaços, como o `serde_json` escreve). Fora de
/// `params`, um `"found":"10.0.0.5"` qualquer é um endereço.
fn in_version_param(text: &str, start: usize) -> bool {
    text[..start]
        .rsplit_once('"')
        .and_then(|(head, _)| head.strip_suffix("\":")?.rsplit_once('"'))
        .is_some_and(|(object, key)| {
            VERSION_PARAMS.contains(&key)
                && object
                    .rfind(['{', '}'])
                    .is_some_and(|brace| object[..=brace].ends_with("\"params\":{"))
        })
}

/// `1.20.1`, `mc1.21` ou `26.2`: versão do Minecraft (um endereço tem quatro partes).
fn is_minecraft_version(word: &str) -> bool {
    let parts: Vec<&str> = word.strip_prefix("mc").unwrap_or(word).split('.').collect();
    (2..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Limite de uma faixa do Maven (`[1.2.3.4,)`, `(,1.2.3.4]`, `[1.2.3.4,2)`). Com os dois lados
/// escritos e colchetes iguais (`[10.0.0.5,10.0.0.6]`) pode ser uma lista de endereços: não conta.
fn is_range_bound(text: &str, start: usize, end: usize) -> bool {
    let inside = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '_' | ',');
    let left = text[..start].trim_end_matches(inside);
    let right = text[end..].trim_start_matches(inside);
    let Some((low, high)) = text[left.len()..text.len() - right.len()].split_once(',') else {
        return false;
    };
    if high.contains(',') {
        return false;
    }
    match (left.chars().next_back(), right.chars().next()) {
        (Some('['), Some(')')) | (Some('('), Some(']')) => true,
        (Some('('), Some(')')) => low.is_empty() || high.is_empty(),
        _ => false,
    }
}

/// Quatro números que os vizinhos, ou as versões conhecidas, mostram ser uma versão. As exceções
/// são estreitas de propósito: na dúvida (`host-10.0.0.5`), é um endereço.
fn is_version_by_context(
    text: &str,
    start: usize,
    end: usize,
    address: Ipv4Addr,
    known: Option<&KnownVersions>,
) -> bool {
    let (before, after) = (&text[..start], &text[end..]);
    let compared = before.strip_suffix('=').is_some_and(|before| {
        before.ends_with('<') || (before.ends_with('>') && !ends_with_marker(before))
    });
    if compared || is_range_bound(text, start, end) {
        return true;
    }
    if in_version_param(text, start) {
        return !is_address_by_context(text, start, end);
    }
    if [".jar", ".zip"].iter().any(|extension| {
        after
            .strip_prefix(extension)
            .is_some_and(|rest| !rest.starts_with(is_word_char))
    }) {
        return true;
    }
    if let Some(rest) = after.strip_prefix('+')
        && rest.starts_with(|c: char| c.is_ascii_alphanumeric())
    {
        return true;
    }
    if let Some(rest) = after.strip_prefix('-') {
        let end = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let word = rest[..end].to_ascii_lowercase();
        if LOADER_WORDS.contains(&word.as_str()) || RELEASE_WORDS.contains(&word.as_str()) {
            return true;
        }
    }
    let bare = !is_address_by_context(text, start, end);
    if bare && known.is_some_and(|known| known.pack == Some(address)) {
        return true;
    }
    // O loader também vem separado por espaço (`neoforge 26.2.0.88`), como o Warden escreve. Quem
    // escreve o endereço de um servidor também põe "Forge" antes: com as versões informadas, só
    // fica o que é da linha de uma delas.
    let spaced =
        before.ends_with(' ') && bare && known.is_none_or(|known| known.is_loader_line(address));
    let Some(before) = before
        .strip_suffix(['-', '_', '+'])
        .or_else(|| before.strip_suffix(' ').filter(|_| spaced))
    else {
        return false;
    };
    let rest = before.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '.');
    let word = before[rest.len()..].to_ascii_lowercase();
    LOADER_WORDS.contains(&word.as_str()) || (!spaced && is_minecraft_version(&word))
}

/// `/10.0.0.5`, `ana@10.0.0.5` e `10.0.0.5:25565` são endereços até onde se esperam versões.
fn is_address_by_context(text: &str, start: usize, end: usize) -> bool {
    text[..start].ends_with(['/', '@'])
        || text[end..]
            .strip_prefix(':')
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

fn ip_spans(
    text: &str,
    four_numbers: FourNumbers,
    known: Option<&KnownVersions>,
    out: &mut Vec<Span>,
) {
    for found in IPV4.find_iter(text) {
        let (before, after, after2) = neighbors(text, found.start(), found.end());
        // "1.2.3.4.5" e "v1.2.3.4" são versões, não endereços.
        if before.is_some_and(|c| c == '.' || c.is_alphanumeric())
            || (after == Some('.') && after2.is_some_and(|c| c.is_ascii_digit()))
        {
            continue;
        }
        if let Ok(address) = found.as_str().parse::<Ipv4Addr>()
            && !address.is_loopback()
            && !address.is_unspecified()
            && match four_numbers {
                FourNumbers::Address => {
                    !is_version_by_context(text, found.start(), found.end(), address, known)
                }
                FourNumbers::Version => is_address_by_context(text, found.start(), found.end()),
            }
        {
            out.push(Span {
                start: found.start(),
                end: found.end(),
                placeholder: Placeholder::Ip,
            });
        }
    }
    for found in IPV6.find_iter(text) {
        let candidate = found.as_str();
        if candidate.matches(':').count() < 2 {
            continue;
        }
        let (before, after, _) = neighbors(text, found.start(), found.end());
        let address = candidate.split('%').next().unwrap_or(candidate);
        let with_port = is_full_ipv6(address) && starts_with_port(&text[found.end()..]);
        // `Classe::método`, `JavaThread::run()`: letras coladas não são endereço.
        if before.is_some_and(|c| c.is_alphanumeric() || c == ':' || c == '_' || c == '.')
            || (after.is_some_and(|c| c.is_alphanumeric() || c == ':' || c == '_') && !with_port)
        {
            continue;
        }
        if let Ok(parsed) = address.parse::<Ipv6Addr>()
            && !parsed.is_loopback()
            && !parsed.is_unspecified()
        {
            out.push(Span {
                start: found.start(),
                end: found.end(),
                placeholder: Placeholder::Ip,
            });
        }
    }
}

/// Junta trechos sobrepostos e monta o texto.
fn apply(text: &str, mut spans: Vec<Span>) -> Redacted {
    spans.sort_by_key(|span| (span.start, std::cmp::Reverse(span.end)));
    // Cada trecho juntado guarda o tamanho do maior trecho original: ele dá o nome ao todo
    // ("mariazinha" é o jogador, mesmo contendo o usuário "maria"); no empate, o mais forte.
    let mut merged: Vec<(Span, usize)> = Vec::new();
    for span in spans {
        if span.start >= span.end {
            continue;
        }
        let length = span.end - span.start;
        match merged.last_mut() {
            Some((last, best)) if span.start < last.end => {
                last.end = last.end.max(span.end);
                if length > *best
                    || (length == *best
                        && span.placeholder.strength() > last.placeholder.strength())
                {
                    last.placeholder = span.placeholder;
                    *best = length;
                }
            }
            _ => merged.push((span, length)),
        }
    }
    let mut output = String::with_capacity(text.len());
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    let mut position = 0;
    for (span, _) in merged {
        output.push_str(&text[position..span.start]);
        output.push_str(span.placeholder.text());
        *counts
            .entry(span.placeholder.text().to_owned())
            .or_default() += 1;
        position = span.end;
    }
    output.push_str(&text[position..]);
    Redacted {
        text: output,
        counts,
    }
}

impl Redactor {
    /// Monta o redator.
    #[must_use]
    pub fn new(profile: RedactionProfile) -> Self {
        Self {
            profile,
            finders: Arc::default(),
        }
    }

    /// Redator que conhece a versão do pack e a do loader dele (vazias ou `None` quando não há ou
    /// não foi possível ler). Use em tudo o que sai do computador: depois do nome do loader e um
    /// espaço (`Forge 203.0.113.7`), quatro números passam a ser um endereço, a não ser que sejam
    /// da mesma linha da versão do loader (os dois primeiros números iguais) ou de uma que o texto
    /// escreve colada ao nome dele (`neoforge-26.2.0.88.jar`). A versão do pack fica em qualquer
    /// lugar. Com porta, barra ou arroba é sempre um endereço.
    #[must_use]
    pub fn with_known_versions(mut self, pack: &str, loader: Option<&str>) -> Self {
        let mut known = KnownVersions {
            pack: four_numbers_of(pack),
            ..KnownVersions::default()
        };
        if let Some(version) = loader.and_then(four_numbers_of) {
            known.add_loader(version);
        }
        self.profile.versions = Some(known);
        self
    }

    /// Redator que também conhece as versões do loader que `texts` escrevem (nenhum nome é
    /// aprendido). Serve para redigir linha por linha um texto lido inteiro. Sem versões
    /// informadas ([`Redactor::with_known_versions`]), nada muda.
    #[must_use]
    pub fn learning_versions_from<'a>(&self, texts: impl IntoIterator<Item = &'a str>) -> Self {
        let mut learned = self.clone();
        if let Some(known) = &mut learned.profile.versions {
            for text in texts {
                known.learn(text);
            }
        }
        learned
    }

    /// Nomes e UUIDs que o próprio texto revela (caminhos, `Setting user:`, `--uuid`…), e as
    /// versões do loader, quando quem redige informou as do pack.
    fn discover(&self, text: &str) -> RedactionProfile {
        let mut found = self.profile.clone();
        for captures in USER_PATH.captures_iter(text) {
            if let Some(name) = captures.name("name") {
                let name = name.as_str().trim();
                if !is_shared_profile(name) {
                    found = found.with_username(name);
                    if let Some(decoded) = percent_decoded(name) {
                        found = found.with_username(&decoded);
                    }
                }
            }
        }
        for captures in USER_PROPERTY.captures_iter(text) {
            if let Some(name) = captures.name("name") {
                found = found.with_username(name.as_str());
            }
        }
        for captures in PLAYER_SIGNALS.captures_iter(text) {
            if let Some(name) = ["a", "b", "c", "d", "e"]
                .iter()
                .find_map(|group| captures.name(group))
            {
                let name = name.as_str();
                if !name.starts_with('<') && !name.starts_with("${") {
                    found = found.with_player(name);
                }
            }
        }
        for captures in UUID_SIGNALS.captures_iter(text) {
            if let Some(uuid) = captures.name("uuid") {
                found = found.with_player_uuid(uuid.as_str());
            }
        }
        for captures in COMPUTER_SIGNALS.captures_iter(text) {
            if let Some(name) = captures.name("name") {
                found = found.with_computer_name(name.as_str());
            }
        }
        if let Some(known) = &mut found.versions {
            known.learn(text);
        }
        found
    }

    /// Redator que também conhece os nomes e UUIDs que `text` revela. Serve para redigir em
    /// pedaços um texto maior (o relato de problema, UI-02) sem perder um nome que só aparece
    /// num pedaço que nem chega a sair (uma linha antiga cortada do registro).
    #[must_use]
    pub fn learning_from(&self, text: &str) -> Self {
        Self {
            profile: self.discover(text),
            finders: Arc::clone(&self.finders),
        }
    }

    /// Redator que também conhece `names`.
    #[must_use]
    pub fn knowing(&self, names: &LearnedNames) -> Self {
        let mut profile = self.profile.clone();
        for name in &names.usernames {
            profile = profile.with_username(name);
        }
        for name in &names.players {
            profile = profile.with_player(name);
        }
        for uuid in &names.player_uuids {
            profile = profile.with_player_uuid(uuid);
        }
        for name in &names.computers {
            profile = profile.with_computer_name(name);
        }
        Self {
            profile,
            finders: Arc::clone(&self.finders),
        }
    }

    /// Redige o texto. Nunca falha: entrada qualquer, saída sem os dados da tabela.
    #[must_use]
    pub fn redact(&self, text: &str) -> Redacted {
        self.redact_as(text, FourNumbers::Address)
    }

    /// [`Redactor::redact`] para textos que trazem versões (a versão do loader, a lista de mods):
    /// `15.20.0.106` fica, e só some o que tem forma de endereço (`/10.0.0.5`, `10.0.0.5:25565`).
    /// As outras regras não mudam. Nunca use em texto livre, como um log.
    #[must_use]
    pub fn redact_keeping_versions(&self, text: &str) -> Redacted {
        self.redact_as(text, FourNumbers::Version)
    }

    fn redact_as(&self, text: &str, four_numbers: FourNumbers) -> Redacted {
        apply(text, self.spans(text, four_numbers))
    }

    /// Os trechos a trocar, na ordem das regras (podem se sobrepor).
    fn spans(&self, text: &str, four_numbers: FourNumbers) -> Vec<Span> {
        let profile = self.discover(text);
        let mut spans = Vec::new();

        // Segredos.
        let secrets: Vec<String> = profile
            .secrets
            .iter()
            .map(|secret| secret.expose_secret().trim().to_owned())
            .collect();
        exact_spans(text, &secrets, &mut spans);
        secret_shape_spans(text, &mut spans);
        for regex in [&SECRET_VALUES, &AUTHORIZATION] {
            group_spans(regex, &VALUE_GROUPS, text, &Placeholder::Secret, &mut spans);
        }
        secret_line_spans(text, &mut spans);
        group_spans(
            &LAUNCH_SECRETS,
            &["value"],
            text,
            &Placeholder::Secret,
            &mut spans,
        );

        // E-mails e endereços.
        match_spans(&EMAIL, text, &Placeholder::Email, &mut spans);
        ip_spans(text, four_numbers, profile.versions.as_ref(), &mut spans);

        // Usuário do sistema.
        user_path_spans(text, &mut spans);
        match_spans(&WINDOWS_SID, text, &Placeholder::User, &mut spans);
        let usernames: Vec<String> = profile
            .usernames
            .iter()
            .filter(|name| !is_shared_profile(name))
            .flat_map(|name| name_variants(name))
            .collect();
        literal_spans(
            &self.finders,
            text,
            &usernames,
            &Placeholder::User,
            &mut spans,
        );

        // Jogador e UUID (os UUIDs do jogo offline saem do nome).
        let players: Vec<String> = profile
            .players
            .iter()
            .flat_map(|name| name_variants(name))
            .collect();
        literal_spans(
            &self.finders,
            text,
            &players,
            &Placeholder::Player,
            &mut spans,
        );
        let known_uuids = || {
            let declared = profile.player_uuids.iter();
            declared
                .filter_map(|uuid| parse_uuid(uuid.as_bytes()))
                .chain(
                    profile
                        .players
                        .iter()
                        .flat_map(|player| launcher_uuids(player)),
                )
                .collect()
        };
        uuid_spans(text, known_uuids, &mut spans);

        // Computador.
        let computers: Vec<String> = profile
            .computers
            .iter()
            .flat_map(|name| name_variants(name))
            .collect();
        literal_spans(
            &self.finders,
            text,
            &computers,
            &Placeholder::Computer,
            &mut spans,
        );
        match_spans(&DEFAULT_COMPUTER, text, &Placeholder::Computer, &mut spans);
        unc_server_spans(text, &mut spans);

        // Regras extras.
        for rule in &profile.rules {
            match &rule.kind {
                ExtraKind::Pattern(regex) => {
                    match_spans(regex, text, &rule.placeholder, &mut spans);
                }
                ExtraKind::Literal(literal) => {
                    literal_spans(
                        &self.finders,
                        text,
                        &name_variants(literal),
                        &rule.placeholder,
                        &mut spans,
                    );
                }
            }
        }

        spans
    }

    /// Redige um texto que pode já ter saído redigido: os marcadores de texto fixo ficam como
    /// estão, e as regras olham o texto inteiro, com o que há em volta de cada um. Com
    /// [`Redactor::redact`], um jogador chamado `jogador` transformaria `<jogador>` em
    /// `<<jogador>>`, com mais uma camada a cada vez.
    #[must_use]
    pub fn redact_again(&self, text: &str) -> String {
        let mut spans = self.spans(text, FourNumbers::Address);
        keep_markers(text, &mut spans);
        apply(text, spans).text
    }

    /// As linhas de `text` que `wanted` escolhe (contadas do zero, como em [`str::lines`]), com o
    /// número de cada uma. Cada linha esconde o que o texto inteiro mostra ser um segredo ou um nome
    /// (a senha na linha de baixo da chave) e também tudo o que ela esconderia sozinha: há regras que
    /// passam da quebra de linha, e no texto inteiro o nome de uma chave pode ser tomado pelo valor
    /// da linha de cima. A linha sozinha só conhece as versões deste redator; para valerem as que o
    /// texto escreve, use antes [`Redactor::learning_versions_from`].
    #[must_use]
    pub fn redact_lines(&self, text: &str, wanted: impl Fn(usize) -> bool) -> Vec<(usize, String)> {
        let mut lines: Vec<OutputLine<'_>> = output_lines(text)
            .filter(|line| wanted(line.index))
            .map(|line| OutputLine {
                spans: self.spans(line.text, FourNumbers::Address),
                ..line
            })
            .collect();
        for span in self.spans(text, FourNumbers::Address) {
            // As linhas estão em ordem: pula as que terminam antes do trecho.
            let first = lines.partition_point(|line| line.end() <= span.start);
            let touched = lines.iter_mut().skip(first);
            for line in touched.take_while(|line| line.start < span.end) {
                line.spans.push(Span {
                    start: span.start.max(line.start) - line.start,
                    end: span.end.min(line.end()) - line.start,
                    placeholder: span.placeholder.clone(),
                });
            }
        }
        lines
            .into_iter()
            .map(|line| (line.index, apply(line.text, line.spans).text))
            .collect()
    }
}

/// Uma linha que [`Redactor::redact_lines`] devolve: onde ela começa no texto e o que some nela.
struct OutputLine<'a> {
    index: usize,
    start: usize,
    text: &'a str,
    /// Trechos contados do começo da linha.
    spans: Vec<Span>,
}

impl OutputLine<'_> {
    /// Onde a linha termina no texto, sem a quebra.
    fn end(&self) -> usize {
        self.start + self.text.len()
    }
}

/// As linhas de [`str::lines`] com a posição de cada uma, ainda sem nada a esconder.
fn output_lines(text: &str) -> impl Iterator<Item = OutputLine<'_>> {
    let mut next = 0;
    text.split_inclusive('\n')
        .enumerate()
        .map(move |(index, line)| {
            let start = next;
            next += line.len();
            // Sem o `\n`, um `\r` no fim do texto é da linha.
            let text = line
                .strip_suffix('\n')
                .map_or(line, |line| line.strip_suffix('\r').unwrap_or(line));
            OutputLine {
                index,
                start,
                text,
                spans: Vec::new(),
            }
        })
}

/// Valores exatos (chaves do cofre): diferenciam maiúsculas e casam em qualquer lugar.
fn exact_spans(text: &str, values: &[String], out: &mut Vec<Span>) {
    for value in values {
        if value.is_empty() {
            continue;
        }
        let mut position = 0;
        while let Some(offset) = text[position..].find(value.as_str()) {
            let start = position + offset;
            out.push(Span {
                start,
                end: start + value.len(),
                placeholder: Placeholder::Secret,
            });
            position = start + text[start..].chars().next().map_or(1, char::len_utf8);
            if position >= text.len() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> RedactionProfile {
        RedactionProfile::new()
    }

    /// Segredos inventados, lidos de `tests/fixtures/redacao/segredos.toml` em tempo de
    /// execução: embutidos no executável de testes, disparavam a heurística do antivírus.
    fn fixture(name: &str) -> String {
        fixtures()[name]
            .as_str()
            .expect("texto na fixture")
            .to_owned()
    }

    fn fixtures() -> toml::Table {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("redacao")
            .join("segredos.toml");
        let text = std::fs::read_to_string(&path).expect("fixture de redação");
        toml::from_str(&text).expect("fixture de redação válida")
    }

    fn clean(text: &str, profile: &RedactionProfile) -> String {
        redact(text, profile).text
    }

    #[test]
    fn ca_t14_04_caminho_jogador_ip_e_chave_somem() {
        let profile = profile()
            .with_username("Maria")
            .with_player("Steve_BR")
            .with_secret(&SecretString::from(fixture("chave_curseforge")));
        let key = fixture("chave_curseforge");
        let log = fixture("log_ca_t14_04").replace("{chave}", &key);
        let redacted = redact(&log, &profile);
        for secret in [
            "Maria",
            "Steve_BR",
            "192.168.0.15",
            &key[..7],
            "abcdefghijklmnopqrstuvwxyz",
        ] {
            assert!(
                !redacted.text.contains(secret),
                "{secret} sobrou: {}",
                redacted.text
            );
        }
        assert!(redacted.text.contains("C:\\Users\\<usuário>\\AppData"));
        assert!(redacted.text.contains("Setting user: <jogador>"));
        assert!(redacted.text.contains("<jogador>[/<ip>:51234]"));
        assert_eq!(redacted.counts["<usuário>"], 1);
        assert_eq!(redacted.counts["<jogador>"], 2);
        assert_eq!(redacted.counts["<ip>"], 1);
        assert_eq!(redacted.counts["<segredo>"], 1);
    }

    #[test]
    fn caminhos_dificeis() {
        let cases = [
            ("C:\\Users\\Maria José\\AppData", "Maria José"),
            ("C:/Users/Ana/Documents/x", "Ana"),
            ("\\\\?\\C:\\Users\\joão.silva\\x", "joão.silva"),
            ("C:\\\\Users\\\\pedro\\\\.minecraft", "pedro"),
            ("file:///C:/Users/Lu%C3%ADs/x", "Lu%C3%ADs"),
            (
                "Source=file:/C:/Users/Jo%C3%A3o%20Silva/AppData/x.jar",
                "Jo%C3%A3o%20Silva",
            ),
            ("file:/C:/Users/João%20Silva/x", "João%20Silva"),
            ("C:%5CUsers%5Cbeto%5Cx", "beto"),
            ("/home/carla/.local/share/x", "carla"),
            ("/Users/dani/Library/x", "dani"),
            ("D:\\Users\\MARIAJ~1\\x", "MARIAJ~1"),
            ("C:\\Documents and Settings\\velho\\x", "velho"),
            ("C:\\Users\\Ana\\OneDrive - Contoso\\Documentos\\x", "Ana"),
            ("\\\\wsl$\\Ubuntu\\home\\linuxuser\\x", "linuxuser"),
            ("-Duser.home=C:\\Users\\zeca", "zeca"),
        ];
        for (text, secret) in cases {
            assert_eq!(
                clean(text, &profile()),
                text.replace(secret, "<usuário>"),
                "{text}"
            );
        }
        // Pastas compartilhadas não são de ninguém.
        for shared in ["C:\\Users\\Public\\Desktop", "file:/C:/Users/All%20Users/x"] {
            assert_eq!(clean(shared, &profile()), shared);
        }
    }

    /// diag-saude-console-redacao-1: de `João%20Silva` só sumia o primeiro nome.
    #[test]
    fn nome_codificado_em_url_some_inteiro() {
        let known = profile().with_username("João Silva");
        for form in [
            "João%20Silva",
            "Jo%C3%A3o%20Silva",
            "Jo%c3%a3o%20Silva",
            "Joa%CC%83o%20Silva",
            "Jo%C3%A3o Silva",
        ] {
            // Fora do caminho da pasta de usuário, quem reconhece é o nome do perfil.
            assert_eq!(
                clean(&format!("cache/{form}/x"), &known),
                "cache/<usuário>/x"
            );
        }
        // O nome aprendido no caminho codificado vale para o resto do texto.
        assert_eq!(
            clean(
                "file:/C:/Users/Jo%C3%A3o%20Silva/x e joão silva",
                &profile()
            ),
            "file:/C:/Users/<usuário>/x e <usuário>"
        );
    }

    #[test]
    fn nome_descoberto_no_caminho_some_do_resto_do_texto() {
        let output = clean(
            "Loading C:\\Users\\Fernanda\\x\nBem-vinda, fernanda! FERNANDA e FernandaGamer",
            &profile(),
        );
        assert!(!output.to_lowercase().contains("fernanda"), "{output}");
    }

    #[test]
    fn redator_que_aprende_com_outro_texto() {
        let redactor = Redactor::new(RedactionProfile::new());
        // O nome só aparece no caminho de uma linha que não vai ser redigida junto.
        let learned = redactor.learning_from(r"lendo C:\Users\Mariazinha\pack");
        assert_eq!(
            learned.redact("Mariazinha abriu o pack").text,
            "<usuário> abriu o pack"
        );
        assert_eq!(
            redactor.redact("Mariazinha abriu o pack").text,
            "Mariazinha abriu o pack"
        );
    }

    #[test]
    fn variantes_de_acento_e_codificacao() {
        let profile = profile().with_username("José");
        for form in [
            "José",
            "JOSÉ",
            "Jose\u{301}",
            "JosÃ©",
            "Jos‚",
            "Jos?",
            "Jose",
        ] {
            let output = clean(&format!("usuário {form} entrou"), &profile);
            assert!(output.contains("<usuário>"), "{form} → {output}");
        }
    }

    #[test]
    fn nome_curto_so_como_palavra() {
        let profile = profile().with_username("Bo").with_player("Lu");
        assert_eq!(
            clean("Bo entrou; Bob e lua ficam; lu.", &profile),
            "<usuário> entrou; Bob e lua ficam; <jogador>."
        );
        // Nome longo some até dentro de outra palavra (achado do spike S-R5-3).
        let output = clean(
            "WARN StatusConsoleListener",
            &RedactionProfile::new().with_username("nsole"),
        );
        assert_eq!(output, "WARN StatusCo<usuário>Listener");
    }

    #[test]
    fn jogador_e_uuid_do_proprio_log() {
        let text = fixture("log_jogador");
        let output = clean(&text, &profile());
        assert!(!output.to_lowercase().contains("kiko123"), "{output}");
        assert!(!output.contains("0f1e2d3c"), "{output}");
        assert!(!output.contains("abc.def"), "{output}");
    }

    #[test]
    fn uuid_offline_calculado() {
        // UUID offline real de "WardenTest" (UUID.nameUUIDFromBytes do Java).
        let uuid = offline_uuid("WardenTest");
        assert_eq!(uuid.len(), 36);
        assert_eq!(&uuid[14..15], "3");
        let output = clean(
            &format!("uuid {uuid} e {}", uuid.replace('-', "").to_uppercase()),
            &profile().with_player("WardenTest"),
        );
        assert_eq!(output, "uuid <uuid> e <uuid>");
        // Conferido com o Java: UUID.nameUUIDFromBytes("OfflinePlayer:Notch".getBytes(UTF_8)).
        assert_eq!(
            offline_uuid("Notch"),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
    }

    /// Um log de servidor com três mil jogadores: a busca por uma expressão só deixava de compilar
    /// e nenhum UUID sumia (revisão da ADR-0350).
    #[test]
    fn uuids_somem_com_milhares_de_jogadores() {
        let real = |id: u32| format!("{id:08x}-1234-4abc-8def-{:012x}", u64::from(id) * 7919);
        let mut log = String::new();
        for id in 0..3000_u32 {
            let (name, uuid) = (format!("Jog{id}dor"), real(id));
            writeln!(log, "UUID of player {name} is {uuid}").unwrap();
            writeln!(log, "a/{}.dat", uuid.replace('-', "").to_uppercase()).unwrap();
            for uuid in launcher_uuids(&name) {
                writeln!(log, "b/{}.dat", dashed_uuid(&format!("{uuid:032x}"))).unwrap();
            }
        }
        let output = clean(&log, &RedactionProfile::new());
        assert_eq!(output.matches("<uuid>").count(), 5 * 3000);
        let shaped = UUID_CHARS.find(&output).map(|found| found.as_str());
        assert_eq!(shaped, None, "sobrou um UUID");
    }

    #[test]
    fn uuid_colado_em_outro_texto() {
        let uuid = offline_uuid("WardenTest");
        let compact = uuid.replace('-', "");
        let profile = profile().with_player("WardenTest");
        for (text, expected) in [
            (format!("ab{compact}cd"), "ab<uuid>cd"),
            (format!("--{uuid}--"), "--<uuid>--"),
            (format!("{uuid}{compact}"), "<uuid><uuid>"),
            (format!("é{uuid}é"), "é<uuid>é"),
        ] {
            assert_eq!(clean(&text, &profile), expected);
        }
        // Outro UUID e um com os hífens fora do lugar não são o do jogador.
        let moved = format!("{}-{}", &compact[..16], &compact[16..]);
        for text in ["6c5aa2b1-c084-39d7-99a8-edc5b372e5f0", &moved] {
            assert_eq!(clean(text, &profile), text);
        }
    }

    #[test]
    fn computador() {
        let profile = RedactionProfile::from_env_vars(|name| match name {
            "COMPUTERNAME" => Some("PC-DA-SALA".to_owned()),
            "USERNAME" => Some("rafa".to_owned()),
            "USERPROFILE" => Some("C:\\Users\\rafael.l\\".to_owned()),
            _ => None,
        });
        let output = clean(
            "Host PC-DA-SALA, pc-da-sala; DESKTOP-AB12CD3; \\\\SERVIDOR1\\share; COMPUTERNAME=OUTRO-PC; rafa e rafael.l",
            &profile,
        );
        for secret in [
            "PC-DA-SALA",
            "pc-da-sala",
            "DESKTOP-AB12CD3",
            "SERVIDOR1",
            "OUTRO-PC",
            "rafa",
            "rafael.l",
        ] {
            assert!(!output.contains(secret), "{secret} → {output}");
        }
        assert!(format!("{profile:?}").contains("usernames: 2"));
    }

    /// diag-saude-console-redacao-5: as barras duplas de um caminho no meio do texto não são o
    /// começo de um caminho de rede, e nome de servidor tem ponto e sublinhado.
    #[test]
    fn servidor_de_rede_so_no_comeco_do_caminho() {
        for (text, expected) in [
            (r"\\nas_da_maria\mods", r"\\<computador>\mods"),
            (
                r"em \\SERVIDOR1\share hoje",
                r"em \\<computador>\share hoje",
            ),
            (r"file:\\srv\x", r"file:\\<computador>\x"),
            (
                r#"{"pasta":"\\\\NAS.casa.local\\mods"}"#,
                r#"{"pasta":"\\\\<computador>\\mods"}"#,
            ),
        ] {
            assert_eq!(clean(text, &profile()), expected);
        }
        for same in [
            r#""D:\\Games\\Warden\\instances\\vale\\mods\\x.jar""#,
            r"\\wsl$\Ubuntu\opt\x",
            r"\\wsl.localhost\Ubuntu\opt\x",
            r"\\?\D:\Games\x",
        ] {
            assert_eq!(clean(same, &profile()), same);
        }
    }

    #[test]
    fn enderecos_ip() {
        let output = clean(
            "a 10.0.0.5 b 127.0.0.1 c 0.0.0.0 d [2001:db8::1]:25565 e ::1 f fe80::1%eth0 g 1.20.1.2.3 h v1.2.3.4 i 300.1.1.1",
            &profile(),
        );
        assert_eq!(
            output,
            "a <ip> b 127.0.0.1 c 0.0.0.0 d [<ip>]:25565 e ::1 f <ip> g 1.20.1.2.3 h v1.2.3.4 i 300.1.1.1"
        );
        // O Java 8 escreve o IPv6 sem colchetes e sem abreviar (diag-saude-console-redacao-3).
        for (text, expected) in [
            (
                "Steve[/2804:14c:65a1:4f2b:9c3e:aaaa:bbbb:1a2b:51234] saiu",
                "Steve[/<ip>:51234] saiu",
            ),
            ("/fe80:0:0:0:1:2:3:4%eth0:5000", "/<ip>:5000"),
            ("/0:0:0:0:0:0:0:1:5000", "/0:0:0:0:0:0:0:1:5000"),
            // Dez grupos, ou porta com letra, não são endereço.
            ("1:2:3:4:5:6:7:8:9:10", "1:2:3:4:5:6:7:8:9:10"),
            ("1:2:3:4:5:6:7:8:9z", "1:2:3:4:5:6:7:8:9z"),
        ] {
            assert_eq!(clean(text, &profile()), expected);
        }
        // Não confunde com código.
        for code in [
            "JavaThread::run()",
            "Foo::bar",
            "12:34:56.789",
            "00:1A:2B:3C:4D:5E",
        ] {
            assert_eq!(clean(code, &profile()), code);
        }
    }

    /// diag-saude-console-redacao-5: depois da primeira redação, o `>` do marcador valia como
    /// começo de caminho e a pasta seguinte virava `<computador>`.
    #[test]
    fn redigir_de_novo_nao_troca_as_pastas_do_caminho() {
        let redactor = Redactor::new(profile());
        for same in [
            r"C:\\Users\\<usuário>\\AppData\\Roaming\\x.jar",
            r"C:\Users\<usuário>\AppData\Roaming\x.jar",
            r"\\<computador>\mods\x.jar",
            r"\\\\<computador>\\mods\\x.jar",
        ] {
            assert_eq!(redactor.redact(same).text, same);
            assert_eq!(redactor.redact_again(same), same);
        }
        // Outro caminho de rede no mesmo texto continua sumindo.
        assert_eq!(
            redactor.redact_again(r"<usuário>\\AppData\\x em \\srv\share"),
            r"<usuário>\\AppData\\x em \\<computador>\share"
        );
    }

    /// diag-saude-console-redacao-2: JEI e NeoForge usam versões de quatro números.
    #[test]
    fn versao_de_quatro_numeros_com_contexto_de_versao_fica() {
        for same in [
            "jei-1.20.1-forge-15.20.0.106.jar",
            "jei_15.20.0.106.jar.disabled",
            "neoforge-26.2.0.88",
            "mc1.21.1-19.21.0.247",
            "26.2.0.88-beta",
            "15.20.0.106+build.3",
            "[19.21.0.247,)",
            "(,19.21.0.247]",
            "[15.20.0.106,16)",
            ">=15.20.0.106",
            "Minecraft 26.2, neoforge 26.2.0.88",
            "NeoForge 26.2.0.88, Java 25",
            // Os parâmetros de versão de um achado, em JSON.
            r#"{"rule":"X","params":{"actual":"15.20.0.106","found":"1.2.3.4 (jei)"},"items":[]}"#,
            r#"{"params":{"file":"<usuário>","range":"15.20.0.110 or above"}}"#,
        ] {
            assert_eq!(clean(same, &profile()), same);
            assert_eq!(Redactor::new(profile()).redact_again(same), same);
        }
        // Na dúvida, é endereço.
        for (text, expected) in [
            ("/192.168.0.15:51234", "/<ip>:51234"),
            ("conectar 192.168.0.10", "conectar <ip>"),
            ("[/10.0.0.5:1234]", "[/<ip>:1234]"),
            ("host-10.0.0.5", "host-<ip>"),
            ("10.0.0.5-ana", "<ip>-ana"),
            ("10.0.0.1-10.0.0.9", "<ip>-<ip>"),
            ("[10.0.0.5]", "[<ip>]"),
            ("[10.0.0.5,10.0.0.6]", "[<ip>,<ip>]"),
            ("(10.0.0.5,10.0.0.6)", "(<ip>,<ip>)"),
            ("<host>10.0.0.5</host>", "<host><ip></host>"),
            ("<usuário>=10.0.0.5", "<usuário>=<ip>"),
            ("neoforge 10.0.0.5:25565", "neoforge <ip>:25565"),
            ("minhaforge 10.0.0.5", "minhaforge <ip>"),
            ("1.20.1 10.0.0.5", "1.20.1 <ip>"),
            (
                r#"{"params":{"actual":"/10.0.0.5:25565","line":"10.0.0.5"}}"#,
                r#"{"params":{"actual":"/<ip>:25565","line":"<ip>"}}"#,
            ),
            // As mesmas chaves fora dos parâmetros de um achado.
            (r#"{"found":"10.0.0.5"}"#, r#"{"found":"<ip>"}"#),
            (
                r#"{"params":{"x":"y"},"found":"10.0.0.5"}"#,
                r#"{"params":{"x":"y"},"found":"<ip>"}"#,
            ),
        ] {
            assert_eq!(clean(text, &profile()), expected);
            assert_eq!(Redactor::new(profile()).redact_again(text), expected);
        }
    }

    #[test]
    fn emails_e_segredos() {
        let github = fixture("github");
        let github_fine = fixture("github_fino");
        let google = fixture("google");
        let jwt = fixture("jwt");
        let bearer = fixture("bearer");
        let openai = fixture("openai");
        let anthropic = fixture("anthropic");
        let text = fixture("log_segredos")
            // Texto corrido: numa linha que a chave abre, o valor com espaço vai até o fim dela.
            .replace("token=abc123XYZ", "/?token=abc123XYZ")
            .replace("{openai}", &openai)
            .replace("{anthropic}", &anthropic)
            .replace("{bearer}", &bearer)
            .replace("{github_fino}", &github_fine)
            .replace("{github}", &github)
            .replace("{google}", &google)
            .replace("{jwt}", &jwt)
            .replace("{sessao}", &fixture("sessao"));
        let output = clean(&text, &profile());
        for secret in [
            "maria.silva",
            "abc123XYZ",
            &bearer[..10],
            &github[..8],
            &github_fine[..13],
            &google[..8],
            &fixture("sessao"),
            &jwt[jwt.len() - 10..],
            "1234567890abcdef",
            &openai[8..],
            &anthropic[13..],
        ] {
            assert!(!output.contains(secret), "{secret} → {output}");
        }
        assert!(output.contains("<email>"));
        assert!(output.contains("token=<segredo>&x=1"));
    }

    /// W-08-2 achado 2: `_` conta como letra para o `\b`, e a chave saía inteira. Só a chave é
    /// trocada. Chaves FALSAS, montadas aqui.
    #[test]
    fn chave_com_underline_colado_antes_some() {
        let run = |length: usize| "a1B2c3D4".chars().cycle().take(length).collect::<String>();
        let key = |prefix: &[&str], body: String| format!("{}{body}", prefix.concat());
        let any = [
            key(&["github", "_pat_"], format!("{}_{}", run(22), run(59))),
            key(&["$2", "a$10$"], run(53)),
        ];
        let word = [
            key(&["gh", "p_"], run(36)),
            key(&["gh", "o_"], run(36)),
            key(&["AI", "za"], format!("{}_{}", run(8), run(26))),
            key(&["s", "k-"], run(48)),
            key(&["s", "k-proj-"], format!("{}_{}", run(24), run(24))),
            key(&["s", "k-ant-api03-"], format!("{}_{}", run(40), run(40))),
            format!("eyJ{}.eyJ{}.{}", run(9), run(9), run(12)),
        ];
        for secret in any.iter().chain(&word) {
            for before in [" ", " _", " __", " minha_"] {
                assert_eq!(
                    clean(&format!("use{before}{secret} aqui"), &profile()),
                    format!("use{before}<segredo> aqui")
                );
            }
        }
        // Letra colada: só o `github_pat_` e o da CurseForge somem, que o acaso não produz.
        for secret in &any {
            assert_eq!(
                clean(&format!("chave{secret}"), &profile()),
                "chave<segredo>"
            );
        }
        // Em base64 esses começos aparecem por acaso: o texto fica inteiro.
        let texture = "aB3dE5gH7jK9".repeat(200);
        for secret in &word[..3] {
            let blob = format!("{texture}{secret}{texture}");
            assert_eq!(clean(&blob, &profile()), blob);
        }
        let common = concat!(
            "task-force-reforged-unofficial-1.20.1-forge-2.4.0.jar ",
            "desk-decorations-and-furniture-fabric-1.21.1.jar ",
            "asyncdisk-optimizations_for_large_modpacks ",
            "3f7a9c1e5b2d8f4a6c0e9b7d1f3a5c8e2b4d6f8a0c2e4b6d8f0a2c4e6b8d0f2a",
        );
        assert_eq!(clean(common, &profile()), common);
    }

    /// t-seguranca-2 e diag-saude-console-redacao-4: sobrava o que vinha depois do primeiro
    /// espaço, vírgula, `;`, `&` ou colchete, e a credencial inteira depois de `Basic`.
    #[test]
    fn valor_secreto_some_inteiro() {
        let table = fixtures();
        let cases = table["valores_inteiros"].as_array().unwrap();
        let mut wrong = Vec::new();
        for case in cases {
            let field = |name: &str| case[name].as_str().unwrap();
            let output = clean(
                &field("texto").replace("{valor}", field("valor")),
                &profile(),
            );
            if output != field("limpo") {
                wrong.push(output);
            }
        }
        assert!(cases.len() >= 16);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn valor_secreto_nao_leva_o_vizinho() {
        for (text, expected) in [
            // Sem aspas, o valor termina no separador.
            ("token=abc&x=1", "token=<segredo>&x=1"),
            // Sem a aspa que fecha na mesma linha, vale a regra do valor sem aspas, até o fim dela.
            (
                "password = \"abc def\nx = \"y\"",
                "password = \"<segredo>\nx = \"y\"",
            ),
            // Chave vazia não alcança a linha de baixo.
            (
                "rcon.password=\nrcon.port=25575",
                "rcon.password=\nrcon.port=25575",
            ),
            ("password = \"\"\nx = 1", "password = \"\"\nx = 1"),
            (
                "Authorization:\r\nAccept: */*",
                "Authorization:\r\nAccept: */*",
            ),
        ] {
            assert_eq!(clean(text, &profile()), expected);
        }
    }

    #[test]
    fn chave_do_cofre_curta_e_ignorada_e_longa_some_em_qualquer_lugar() {
        let profile = profile()
            .with_secret(&SecretString::from("abc"))
            .with_secret(&SecretString::from("Xy9-chave-real"));
        assert_eq!(
            clean("abc prefixoXy9-chave-realsufixo", &profile),
            "abc prefixo<segredo>sufixo"
        );
        assert!(format!("{profile:?}").contains("secrets: 1"));
        assert!(!format!("{:?}", Redactor::new(profile)).contains("chave"));
    }

    #[test]
    fn regras_extras() {
        let rule =
            ExtraRule::pattern(r"inst-\d+", Placeholder::Custom("<instância>".into())).unwrap();
        let profile = profile().with_rule(rule).with_rule(ExtraRule::literal(
            "Meu Pack Secreto",
            Placeholder::Custom("<pack>".into()),
        ));
        let output = clean("pasta inst-42 do meu pack secreto", &profile);
        assert_eq!(output, "pasta <instância> do <pack>");
        assert!(matches!(
            ExtraRule::pattern("(", Placeholder::Secret),
            Err(DiagnosticsError::InvalidRedactionRule { .. })
        ));
        assert!(matches!(
            ExtraRule::pattern("a*", Placeholder::Secret),
            Err(DiagnosticsError::InvalidRedactionRule { .. })
        ));
        assert!(format!("{profile:?}").contains("rules: 2"));
        let debug = format!("{:?}", ExtraRule::literal("x", Placeholder::User));
        assert!(debug.contains("texto fixo") && !debug.contains("\"x\""));
    }

    /// diag-saude-console-redacao-6: a mesma busca de nomes era compilada a cada linha.
    #[test]
    fn busca_dos_nomes_compila_uma_vez_so() {
        let redactor = Redactor::new(
            profile()
                .with_username("maria")
                .with_player("Steve_BR")
                .with_computer_name("PC-DA-SALA"),
        );
        let compilations = || redactor.finders.compilations.load(Ordering::Relaxed);
        let line = "maria e Steve_BR no PC-DA-SALA";
        let expected = redactor.redact(line);
        let first = compilations();
        assert_eq!(first, 3, "usuário, jogador e computador");
        for _ in 0..1000 {
            assert_eq!(redactor.redact(line), expected);
        }
        assert_eq!(
            redactor.clone().learning_from("nada").redact(line),
            expected
        );
        assert_eq!(compilations(), first);
        let shared = |name: &str| redactor.finders.get(name.to_owned()).unwrap();
        assert!(Arc::ptr_eq(&shared("maria"), &shared("maria")));
        let first = compilations();
        // Um nome novo no texto compila a busca dele e não perde os outros.
        assert_eq!(
            redactor
                .redact(r"C:\Users\Fernanda\x: fernanda e maria")
                .text,
            r"C:\Users\<usuário>\x: <usuário> e <usuário>"
        );
        assert_eq!(compilations(), first + 1);
        // O que fica guardado são nomes: nada deles no `Debug`, e com teto.
        assert!(!format!("{redactor:?}").to_lowercase().contains("maria"));
        for number in 0..2 * MAX_FINDERS {
            let _ = redactor.redact(&format!(r"C:\Users\pessoa{number}\x"));
        }
        assert!(redactor.finders.lock().len() <= MAX_FINDERS);
    }

    #[test]
    fn trechos_sobrepostos_viram_um_so() {
        let profile = profile().with_username("maria").with_player("mariazinha");
        let output = clean("mariazinha@exemplo.com e mariazinha", &profile);
        assert_eq!(output, "<email> e <jogador>");
        let redacted = redact("sem nada pessoal", &RedactionProfile::new());
        assert_eq!(redacted.text, "sem nada pessoal");
        assert!(redacted.counts.is_empty());
    }

    #[test]
    fn marcadores() {
        for (placeholder, text) in [
            (Placeholder::User, "<usuário>"),
            (Placeholder::Player, "<jogador>"),
            (Placeholder::Uuid, "<uuid>"),
            (Placeholder::Computer, "<computador>"),
            (Placeholder::Ip, "<ip>"),
            (Placeholder::Email, "<email>"),
            (Placeholder::Secret, "<segredo>"),
            (Placeholder::Custom("<x>".into()), "<x>"),
        ] {
            assert_eq!(placeholder.text(), text);
        }
        assert_eq!(compact_uuid("nao-e-uuid"), None);
        assert_eq!(cp850_as_cp1252("Zoë"), Some("Zo‰".to_owned()));
        assert_eq!(cp850_as_cp1252("Ω"), None);
        assert!(name_variants("   ").is_empty());
    }

    /// O marcador seguinte na ordem do enum. O `match` não tem `_`: uma variante nova não compila
    /// até entrar aqui, e então o teste abaixo cobra a presença dela em `Placeholder::FIXED`.
    fn next_fixed(placeholder: &Placeholder) -> Option<Placeholder> {
        match placeholder {
            Placeholder::User => Some(Placeholder::Player),
            Placeholder::Player => Some(Placeholder::Uuid),
            Placeholder::Uuid => Some(Placeholder::Computer),
            Placeholder::Computer => Some(Placeholder::Ip),
            Placeholder::Ip => Some(Placeholder::Email),
            Placeholder::Email => Some(Placeholder::Secret),
            Placeholder::Secret | Placeholder::Custom(_) => None,
        }
    }

    #[test]
    fn redigir_de_novo_preserva_todos_os_marcadores() {
        let all: Vec<Placeholder> =
            std::iter::successors(Some(Placeholder::User), next_fixed).collect();
        assert_eq!(all, Placeholder::FIXED);
        for marker in &all {
            let marker = marker.text();
            // O nome do jogador é a palavra de dentro do próprio marcador.
            let word = marker.trim_matches(['<', '>']);
            let redactor = Redactor::new(profile().with_player(word));
            let text = format!("antes {marker} depois");
            assert_eq!(redactor.redact_again(&text), text);
        }
    }

    #[test]
    fn redigir_de_novo_limpa_o_que_ha_entre_os_marcadores() {
        let redactor = Redactor::new(profile().with_player("jogador"));
        let raw = "O jogador <jogador> e o Outro_Nome <ip> 203.0.113.77. Setting user: Outro_Nome";
        let clean = redactor.redact_again(raw);
        assert_eq!(
            clean,
            "O <jogador> <jogador> e o <jogador> <ip> <ip>. Setting user: <jogador>"
        );
        assert_eq!(redactor.redact_again(&clean), clean);
    }

    /// pa-12: numa linha de config, o que vinha depois do primeiro espaço continuava à vista.
    #[test]
    fn senha_sem_aspas_com_espaco_some_ate_o_fim_da_linha() {
        for (text, expected) in [
            (
                "password = minha senha longa\nx = 1",
                "password = <segredo>\nx = 1",
            ),
            ("S:password=a b c", "S:password=<segredo>"),
            ("    S:\"Bot Token\"=a b c", "    S:\"Bot Token\"=<segredo>"),
            ("rcon.password=a b\r\nx=1", "rcon.password=<segredo>\r\nx=1"),
            ("discord-token: a, b; [c]", "discord-token: <segredo>"),
            ("- senha: a b", "- senha: <segredo>"),
            // O comentário fica; sem espaço antes, `#` e `//` são da senha.
            (
                "password = a b # do banco",
                "password = <segredo> # do banco",
            ),
            (
                "password = a b\t// do banco",
                "password = <segredo>\t// do banco",
            ),
            ("password=#a b#c d//e", "password=<segredo>"),
            // A aspa que não fecha.
            ("password = \"a b", "password = \"<segredo>"),
        ] {
            assert_eq!(clean(text, &profile()), expected);
            assert_eq!(clean(expected, &profile()), expected, "redigir de novo");
        }
        for (text, expected) in [
            // Sem espaço no valor, e com a aspa que fecha, valem as regras de antes.
            ("token=abc&x=1", "token=<segredo>&x=1"),
            ("token=abc&x=1  ", "token=<segredo>&x=1  "),
            ("token=abc&x=1 # nota", "token=<segredo>&x=1 # nota"),
            (
                "password=\"a b\", user=\"c d\"",
                "password=\"<segredo>\", user=\"c d\"",
            ),
            // Texto corrido: a chave não abre a linha.
            (
                "GET /?token=abc&x=1 em 30 ms",
                "GET /?token=<segredo>&x=1 em 30 ms",
            ),
            (
                "[main/INFO]: password=abc recusada",
                "[main/INFO]: password=<segredo> recusada",
            ),
        ] {
            assert_eq!(clean(text, &profile()), expected);
        }
    }

    /// pa-13: a chave terminava a linha e a senha, na de baixo, ficava à vista.
    #[test]
    fn senha_na_linha_de_baixo_some() {
        for (text, expected) in [
            (
                "password:\n  minhasenha\nporta: 1",
                "password:\n  <segredo>\nporta: 1",
            ),
            (
                "rcon.password=\r\n\r\n\tminha senha\r\nx=1",
                "rcon.password=\r\n\r\n\t<segredo>\r\nx=1",
            ),
            (
                "bot:\n  token: # do Discord\n    # nota\n    \"a: b\"\n  porta: 1",
                "bot:\n  token: <segredo> do Discord\n    <segredo>\n    <segredo>\n  porta: 1",
            ),
            // Parece `nome = valor`, mas é o fim de um texto em base64.
            ("token:\n  YWJjZA==\nx: 1", "token:\n  <segredo>\nx: 1"),
            ("token:\n  ab=cd:ef\nx: 1", "token:\n  <segredo>\nx: 1"),
            // Lista YAML, com e sem recuo.
            (
                "password:\n- minhasenha\n- \"a b\"\nporta: 1",
                "password:\n- <segredo>\n- <segredo>\nporta: 1",
            ),
            (
                "- senha:\n  - a b\n- nome: x",
                "- senha:\n  - <segredo>\n- nome: x",
            ),
            // Bloco YAML: tudo o que está mais recuado é o valor.
            (
                "secret: >-\n  a: b\n\n  c\nx: 1",
                "secret: >-\n  <segredo>\n\n  <segredo>\nx: 1",
            ),
            // Lista do Forge.
            (
                "    S:password <\n        minhasenha\n        a=b\n     >\n    S:x=1",
                "    S:password <\n        <segredo>\n        <segredo>\n     >\n    S:x=1",
            ),
            (
                "S:\"Bot Token\" <\r\n    a b\r\n >\r\n",
                "S:\"Bot Token\" <\r\n    <segredo>\r\n >\r\n",
            ),
            // Barra invertida no fim, do .properties: a linha seguinte é do valor.
            (
                "password=\\\n  minhasenha\nx=1",
                "password=<segredo>\n  <segredo>\nx=1",
            ),
            (
                "password=abc\\\r\ndef\\\r\nx=1\r\nporta=1",
                "password=<segredo>\r\n<segredo>\r\n<segredo>\r\nporta=1",
            ),
        ] {
            assert_eq!(clean(text, &profile()), expected);
        }
        for same in [
            "rcon.password=\nrcon.port=25575",
            "password:\nminhaporta",
            "password=\n- item",
            "token:\n- nome: valor\n  x: 1",
            "token:\n  nome: valor\n  outro",
            "password =\n    porta = 1",
            "password=\n    porta=1",
            "password:",
            "S:password <\n >\nS:x=1",
            // Texto corrido: a chave não abre a linha.
            "[main/INFO]: sem token:\n    at x.Y.z(Y.java:1)",
        ] {
            assert_eq!(clean(same, &profile()), same);
        }
        // Duas barras são uma barra do valor, não a continuação.
        assert_eq!(
            clean("password=abc\\\\\nx=1", &profile()),
            "password=<segredo>\nx=1"
        );
    }

    /// pa-14: "servidor Forge 203.0.113.7" saía com o endereço à vista.
    #[test]
    fn endereco_depois_do_nome_do_loader_some_com_as_versoes_informadas() {
        let known = |loader| Redactor::new(profile()).with_known_versions("1.4.0", Some(loader));
        let neoforge = known("26.2.0.88-beta");
        for (text, expected) in [
            (
                "entro no servidor Forge 203.0.113.7 e trava",
                "entro no servidor Forge <ip> e trava",
            ),
            ("NeoForge 26.3.0.1", "NeoForge <ip>"),
            // Endereço é endereço, mesmo igual à versão conhecida.
            ("neoforge 26.2.0.88:25565", "neoforge <ip>:25565"),
            ("neoforge /26.2.0.88", "neoforge /<ip>"),
            ("neoforge ana@26.2.0.88", "neoforge ana@<ip>"),
            // A versão do loader só fica depois do nome dele.
            ("conectar 26.2.0.88", "conectar <ip>"),
        ] {
            assert_eq!(neoforge.redact(text).text, expected);
            assert_eq!(neoforge.redact_again(text), expected);
        }
        for same in [
            "Minecraft 26.2, neoforge 26.2.0.88",
            "Mod X requires neoforge 26.2.0.95 or above",
            // O traço, a faixa e o arquivo continuam como antes, de qualquer linha.
            "neoforge-26.1.0.5",
            "jei-1.20.1-forge-15.20.0.106.jar",
            "[19.21.0.247,)",
        ] {
            assert_eq!(neoforge.redact(same).text, same);
            assert_eq!(neoforge.redact_again(same), same);
        }
        // `10.13.4.1614` (1.7.10) não passa por endereço e não libera a rede 10.13 de ninguém.
        let forge = known("10.13.4.1614");
        assert_eq!(
            forge.redact("Forge 10.13.4.1614").text,
            "Forge 10.13.4.1614"
        );
        assert_eq!(forge.redact("Forge 10.13.0.5").text, "Forge <ip>");
        // Sem loader (ou sem pack), a lista vazia também esconde.
        let none = Redactor::new(profile()).with_known_versions("", None);
        assert_eq!(none.redact("Quilt 203.0.113.7").text, "Quilt <ip>");
    }

    /// pa-14: a versão que o texto escreve colada ao nome do loader vale nele inteiro.
    #[test]
    fn versao_do_loader_escrita_no_proprio_texto_fica() {
        let redactor = Redactor::new(profile()).with_known_versions("", None);
        let log = "libraries/neoforge-26.1.0.5-universal.jar\nusando NeoForge 26.1.0.5";
        assert_eq!(redactor.redact(log).text, log);
        let second = log.lines().nth(1).unwrap();
        assert_eq!(redactor.redact(second).text, "usando NeoForge <ip>");
        for learned in [
            redactor.learning_from(log),
            redactor.learning_versions_from(log.lines()),
        ] {
            assert_eq!(learned.redact(second).text, second);
        }
        // A versão de um mod não é a do loader, e um endereço não ensina nada.
        for (text, expected) in [
            (
                "jei-1.18.2-forge-10.2.0.7.jar\nservidor Forge 10.2.0.9",
                "jei-1.18.2-forge-10.2.0.7.jar\nservidor Forge <ip>",
            ),
            (
                "forge-203.0.113.7:25565\nservidor Forge 203.0.113.7",
                "forge-203.0.113.7:25565\nservidor Forge <ip>",
            ),
        ] {
            assert_eq!(redactor.redact(text).text, expected);
        }
    }

    /// pa-15: o Sculk lia "versão <ip>".
    #[test]
    fn versao_do_pack_com_quatro_numeros_fica() {
        let redactor = Redactor::new(profile()).with_known_versions("1.2.0.5", None);
        for (text, expected) in [
            ("Pack: Vale, versão 1.2.0.5", "Pack: Vale, versão 1.2.0.5"),
            ("versão 1.2.0.6", "versão <ip>"),
            ("1.2.0.5:25565", "<ip>:25565"),
            ("/1.2.0.5:25565", "/<ip>:25565"),
            ("ana@1.2.0.5", "ana@<ip>"),
        ] {
            assert_eq!(redactor.redact(text).text, expected);
            assert_eq!(redactor.redact_again(text), expected);
        }
    }

    /// Só os textos de [`Redactor::redact_lines`], com todas as linhas.
    fn all_lines(text: &str) -> Vec<String> {
        let lines = Redactor::new(profile()).redact_lines(text, |_| true);
        assert!(
            lines
                .iter()
                .map(|(index, _)| *index)
                .eq(0..text.lines().count()),
            "{text:?}"
        );
        lines.into_iter().map(|(_, line)| line).collect()
    }

    /// x5-4: no texto inteiro, a regra que começa na linha de cima toma o nome da chave de baixo
    /// pelo valor, e o valor de verdade ficava à vista.
    #[test]
    fn linha_de_um_texto_esconde_o_que_esconderia_sozinha() {
        let mut leaks = Vec::new();
        for (above, below, value) in [
            ("# Tipo do token: bearer", "password: abcsenha", "abcsenha"),
            ("auth-token: Bearer", "webhook-secret: hunter2", "hunter2"),
            (
                "authToken = Bearer",
                "clientSecret = \"abc senha\"",
                "senha",
            ),
            ("# Database hostname:", "hostname: db.ana.net", "db.ana.net"),
            ("bind-hostname=", "public-hostname=pc-da-ana", "pc-da-ana"),
            ("user.name =", "user.name = joao", "joao"),
            ("--accessToken", "--session abc123", "abc123"),
            ("--username", "--username joao", "joao"),
        ] {
            for end in ["\n", "\r\n"] {
                let text = format!("{above}{end}{below}{end}porta: 1{end}");
                let lines = all_lines(&text);
                assert_eq!(lines[2], "porta: 1");
                if lines.iter().any(|line| line.contains(value)) {
                    leaks.push((text, lines));
                }
            }
        }
        assert!(leaks.is_empty(), "{leaks:#?}");
    }

    /// x5-4: qualquer linha de cima com qualquer linha de baixo, sem escolher os pares.
    #[test]
    fn nenhuma_linha_de_cima_poe_a_vista_o_valor_da_de_baixo() {
        let above = [
            "token: Bearer",
            "# Tipo do token: bearer",
            "\"accessToken\": \"Bearer",
            "# hostname:",
            "hostname=",
            "computername=",
            "user.name =",
            "user.name: \"",
            "--accessToken",
            "--session",
            "--xuid =",
            "--clientId,",
            "--username",
            "--uuid",
            "player_uuid:",
            "Authorization:",
            "Authorization: Bearer",
            "password:",
            "password = \"abc",
            "password=abc\\",
            "senha: |",
            "S:token <",
            "Setting user: ",
            "C:\\Users\\",
            "porta: 1",
        ];
        let below = [
            "password: xpto77",
            "  password: xpto77",
            "senha=xpto77",
            "api_key: \"xpto77 xpto77\"",
            "clientSecret = 'xpto77 xpto77'",
            "token = xpto77",
            "token: Bearer xpto77",
            "S:password=xpto77",
            "Authorization: Basic xpto77",
            "hostname: xpto77",
            "public-hostname=xpto77",
            "computername = \"xpto77\"",
            "user.name = xpto77",
            "--session xpto77",
            "--accessToken=xpto77",
            "--username xpto77",
            "--username, xpto77",
            "Setting user: xpto77",
            "pasta = /home/xpto77/mods",
            "dono: xpto77@example.com",
        ];
        let mut leaks = Vec::new();
        for below in below {
            assert!(!clean(below, &profile()).contains("xpto77"), "{below}");
            for above in above {
                for end in ["\n", "\r\n", "\n\n"] {
                    let text = format!("{above}{end}{below}");
                    let lines = all_lines(&text);
                    if lines.iter().any(|line| line.contains("xpto77")) {
                        leaks.push((text, lines));
                    }
                }
            }
        }
        assert!(leaks.is_empty(), "{}: {leaks:#?}", leaks.len());
    }

    /// x5-4: o valor na linha de baixo da chave (pa-13) continua escondido em cada linha.
    #[test]
    fn linhas_de_um_texto_escondem_o_valor_da_chave_de_cima() {
        for (text, expected) in [
            (
                "password:\n  minhasenha longa\nporta: 1",
                "password:\n  <segredo>\nporta: 1",
            ),
            (
                "senha:\r\n- minhasenha\r\n- outra\r\nporta: 1\r\n",
                "senha:\n- <segredo>\n- <segredo>\nporta: 1",
            ),
            (
                "token: |\n  a: minhasenha\n\n  b\nsecret: >-\n  outra\nporta: 1\n",
                "token: <segredo>\n  <segredo>\n\n  <segredo>\nsecret: >-\n  <segredo>\nporta: 1",
            ),
            (
                "S:password <\n    minhasenha\n >\nI:porta=1",
                "S:password <\n    <segredo>\n >\nI:porta=1",
            ),
            (
                "password=abc\\\r\nminhasenha\\\r\nfim\r\nporta=1",
                "password=<segredo>\n<segredo>\n<segredo>\nporta=1",
            ),
            // Um nome que outra linha revela.
            (
                "jogo = C:\\Users\\Mariazinha\\x\ndona: mariazinha",
                "jogo = C:\\Users\\<usuário>\\x\ndona: <usuário>",
            ),
            // Uma linha só, linhas vazias e texto vazio.
            ("password: abc", "password: <segredo>"),
            ("\n\r\nporta: 1", "\n\nporta: 1"),
            ("", ""),
        ] {
            assert_eq!(all_lines(text).join("\n"), expected, "{text:?}");
        }
        // As linhas são as de `str::lines`, também com um `\r` solto no fim.
        let text = "é: 1\r\n\r\nfim\r";
        assert!(all_lines(text).iter().map(String::as_str).eq(text.lines()));
    }

    /// x5-4: só as linhas pedidas saem, com o número delas e o que o texto inteiro mostra.
    #[test]
    fn linhas_pedidas_saem_com_o_numero_no_texto() {
        let text = "porta: 1\npassword:\n  minhasenha\nsenha: outra\nfim: 1\n";
        let redactor = Redactor::new(profile());
        assert_eq!(
            redactor.redact_lines(text, |index| index == 2 || index == 3),
            [
                (2, "  <segredo>".to_owned()),
                (3, "senha: <segredo>".to_owned())
            ]
        );
        assert!(redactor.redact_lines(text, |_| false).is_empty());
    }

    /// x5-4: a linha sozinha só conhece a versão do loader que outra linha escreve quando o redator
    /// aprendeu com o texto.
    #[test]
    fn linhas_de_um_texto_com_a_versao_do_loader() {
        let redactor = Redactor::new(profile()).with_known_versions("", None);
        let text = "a = neoforge-26.1.0.5.jar\nb = NeoForge 26.1.0.5";
        let second = |redactor: &Redactor| redactor.redact_lines(text, |index| index == 1);
        assert_eq!(second(&redactor), [(1, "b = NeoForge <ip>".to_owned())]);
        assert_eq!(
            second(&redactor.learning_versions_from([text])),
            [(1, "b = NeoForge 26.1.0.5".to_owned())]
        );
    }
}
