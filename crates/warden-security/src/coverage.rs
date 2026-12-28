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

/// O que um cabeçalho é para quem lê pelo diretório.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// O diretório mostra este arquivo, do mesmo jeito.
    Listed,
    /// É só um pedaço do conteúdo de outro arquivo, se todos os cabeçalhos do jar tiverem explicação.
    /// Um só sem ela já pode levar quem lê em sequência para o meio de um conteúdo.
    Inside,
    Hidden,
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

    pub(crate) fn place(&mut self, header: &Entry<'_>) -> Place {
        let at = header.local;
        let mut listed = false;
        while let Some(span) = self
            .spans
            .get(self.started)
            .filter(|span| span.from() <= at)
        {
            self.started += 1;
            let mut span = *span;
            listed |= span.from() == at && span.entry.agrees_with(header);
            // Quem lê em sequência acaba este arquivo onde o cabeçalho diz, não onde o diretório diz.
            span.exact &= span.from() != at || span.entry.same_extent(header);
            if let Some(longest) = self.longest {
                if (longest.from(), longest.to) == (span.from(), span.to) {
                    // O mesmo arquivo, com outro nome no diretório, não é outro pedaço do jar.
                    span.exact &= longest.exact;
                } else {
                    self.second = self.second.max(longest.to.min(span.to));
                    if longest.to > span.to {
                        span = longest;
                    }
                }
            }
            self.longest = Some(span);
        }
        // Se outro arquivo se sobrepõe a este, quem lê em sequência pode passar do fim de um para o meio
        // do outro.
        let inside = self.longest.is_some_and(|span| {
            let alone = self.second <= span.from();
            alone && span.exact && span.content <= at && at < span.to
        });
        match (listed, inside) {
            (true, _) => Place::Listed,
            (false, true) => Place::Inside,
            (false, false) => Place::Hidden,
        }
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
            .map(|at| coverage.place(&entry(*at, 100)) != Place::Hidden)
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
        assert_eq!(coverage.place(&entry(0, 99)), Place::Hidden);
        // Quem segue o cabeçalho acaba antes, e o que o diretório chama de conteúdo já é outro arquivo.
        assert_eq!(coverage.place(&entry(139, 1)), Place::Hidden);
        // O mesmo, com dois registros do diretório que só discordam no método.
        let mut deflated = span(0, 100, true);
        deflated.entry.method = 8;
        for spans in [
            [span(0, 100, true), deflated],
            [deflated, span(0, 100, true)],
        ] {
            assert_eq!(explained(&spans, &[0, 60]), [true, false]);
        }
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
            assert_eq!(explained(&spans, &[0, 120, 145]), [true, false, false]);
        }
        // Um dentro do outro.
        let spans = [span(0, 300, true), span(50, 100, true)];
        assert_eq!(explained(&spans, &[120, 250]), [false, false]);
        // Dois registros para o mesmo cabeçalho, com tamanhos diferentes: o mais curto acaba bem onde há
        // outro arquivo, que o mais longo cobriria.
        let spans = [span(0, 60, true), span(0, 300, true)];
        assert_eq!(explained(&spans, &[100]), [false]);
        // Um depois do outro, sem sobra.
        let spans = [span(0, 60, true), span(100, 300, true)];
        assert_eq!(explained(&spans, &[200]), [true]);
    }
}
