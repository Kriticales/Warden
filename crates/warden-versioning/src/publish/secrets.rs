//! Varredura de segredos no conteúdo a publicar (ARCHITECTURE §11.1 item 1; SPEC T18,
//! CA-T18-06): algo com cara de chave ou token **bloqueia** a publicação, apontando arquivo e
//! linha. O valor encontrado nunca é guardado nem mostrado.
//!
//! Nos arquivos do pack ([`scan_secrets`]) e nas "Notas para os jogadores"
//! ([`scan_player_notes`]; ADR-0348), procura:
//! - as formas conhecidas da tabela da ARCHITECTURE §9.4 (chave da CurseForge `$2a$…`, tokens do
//!   GitHub `ghp_…`/`gho_…`/`github_pat_…`, chave do Google `AIza…`, chaves da OpenAI e da
//!   Anthropic `sk-…`, JWT, link de webhook do Discord com o token);
//! - valores longos depois de nomes de chave (`api_key = "…"`, `"accessToken": "…"`,
//!   `password=…`), só quando o valor tem 16 caracteres ou mais com letras e números (para
//!   `token = 5` ou `secret = true` de configs comuns não bloquearem);
//! - os valores atuais do cofre (todas as chaves: CurseForge, provedores de IA, GitHub), em
//!   qualquer lugar;
//! - pelo nome, `kubejs/config/web_server.json` (guarda o token do servidor web do KubeJS).
//!
//! Um `_` colado antes não esconde nenhuma das formas; letra ou número colado antes também não
//! esconde o `github_pat_` e a chave da CurseForge.
//!
//! As notas são publicadas como Markdown, e nelas vale também o que o leitor vê: a cópia sem a
//! marcação que parte uma chave (`\_`, `&#95;`, `*`, caracteres invisíveis). Os arquivos do pack
//! são conferidos só como estão. A nota de um item, que também vai ao resumo, passa pela mesma
//! conferência ([`scan_published_note`]).
//!
//! Arquivos binários (com byte nulo no começo) ficam de fora: jars e imagens não guardam
//! configuração digitada.

use std::sync::LazyLock;

use regex::Regex;
use secrecy::{ExposeSecret as _, SecretString};
use serde::{Deserialize, Serialize};

use super::PublishTree;
use crate::changelog::escape_markdown;

/// Arquivos que guardam segredo pelo próprio propósito, achados pelo nome.
const SECRET_FILES: [&str; 1] = ["kubejs/config/web_server.json"];

/// Menor valor do cofre procurado (valores curtos casariam com texto comum).
const MIN_STORED_SECRET: usize = 8;

/// Quanto do começo do arquivo decide se ele é binário.
const BINARY_PROBE: usize = 8 * 1024;

/// Algo com cara de chave no conteúdo a publicar.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SecretFinding {
    /// Arquivo, relativo à raiz do pack.
    pub path: String,
    /// Linha (a partir de 1).
    pub line: u32,
}

#[allow(clippy::expect_used)] // expressões fixas, conferidas pelos testes
fn fixed(pattern: &str) -> Regex {
    Regex::new(pattern).expect("expressão fixa válida")
}

static SHAPES: LazyLock<Regex> = LazyLock::new(|| {
    fixed(concat!(
        r"(?:\$2[abxy]?\$\d{2}\$[./A-Za-z0-9]{20,}",
        // Um começo que o acaso não produz: vale até com letra ou número colados.
        r"|github_pat_[A-Za-z0-9_]{20,}",
        // Os outros pedem começo de palavra: senão `task-…` seria uma chave `sk-…`, e um texto
        // longo em base64 traz `AIza…` ou `ghp_…` por acaso (ADR-0348). O `_` conta como letra
        // para o `\b`, por isso vem à parte: sem ele, um itálico `_sk-…_` passaria.
        r"|(?:\b|_)(?:gh[pousr]_[A-Za-z0-9]{20,}",
        r"|AIza[0-9A-Za-z_\-]{20,}",
        r"|sk-[A-Za-z0-9_\-]{20,}",
        r"|eyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}",
        r"))",
    ))
});

