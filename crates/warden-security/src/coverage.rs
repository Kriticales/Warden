//! Se tudo o que há no jar está num diretório.
//!
//! Quem lê o jar em sequência (o Fabric, nos jars embutidos) não olha o diretório: segue os
//! cabeçalhos dos arquivos, um atrás do outro. Nenhum leitor acha um arquivo sem a marca de
//! cabeçalho, então basta conferir todas as marcas do jar: ou são de um arquivo do diretório, ou
//! fazem parte do conteúdo de um, ou alguém pode ver ali um arquivo que o diretório não mostra.

use crate::archive::{Data, Entry};

/// Um arquivo do diretório, e o pedaço do jar que ele ocupa.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Span<'a> {
    entry: Entry<'a>,
    content: u64,
    to: u64,
    /// O conteúdo acaba onde o diretório diz. Se não, pode haver outra coisa no resto do pedaço.
    exact: bool,
}

impl<'a> Span<'a> {
    pub(crate) fn new(entry: Entry<'a>, data: &Data<'_>, exact: bool) -> Self {
        let position = |at: usize| u64::try_from(at).unwrap_or(u64::MAX);
        Self {
            entry,
            content: position(data.at),
            to: position(data.at + data.bytes.len()),
            exact,
        }
    }

    fn from(&self) -> u64 {
        self.entry.local
    }
}

/// Os arquivos do diretório, para comparar com os cabeçalhos, que têm de vir na ordem do jar.
pub(crate) struct Coverage<'a> {
    /// Na ordem do jar.
    spans: Vec<Span<'a>>,
    /// Quantos já começaram.
    started: usize,
    /// Dos que começaram, o que vai mais longe, e até onde vai o segundo.
    longest: Option<Span<'a>>,
    second: u64,
}

impl<'a> Coverage<'a> {
    pub(crate) fn new(mut spans: Vec<Span<'a>>) -> Self {
        spans.sort_by_key(|span| (span.from(), span.to));
        Self {
            spans,
            started: 0,
            longest: None,
            second: 0,
        }
    }

    /// O diretório mostra este arquivo, do mesmo jeito, ou ele é só um pedaço do conteúdo de outro.
    pub(crate) fn explains(&mut self, header: &Entry<'_>) -> bool {
        let at = header.local;
        let mut listed = false;
        while let Some(span) = self
            .spans
            .get(self.started)
            .filter(|span| span.from() <= at)
        {
            self.started += 1;
            // O mesmo arquivo, com outro nome no diretório, não é outro pedaço do jar.
            let longest = self.longest.replace(*span);
            if let Some(longest) =
                longest.filter(|longest| longest.from() != span.from() || longest.to != span.to)
            {
                self.second = self.second.max(longest.to.min(span.to));
                if longest.to > span.to {
                    self.longest = Some(longest);
                }
            }
            listed |= span.from() == at && span.entry.agrees_with(header);
        }
        // Onde dois arquivos se sobrepõem, o fim de um pode cair no meio do outro.
        let inside = self
            .longest
            .is_some_and(|span| span.exact && span.content <= at && at < span.to);
        listed || (inside && self.second <= at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::STORED;

    fn entry(local: u64, size: u64) -> Entry<'static> {
        Entry {
            name: b"a",
            method: STORED,
            compressed_size: size,
            local,
        }
    }

    /// Um arquivo cujo cabeçalho ocupa 40 bytes.
    fn span(local: u64, size: u64, exact: bool) -> Span<'static> {
        Span {
            entry: entry(local, size),
            content: local + 40,
            to: local + 40 + size,
            exact,
        }
    }

    fn explained(spans: &[Span<'static>], headers: &[u64]) -> Vec<bool> {
        let mut coverage = Coverage::new(spans.to_vec());
        headers
            .iter()
            .map(|at| coverage.explains(&entry(*at, 100)))
            .collect()
    }

    #[test]
    fn arquivo_do_diretorio_ou_pedaco_do_conteudo_de_um() {
        let spans = [span(500, 100, true), span(0, 100, true)];
        // O próprio arquivo, o conteúdo dele, o fim, o vão, o seguinte e o cabeçalho do seguinte.
        assert_eq!(
            explained(&spans, &[0, 40, 139, 140, 300, 500, 520, 540, 640]),
            [true, true, true, false, false, true, false, true, false]
        );
    }

    #[test]
    fn descrito_de_outro_jeito_nao_e_o_mesmo() {
        let mut coverage = Coverage::new(vec![span(0, 100, true)]);
        assert!(!coverage.explains(&entry(0, 99)));
        // Um segundo registro do diretório, com outro nome para o mesmo arquivo, não atrapalha.
        let mut renamed = span(0, 100, true);
        renamed.entry.name = b"b";
        for spans in [[span(0, 100, true), renamed], [renamed, span(0, 100, true)]] {
            assert_eq!(explained(&spans, &[0, 60]), [true, true]);
        }
    }

    #[test]
    fn conteudo_que_acaba_antes_ou_se_sobrepoe_nao_explica() {
        assert_eq!(explained(&[span(0, 100, false)], &[0, 60]), [true, false]);
        // O segundo começa dentro do primeiro, que na verdade acaba dentro do segundo.
        for exact in [true, false] {
            let spans = [span(0, 100, exact), span(50, 100, true)];
            assert_eq!(explained(&spans, &[0, 120, 145]), [true, false, true]);
        }
        // Um dentro do outro.
        let spans = [span(0, 300, true), span(50, 100, true)];
        assert_eq!(explained(&spans, &[120, 250]), [false, true]);
    }
}
