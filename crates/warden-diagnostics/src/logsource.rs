//! Links da T30. Só produz endereços de destinos fixos. A W-07 controla o
//! download, o tipo e o tamanho da resposta e cada redirecionamento.

/// Formato da resposta do serviço.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    /// O próprio texto.
    Text,
    /// Envelope da API do paste.gg, com o conteúdo dos arquivos.
    PasteGg,
}

/// Requisição de leitura, sem dados de autenticação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSource {
    /// URL HTTPS construída pelo Warden.
    pub url: String,
    /// Como ler o corpo da resposta.
    pub body: Body,
}

/// Motivo da recusa antes de qualquer requisição.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    /// Serviço que exige login.
    LoginRequired,
    /// Site, esquema ou formato fora da lista.
    Unsupported,
}

/// Converte links completos ou sem esquema. O nome da autoridade precisa
/// coincidir por inteiro, inclusive para recusar credenciais e portas.
#[must_use]
pub fn resolve(link: &str) -> Option<RawSource> {
    try_resolve(link).ok()
}

/// Como [`resolve`], distinguindo a mensagem de login do hastebin.com.
pub fn try_resolve(link: &str) -> Result<RawSource, Rejection> {
    use Rejection::Unsupported;
    let input = link.trim();
    let input = input
        .get(..8)
        .filter(|s| s.eq_ignore_ascii_case("https://"))
        .map_or(input, |_| &input[8..]);
    let input = input.split(['?', '#']).next().ok_or(Unsupported)?;
    let (host, path) = input.split_once('/').ok_or(Unsupported)?;
    let host = host.to_ascii_lowercase();
    if host == "hastebin.com" {
        return Err(Rejection::LoginRequired);
    }
    let path = path.strip_suffix('/').unwrap_or(path);
    if path.len() > 512 {
        return Err(Unsupported);
    }
    let parts: Vec<_> = path.split('/').collect();
    let id = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    };
    let mut body = Body::Text;
    let address = match (host.as_str(), parts.as_slice()) {
        ("mclo.gs" | "p.kdan.dev", [key])
        | ("gnomebot.dev", ["paste", "mclogs", key])
        | ("paste.kostromdan.dev", ["mclogs", key])
        | ("api.mclo.gs", ["1", "raw", key])
            if id(key) =>
        {
            format!("api.mclo.gs/1/raw/{key}")
        }
        ("pastebin.com", [key] | ["raw", key]) if id(key) => format!("pastebin.com/raw/{key}"),
        ("paste.ee", ["p" | "r", key]) if id(key) => format!("paste.ee/r/{key}"),
        ("gist.github.com", [user, key]) if id(user) && id(key) => {
            format!("gist.githubusercontent.com/{user}/{key}/raw")
        }
        ("0x0.st", [file]) if file.split('.').all(id) => format!("0x0.st/{file}"),
        ("hst.sh", [file] | ["raw", file]) if file.split('.').all(id) => {
            let key = file.split('.').next().ok_or(Unsupported)?;
            format!("hst.sh/raw/{key}")
        }
        ("paste.gg", ["p", user, key]) if id(user) && id(key) => {
            body = Body::PasteGg;
            format!("api.paste.gg/v1/pastes/{key}?full=true")
        }
        _ => return Err(Unsupported),
    };
    Ok(RawSource {
        url: format!("https://{address}"),
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ca_t30_01_links_viram_destinos_fixos() {
        for (link, raw) in [
            ("mclo.gs/abc", "api.mclo.gs/1/raw/abc"),
            ("gnomebot.dev/paste/mclogs/abc", "api.mclo.gs/1/raw/abc"),
            ("p.kdan.dev/abc", "api.mclo.gs/1/raw/abc"),
            ("paste.kostromdan.dev/mclogs/abc", "api.mclo.gs/1/raw/abc"),
            ("PasteBin.com/xyz", "pastebin.com/raw/xyz"),
            ("paste.ee/p/xyz", "paste.ee/r/xyz"),
            (
                "gist.github.com/test-1/abc",
                "gist.githubusercontent.com/test-1/abc/raw",
            ),
            ("0x0.st/a-b.log", "0x0.st/a-b.log"),
            ("hst.sh/xyz.txt", "hst.sh/raw/xyz"),
            (
                "paste.gg/p/anonymous/abc",
                "api.paste.gg/v1/pastes/abc?full=true",
            ),
        ] {
            for input in [link.to_owned(), format!(" HTTPS://{link}/?a=1#linha ")] {
                let source = resolve(&input).unwrap();
                assert_eq!(source.url, format!("https://{raw}"));
                assert_eq!(source.body == Body::PasteGg, link.starts_with("paste.gg"));
            }
        }
    }

    #[test]
    fn ca_t30_01_recusa_antes_do_download() {
        assert_eq!(
            try_resolve("https://hastebin.com/xyz"),
            Err(Rejection::LoginRequired)
        );
        for link in [
            "http://mclo.gs/a",
            "file:///a",
            "mclo.gs.evil/a",
            "mclo.gs:443/a",
            "mclo.gs@evil/a",
            "evil@mclo.gs/a",
            "mclo.gs/a/b",
            "0x0.st/..",
            "mclo.gs/",
            "mclo.gs/a%2fb",
            "mclo.gs/a\nb",
            "mclo.gs/a\\b",
            "gist.github.com/../abc",
            "paste.gg/p/u/../abc",
            "https://example.org/a",
            "hst.sh/.log",
            "💡💡/abc",
        ] {
            assert_eq!(try_resolve(link), Err(Rejection::Unsupported), "{link}");
        }
    }
}