/// Webhook do Discord: quem tem o link posta no canal. `\\?/`: há JSON com a barra escapada.
///
/// Fica fora de [`SHAPES`]: junta com as outras formas, a `regex` perde o pré-filtro e a
/// conferência dos arquivos fica dezenas de vezes mais lenta (ADR-0348).
static WEBHOOK: LazyLock<Regex> = LazyLock::new(|| {
    fixed(concat!(
        r"(?:\b|_)(?i:discord(?:app)?\.com)\\?/api\\?/(?:v\d+\\?/)?webhooks\\?/",
        r"\d{15,}\\?/[A-Za-z0-9_\-]{20,}",
    ))
});

static KEY_VALUES: LazyLock<Regex> = LazyLock::new(|| {
    fixed(concat!(
        r#"(?i)(?:x-api-key|api[_-]?key|apikey|access[_-]?token|auth[_-]?token|refresh[_-]?token"#,
        r#"|client[_-]?secret|bot[_-]?token|webhook[_-]?url|password|passwd|secret|token)"#,
        r#"["']?\s*[:=]\s*["']?(?P<value>[A-Za-z0-9_\-./+=:]{16,})"#,
    ))
});

fn looks_secret(value: &str) -> bool {
    value.chars().any(|c| c.is_ascii_alphabetic()) && value.chars().any(|c| c.is_ascii_digit())
}

fn line_of(text: &str, offset: usize) -> u32 {
    let line = text[..offset].matches('\n').count() + 1;
    u32::try_from(line).unwrap_or(u32::MAX)
}

fn is_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_PROBE)].contains(&0)
}

/// Os valores do cofre que dá para procurar.
fn searchable(stored: &[SecretString]) -> Vec<&str> {
    stored
        .iter()
        .map(|secret| secret.expose_secret().trim())
        .filter(|value| value.len() >= MIN_STORED_SECRET)
        .collect()
}

/// Entrega a `add` a posição de tudo o que tem cara de segredo em `text`.
fn scan_text(text: &str, stored: &[&str], mut add: impl FnMut(usize)) {
    for shape in [&SHAPES, &WEBHOOK] {
        for hit in shape.find_iter(text) {
            add(hit.start());
        }
    }
    for captures in KEY_VALUES.captures_iter(text) {
        if let Some(value) = captures.name("value")
            && looks_secret(value.as_str())
        {
            add(value.start());
        }
    }
    for value in stored {
        for (offset, _) in text.match_indices(value) {
            add(offset);
        }
    }
}

/// Procura segredos em todos os arquivos de `tree`. `stored` são os valores do cofre.
/// Devolve um achado por arquivo e linha, em ordem.
#[must_use]
pub fn scan_secrets(tree: &PublishTree, stored: &[SecretString]) -> Vec<SecretFinding> {
    let stored = searchable(stored);
    let mut found = std::collections::BTreeSet::new();
    for (path, bytes) in tree {
        if SECRET_FILES.contains(&path.as_str()) {
            found.insert(SecretFinding {
                path: path.clone(),
                line: 1,
            });
        }
        if is_binary(bytes) {
            continue;
        }
        let text = String::from_utf8_lossy(bytes);
        scan_text(&text, &stored, |offset| {
            found.insert(SecretFinding {
                path: path.clone(),
                line: line_of(&text, offset),
            });
        });
    }
    found.into_iter().collect()
}

/// Procura segredos nas "Notas para os jogadores", como estão escritas e como o Markdown as
/// mostra. Devolve a linha (a partir de 1, como no campo) do primeiro achado.
#[must_use]
pub fn scan_player_notes(notes: &str, stored: &[SecretString]) -> Option<u32> {
    let stored = searchable(stored);
    let read = unmarked(notes);
    // O `*` e o invisível saem de duas formas: somem, para juntar a chave que partiram; e viram
    // espaço, senão a palavra de antes colaria na chave (`**Token**ghp\_…`).
    let joined: String = read.chars().filter(|&c| !is_unseen(c)).collect();
    let spaced = read.replace(is_unseen, " ");
    let mut first: Option<u32> = None;
    for text in [notes, &joined, &spaced] {
        scan_text(text, &stored, |offset| {
            let line = line_of(text, offset);
            first = Some(first.map_or(line, |known| known.min(line)));
        });
    }
    first
}

/// Se a nota de um item, que vai ao resumo da publicação, tem algo com cara de segredo: a mesma
/// conferência das Notas para os jogadores, no texto como foi escrito e como vai ao ar, com o
/// escape do Markdown.
#[must_use]
pub fn scan_published_note(note: &str, stored: &[SecretString]) -> bool {
    [note, &escape_markdown(note)]
        .iter()
        .any(|text| scan_player_notes(text, stored).is_some())
}

/// O texto sem a `\` de escape e com as entidades HTML traduzidas. Nenhuma quebra de linha
/// entra ou sai (nem nas cópias que saem desta): a linha de um achado é a mesma do texto. Quem
/// esconde segredos num texto em Markdown, fora da publicação, começa por aqui.
#[must_use]
pub fn unmarked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' if chars
                .peek()
                .is_some_and(|(_, next)| next.is_ascii_punctuation()) =>
            {
                out.extend(chars.next().map(|(_, next)| next));
            }
            '&' => {
                if let Some((decoded, length)) = entity(&text[at + 1..]) {
                    out.push(decoded);
                    // Tudo dentro de uma entidade é ASCII: um byte, um caractere.
                    chars.nth(length - 1);
                } else {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// O que o Markdown não mostra como caractere: o `*` da ênfase e os invisíveis.
fn is_unseen(c: char) -> bool {
    c == '*' || is_invisible(c)
}

/// Os nomes de entidade que valem um caractere de chave ou um invisível.
const NAMED_ENTITIES: [(&str, char); 15] = [
    ("lowbar", '_'),
    ("UnderBar", '_'),
    ("dollar", '$'),
    ("period", '.'),
    ("sol", '/'),
    ("plus", '+'),
    ("equals", '='),
    ("colon", ':'),
    ("shy", '\u{00AD}'),
    ("ZeroWidthSpace", '\u{200B}'),
    ("zwnj", '\u{200C}'),
    ("zwj", '\u{200D}'),
    ("lrm", '\u{200E}'),
    ("rlm", '\u{200F}'),
    ("NoBreak", '\u{2060}'),
];

/// Uma entidade HTML logo depois do `&` (`#95;`, `#x5f;`, `lowbar;`): o caractere e quantos
/// bytes ela ocupa. Quebra de linha fica como está escrita.
fn entity(after: &str) -> Option<(char, usize)> {
    let end = after.bytes().take(32).position(|byte| byte == b';')?;
    let name = &after[..end];
    let decoded = match name.strip_prefix('#') {
        Some(number) => {
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)?
        }
        None => NAMED_ENTITIES.iter().find(|(known, _)| *known == name)?.1,
    };
    (!matches!(decoded, '\n' | '\r')).then_some((decoded, end + 1))
}

/// Caracteres que não aparecem na tela: largura zero, direção do texto, junção e hífen suave.
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &[u8])]) -> PublishTree {
        files
            .iter()
            .map(|(path, bytes)| ((*path).to_owned(), bytes.to_vec()))
            .collect()
    }

    fn at(path: &str, line: u32) -> SecretFinding {
        SecretFinding {
            path: path.into(),
            line,
        }
    }

    #[test]
    fn token_ghp_aponta_arquivo_e_linha() {
        let files = tree(&[(
            "config/x.toml",
            b"[geral]\nnome = \"a\"\ntoken = \"ghp_abcdefghijklmnopqrstuvwxyz0123456789\"\n",
        )]);
        assert_eq!(scan_secrets(&files, &[]), vec![at("config/x.toml", 3)]);
    }

    #[test]
    fn formas_conhecidas() {
        let cases: [&[u8]; 7] = [
            b"key: $2a$10$abcdefghijklmnopqrstuvwxyzABCD",
            b"github_pat_11ABCDEFG0123456789_abcdefghijklmnop",
            b"gho_ABCDEFGHIJKLMNOPQRSTUVWX",
            b"x AIzaSyA-0123456789abcdefghijklmn",
            b"OPENAI_API_KEY=sk-proj-0123456789abcdefghij_ABCDEF",
            b"chave: sk-ant-api03-0123456789abcdefghij_ABCDEF",
            b"eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abcdefghijk",
        ];
        for case in cases {
            let files = tree(&[("config/a.txt", case)]);
            assert_eq!(
                scan_secrets(&files, &[]),
                vec![at("config/a.txt", 1)],
                "{}",
                String::from_utf8_lossy(case)
            );
        }
    }

    /// Um link de webhook falso, montado aqui para nenhum texto do repositório ter essa forma.
    fn webhook(host: &str, api: &str) -> String {
        let token = "aB3_-".repeat(13);
        format!("https://{host}/{api}/webhooks/123456789012345678/{token}")
    }

    /// Sem pré-filtro a `regex` passa o autômato inteiro por cada byte, e a conferência dos
    /// arquivos fica dezenas de vezes mais lenta. Não depende do relógio da máquina (ADR-0348).
    #[test]
    fn as_formas_de_chave_continuam_com_pre_filtro() {
        for shape in [&SHAPES, &WEBHOOK] {
            let engine = regex_automata::meta::Regex::new(shape.as_str()).unwrap();
            assert!(
                engine.is_accelerated(),
                "sem pré-filtro: {}",
                shape.as_str()
            );
        }
    }

    #[test]
    fn link_de_webhook_do_discord_com_qualquer_nome_de_chave() {
        let link = webhook("discord.com", "api");
        let cases = [
            (format!("[geral]\nwebhook = \"{link}\"\n"), 2),
            (format!("discord:\n  avisos:\n    url: {link}\n"), 3),
            (format!("{{\n  \"webhooks\": [\n    \"{link}\"\n  ]\n}}"), 3),
            (format!("S:\"Webhook URL\"={link}\r\n"), 1),
            (webhook("discordapp.com", "api"), 1),
            (webhook("ptb.discord.com", "api"), 1),
            (webhook("canary.discord.com", "api/v10"), 1),
            // O `.properties` do Java grava `:` com barra; há JSON que grava `/` com barra.
            (link.replace(':', "\\:"), 1),
            (link.replace('/', "\\/"), 1),
        ];
        for (text, line) in cases {
            let files = tree(&[("config/avisos.txt", text.as_bytes())]);
            assert_eq!(
                scan_secrets(&files, &[]),
                vec![at("config/avisos.txt", line)],
                "{text}"
            );
        }
    }

    #[test]
    fn links_do_discord_que_nao_sao_segredo_nao_bloqueiam() {
        let files = tree(&[(
            "config/discord.toml",
            concat!(
                "convite = \"https://discord.gg/abcDEF1234\"\n",
                "canal = \"https://discord.com/channels/123456789012345678/876543210987654321\"\n",
                "webhook = \"https://discord.com/api/webhooks/123456789012345678\"\n",
                "exemplo = \"https://discord.com/api/webhooks/SEU_ID/SEU_TOKEN\"\n",
                "ajuda = \"https://discord.com/developers/docs/resources/webhook\"\n",
            )
            .as_bytes(),
        )]);
        assert_eq!(scan_secrets(&files, &[]), vec![]);
    }

    #[test]
    fn nomes_de_chave_com_valor_longo() {
        let files = tree(&[(
            "config/bot.json",
            b"{\n  \"botToken\": \"MTIzNDU2Nzg5MDEyMzQ1Njc4.abc\",\n  \"apiKey\": \"a1b2c3d4e5f6a7b8c9d0\"\n}",
        )]);
        assert_eq!(
            scan_secrets(&files, &[]),
            vec![at("config/bot.json", 2), at("config/bot.json", 3)]
        );
    }

    #[test]
    fn configs_comuns_nao_bloqueiam() {
        let files = tree(&[(
            "config/mod.toml",
            b"token = 5\nsecret = true\npassword = \"\"\nsecretRooms = 3\napi_key = \"COLOQUE_SUA_CHAVE_AQUI\"\ncolor = \"0123456789abcdef0123\"\n",
        )]);
        assert!(scan_secrets(&files, &[]).is_empty());
    }

    #[test]
    fn valor_do_cofre_em_qualquer_lugar_e_curto_ignorado() {
        let stored = [
            SecretString::from("minha-chave-gemini-123".to_owned()),
            SecretString::from("abc".to_owned()),
        ];
        let files = tree(&[(
            "kubejs/startup_scripts/a.js",
            b"// abc\nconst k = 'xx minha-chave-gemini-123 yy'\n",
        )]);
        assert_eq!(
            scan_secrets(&files, &stored),
            vec![at("kubejs/startup_scripts/a.js", 2)]
        );
    }

    #[test]
    fn arquivo_de_segredo_pelo_nome_e_binario_ignorado() {
        let files = tree(&[
            ("kubejs/config/web_server.json", b"{}"),
            (
                "mods/local.jar",
                b"PK\x03\x04\0\0ghp_abcdefghijklmnopqrstuvwxyz0123456789",
            ),
        ]);
        assert_eq!(
            scan_secrets(&files, &[]),
            vec![at("kubejs/config/web_server.json", 1)]
        );
    }

    #[test]
    fn crlf_conta_as_linhas_certo() {
        let files = tree(&[(
            "config/c.cfg",
            b"a\r\nb\r\nS:token=ghp_abcdefghijklmnopqrstuvwxyz0123456789\r\n",
        )]);
        assert_eq!(scan_secrets(&files, &[]), vec![at("config/c.cfg", 3)]);
    }

    /// Chaves FALSAS nos 8 formatos, montadas aqui para nenhum texto do repositório ter a forma
    /// de uma chave.
    fn fake_keys() -> [(&'static str, String); 8] {
        let run = |length: usize| "a1B2c3D4".chars().cycle().take(length).collect::<String>();
        let key = |prefix: &[&str], body: String| format!("{}{body}", prefix.concat());
        [
            ("ghp", key(&["gh", "p_"], run(36))),
            ("gho", key(&["gh", "o_"], run(36))),
            (
                "github_pat",
                key(&["github", "_pat_"], format!("{}_{}", run(22), run(59))),
            ),
            ("curseforge", key(&["$2", "a$10$"], run(53))),
            (
                "google",
                key(&["AI", "za"], format!("{}_{}", run(8), run(26))),
            ),
            ("openai", key(&["s", "k-"], run(48))),
            (
                "openai_proj",
                key(&["s", "k-proj-"], format!("{}_{}", run(24), run(24))),
            ),
            (
                "anthropic",
                key(&["s", "k-ant-api03-"], format!("{}_{}", run(40), run(40))),
            ),
        ]
    }

    fn file_lines(text: &str) -> Vec<u32> {
        scan_secrets(&tree(&[("config/a.txt", text.as_bytes())]), &[])
            .into_iter()
            .map(|finding| finding.line)
            .collect()
    }

    /// W-08-2 achado 2: `_` conta como letra para o `\b`, e a chave passava.
    #[test]
    fn underline_colado_antes_nao_esconde_nenhum_formato() {
        let jwt = format!("{}.{}.abcdefgh1234", "eyJhbGciOi12", "eyJzdWIiOi12");
        let webhook = webhook("discord.com", "api");
        let extra = [("jwt", jwt), ("discord", webhook.replace("https://", ""))];
        let mut passed = Vec::new();
        for (name, key) in fake_keys().into_iter().chain(extra) {
            for text in [
                format!("_{key}_"),
                format!("__{key}__"),
                format!("minha_{key}"),
            ] {
                if file_lines(&text) != [1] || scan_player_notes(&text, &[]) != Some(1) {
                    passed.push(format!("{name}: {}", &text[..8]));
                }
            }
        }
        assert_eq!(passed, Vec::<String>::new());
    }

    #[test]
    fn letra_ou_numero_colados_so_valem_onde_o_acaso_nao_produz_o_comeco() {
        for (name, key) in fake_keys() {
            let glued = matches!(name, "github_pat" | "curseforge");
            for text in [format!("chave{key}"), format!("%3D{key}")] {
                assert_eq!(file_lines(&text) == [1], glued, "{name}");
            }
        }
    }

    /// Em base64 os começos das chaves aparecem por acaso, no meio de letras e números: barrar
    /// por isso deixaria a pessoa sem saber o que apagar.
    #[test]
    fn texto_longo_em_base64_com_o_comeco_de_uma_chave_no_meio_nao_e_acusado() {
        let texture = "aB3dE5gH7jK9".repeat(200);
        for (name, key) in fake_keys() {
            if matches!(name, "ghp" | "gho" | "google") {
                let text = format!("Value:\"{texture}{key}{texture}\"");
                assert_eq!(file_lines(&text), Vec::<u32>::new(), "{name}");
                assert_eq!(scan_player_notes(&text, &[]), None, "{name}");
            }
        }
    }

    #[test]
    fn texto_comum_com_os_mesmos_comecos_nao_e_acusado() {
        let text = concat!(
            "task-force-reforged-unofficial-1.20.1-forge-2.4.0.jar\n",
            "file = \"mods/desk-decorations-and-furniture-fabric-1.21.1.jar\"\n",
            "risk-of-rain-style-artifacts-datapack-and-resourcepack\n",
            "laughs_and_throughs_of_the_nightly_builds_1234567890\n",
            "eyJ_nao_e_um_token_porque_nao_tem_as_tres_partes\n",
            "asyncdisk-optimizations_for_large_modpacks-2.0\n",
            "hash = \"3f7a9c1e5b2d8f4a6c0e9b7d1f3a5c8e2b4d6f8a0c2e4b6d8f0a2c4e6b8d0f2a\"\n",
            "hash = \"a94a8fe5ccb19ba61c4c0873d391e987982fbbd3\"\n",
        );
        assert_eq!(file_lines(text), Vec::<u32>::new());
        assert_eq!(scan_player_notes(text, &[]), None);
    }

    /// Revisão, achado 3: tirar o `*` e o invisível colava a palavra de antes na chave, e ela
    /// passava.
    #[test]
    fn nas_notas_a_palavra_colada_por_marcacao_antes_nao_esconde_a_chave() {
        let mut passed = Vec::new();
        for (name, key) in fake_keys() {
            // Com escape, só a cópia sem marcação mostra a chave.
            let escaped = key
                .replace('_', "\\_")
                .replace('-', "\\-")
                .replace('$', "\\$");
            for (index, before) in [
                "**Token**",
                "*Token*",
                "Token\u{200B}",
                "Token\u{00AD}",
                "Token&#8203;",
            ]
            .into_iter()
            .enumerate()
            {
                let notes = format!("Servidor:\n{before}{escaped}");
                if scan_player_notes(&notes, &[]) != Some(2) {
                    passed.push(format!("{name}, forma {index}"));
                }
            }
        }
        assert_eq!(passed, Vec::<String>::new());
    }

    /// W-08-2 achado 3: nas notas, publicadas como Markdown, o leitor vê a chave inteira.
    #[test]
    fn nas_notas_a_chave_partida_pela_marcacao_e_achada() {
        // O caractere que cada formato tem para partir, e a posição dele.
        let split = |key: &str| {
            let at = key.find(['_', '-', '$']).unwrap_or(2);
            let (head, tail) = key.split_at(at);
            (
                head.to_owned(),
                tail.chars().next().unwrap(),
                tail[1..].to_owned(),
            )
        };
        let mut passed = Vec::new();
        for (name, key) in fake_keys() {
            let (head, mark, tail) = split(&key);
            let code = u32::from(mark);
            let named = match mark {
                '_' => Some("&lowbar;"),
                '$' => Some("&dollar;"),
                _ => None,
            };
            let mut forms = vec![
                key.replace('_', "\\_")
                    .replace('-', "\\-")
                    .replace('$', "\\$"),
                format!("{head}&#{code};{tail}"),
                format!("{head}&#x{code:x};{tail}"),
                format!("{head}&#X{code:04X};{tail}"),
                format!("{}****{}", &key[..12], &key[12..]),
                format!("{}**{}**{}", &key[..12], &key[12..16], &key[16..]),
                format!("{}*{}", &key[..12], &key[12..]),
                format!("{}&shy;{}", &key[..12], &key[12..]),
                format!("{}&#8203;{}", &key[..12], &key[12..]),
                format!("{}&ZeroWidthSpace;{}", &key[..12], &key[12..]),
            ];
            forms.extend(named.map(|named| format!("{head}{named}{tail}")));
            forms.extend(
                [
                    '\u{200B}', '\u{200C}', '\u{200D}', '\u{2060}', '\u{FEFF}', '\u{00AD}',
                ]
                .map(|hidden| format!("{}{hidden}{}", &key[..12], &key[12..])),
            );
            for (index, form) in forms.iter().enumerate() {
                let notes = format!("Atualizem.\n\nUsem {form} no servidor.");
                if scan_player_notes(&notes, &[]) != Some(3) {
                    passed.push(format!("{name}, forma {index}"));
                }
            }
        }
        assert_eq!(passed, Vec::<String>::new());
    }

    #[test]
    fn nas_notas_o_valor_do_cofre_e_o_nome_de_chave_tambem_valem_sem_a_marcacao() {
        let stored = [SecretString::from("minha_chave-guardada".to_owned())];
        let notes = "a\nminha\\_chave&#45;guardada";
        assert_eq!(scan_player_notes(notes, &stored), Some(2));
        assert_eq!(scan_player_notes(notes, &[]), None);
        assert_eq!(
            scan_player_notes("**Token:** a1b2c3d4e5f6a7b8c9d0", &[]),
            Some(1)
        );
    }

    #[test]
    fn a_linha_das_notas_e_a_do_campo() {
        let (_, key) = &fake_keys()[0];
        let marked = key.replace('_', "\\_");
        // Uma entidade de quebra de linha antes não anda a conta.
        let notes = format!("um&#10;\r\ndois\\\r\n\r\n{marked}\r\n{key}");
        assert_eq!(scan_player_notes(&notes, &[]), Some(4));
    }

    #[test]
    fn notas_comuns_nao_bloqueiam_e_limites_conhecidos_passam() {
        for notes in [
            "",
            "Façam **backup** dos mundos!\n\n- `task-force` agora é *opcional*.",
            "Preço: R\\$ 2 &amp; 3; veja C:\\_mods, x_1 \\* y_2 &copy; &#128512; & fim;",
            "senha do servidor: peçam no grupo",
        ] {
            assert_eq!(scan_player_notes(notes, &[]), None, "{notes}");
        }
        // Espaço ou quebra de linha no meio ficam de fora (ADR-0348): barrar acusaria texto
        // comum.
        let (_, key) = &fake_keys()[0];
        for cut in [" ", "\n"] {
            let notes = format!("{}{cut}{}", &key[..12], &key[12..]);
            assert_eq!(scan_player_notes(&notes, &[]), None);
        }
    }

    /// A nota de um mod vai ao resumo: nenhuma destas formas de escrever uma chave passa.
    #[test]
    fn na_nota_do_mod_a_marcacao_nao_esconde_a_chave() {
        let mut passed = Vec::new();
        for (name, key) in fake_keys() {
            let at = key.find(['_', '-', '$']).unwrap_or(2);
            let (head, tail) = key.split_at(at);
            let mark = u32::from(tail.chars().next().unwrap());
            let forms = [
                key.clone(),
                format!("_{key}_"),
                format!("__{key}__"),
                format!("minha_{key}"),
                key.replace('_', "\\_"),
                key.replace('-', "\\-"),
                key.replace('$', "\\$"),
                format!("{head}&#{mark};{}", &tail[1..]),
                format!("{}\u{200B}{}", &key[..12], &key[12..]),
                format!("{}****{}", &key[..12], &key[12..]),
            ];
            for (index, form) in forms.iter().enumerate() {
                if !scan_published_note(&format!("a chave é {form}"), &[]) {
                    passed.push(format!("{name}, forma {index}"));
                }
            }
        }
        assert_eq!(passed, Vec::<String>::new());
        let stored = [SecretString::from(
            "chave_falsa-do_cofre-0123456789".to_owned(),
        )];
        assert!(scan_published_note(
            "chave_falsa-do_cofre-0123456789",
            &stored
        ));
        assert!(!scan_published_note(
            "Fazenda de ferro, pedida no grupo",
            &stored
        ));
    }

    /// A cópia sem marcação é só das notas: nos arquivos, `\_` e `*` continuam como estão.
    #[test]
    fn arquivos_do_pack_sao_conferidos_como_estao() {
        let (_, key) = &fake_keys()[0];
        assert_eq!(file_lines(&key.replace('_', "\\_")), Vec::<u32>::new());
    }
}
