//! Conferência do que, num `.class`, faria o `cafebabe` estourar a pilha ou pedir memória demais.
//! Vem antes de entregar a classe a ele.
//!
//! O `cafebabe` 0.9 lê por recursão, sem limite, tudo o que pode conter a si mesmo: anotação e
//! lista dentro de anotação, e atributos dentro de `Code` e de `Record`. Uma classe feita de
//! propósito estouraria a pilha, o que encerra o app (o `catch_unwind` não segura isso), e uma
//! pilha maior não resolve: 3 bytes por nível dão mais de um milhão de níveis numa classe do
//! tamanho aceito.
//!
//! O constant pool tem o mesmo problema na hora de soltar a memória: o `cafebabe` liga cada entrada
//! à que ela aponta antes de conferir o tipo do alvo, e 65 mil entradas encadeadas são soltas uma
//! dentro da outra. No formato, as referências descem no máximo quatro níveis (ponteiro de método,
//! método, classe, texto); basta então conferir o tipo do alvo de cada uma. O `cafebabe`
//! recusa pelo mesmo motivo, só que tarde demais; nenhuma classe que ele aceita fica de fora aqui.
//!
//! Cada referência a um texto do constant pool também custa uma cópia dele (no `cafebabe` ou em
//! quem lê o resultado). Uma classe de poucos KB que aponta milhares de vezes para o mesmo texto de
//! 64 KB pediria gigabytes: a conferência soma o texto apontado por cada referência e recusa acima
//! de [`MAX_TEXT_BYTES`].
//!
//! O descritor de um método custa mais que o texto: o `cafebabe` o desmonta numa estrutura por
//! parâmetro e guarda duas cópias por método. Um descritor com mais de [`MAX_PARAMETERS`]
//! parâmetros (o limite da JVM) é recusado, e os dos métodos somam [`PARAMETER_BYTES`] por
//! parâmetro no mesmo teto do texto.
//!
//! [`refusal`] percorre só essas estruturas, com pilha própria, **na mesma ordem e com as mesmas
//! contagens do `cafebabe`**. O que ela não entende (classe truncada, etiqueta desconhecida,
//! tamanho que não bate) também é erro lá, no mesmo ponto e sem descer mais; por isso ela para e
//! deixa o `cafebabe` recusar. Nos atributos em que não desce, ela não sabe o que é referência:
//! conta cada par de bytes que aponta para um texto comprido ([`LONG_TEXT`]). Ao atualizar o
//! `cafebabe`, confira se ele passou a descer em mais algum atributo.

use crate::model::IssueKind;

/// Quantas estruturas abertas ao mesmo tempo (membro, atributo, anotação, elemento, lista...).
/// Compiladores ficam longe disso (o máximo em 23 mil classes do JDK 21 e de bibliotecas foi 5): o
/// tipo de uma anotação não pode conter a si mesmo, e `Code` e `Record` não se repetem dentro
/// deles próprios.
const MAX_OPEN: usize = 32;

/// Quanto texto as referências de uma classe podem apontar, somadas (com o custo dos parâmetros
/// dos métodos). Nas 208.952 classes dos 854 jars dos três packs Better MC, o maior texto (uma do
/// Kotlin, de 660 KB) foi 1,4 MB.
const MAX_TEXT_BYTES: usize = 8 * 1024 * 1024;

/// A partir deste tamanho, um texto é contado nos atributos que a conferência não percorre. Abaixo
/// dele, nem uma classe de 4 MB só de referências passa de algumas centenas de MB.
const LONG_TEXT: usize = 128;

/// Quantos parâmetros um método pode declarar na JVM (`long` e `double` valem por dois lá; aqui
/// valem por um, e nada que ela aceita fica de fora).
const MAX_PARAMETERS: usize = 255;

/// O que as duas cópias desmontadas de um parâmetro ocupam no `cafebabe`.
const PARAMETER_BYTES: usize = 64;

/// Por que a classe não pode ir ao `cafebabe`: ler pediria mais recursão do que a pilha de uma
/// thread aguenta com folga, ou mais memória do que um mod de verdade precisa. `None`: pode ir.
pub(crate) fn refusal(bytes: &[u8]) -> Option<IssueKind> {
    match Walker::new(bytes).class() {
        Err(Stop::TooDeep | Stop::WrongReference | Stop::TooManyParameters) => {
            Some(IssueKind::UnreadableClass)
        }
        Err(Stop::TooMuchText) => Some(IssueKind::TooLarge),
        Ok(()) | Err(Stop::NotUnderstood) => None,
    }
}

/// Por que a conferência parou antes do fim.
enum Stop {
    TooDeep,
    /// Entrada do constant pool que aponta para um tipo que o formato não permite ali.
    WrongReference,
    /// As referências somadas pedem mais texto que o teto.
    TooMuchText,
    /// Descritor de método com mais parâmetros que a JVM aceita.
    TooManyParameters,
    /// Classe malformada: quem decide é o `cafebabe`.
    NotUnderstood,
}

/// Atributos em que o `cafebabe` desce.
#[derive(Clone, Copy)]
enum Nesting {
    Annotations,
    ParameterAnnotations,
    TypeAnnotations,
    AnnotationDefault,
    Code,
    Record,
}

impl Nesting {
    fn from_name(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"RuntimeVisibleAnnotations" | b"RuntimeInvisibleAnnotations" => Self::Annotations,
            b"RuntimeVisibleParameterAnnotations" | b"RuntimeInvisibleParameterAnnotations" => {
                Self::ParameterAnnotations
            }
            b"RuntimeVisibleTypeAnnotations" | b"RuntimeInvisibleTypeAnnotations" => {
                Self::TypeAnnotations
            }
            b"AnnotationDefault" => Self::AnnotationDefault,
            b"Code" => Self::Code,
            b"Record" => Self::Record,
            _ => return None,
        })
    }
}

/// O que se repete dentro de uma estrutura aberta.
#[derive(Clone, Copy)]
enum Item {
    /// Campo ou método.
    Member,
    /// Atributo; ao voltar de um em que se desceu, a posição tem de ser o fim declarado.
    Attribute {
        end: Option<usize>,
    },
    /// Componente de `Record`.
    Component,
    /// Lista de anotações de um parâmetro.
    Parameter,
    Annotation,
    TypeAnnotation,
    /// Par nome e valor de uma anotação.
    Element,
    /// Valor de uma lista.
    Value,
}

/// Estrutura aberta: o que falta ler dela.
struct Open {
    item: Item,
    left: u16,
}

/// Tipos de entrada do constant pool (JVMS §4.4) que outra entrada aponta.
mod tag {
    pub(super) const UTF8: u8 = 1;
    pub(super) const CLASS: u8 = 7;
    pub(super) const FIELD: u8 = 9;
    pub(super) const METHOD: u8 = 10;
    pub(super) const INTERFACE_METHOD: u8 = 11;
    pub(super) const NAME_AND_TYPE: u8 = 12;
}

/// Quantos parâmetros o texto tem, lido como descritor de método (zero se não for um). Para no
/// primeiro que passa de [`MAX_PARAMETERS`]; num descritor malformado, conta os que o `cafebabe`
/// desmontaria antes de recusar.
fn parameters_of(text: &[u8]) -> usize {
    let Some(mut rest) = text.strip_prefix(b"(") else {
        return 0;
    };
    let mut count = 0;
    while count <= MAX_PARAMETERS {
        let skip = match rest.first() {
            None | Some(b')') => break,
            Some(b'[') => {
                rest = &rest[1..];
                continue;
            }
            Some(b'L') => rest
                .iter()
                .position(|&byte| byte == b';')
                .map_or(rest.len(), |end| end + 1),
            Some(_) => 1,
        };
        rest = &rest[skip..];
        count += 1;
    }
    count
}

/// Referência de uma entrada do constant pool a outra.
struct Reference {
    source: usize,
    target: u16,
    /// Tipos que o formato permite no alvo.
    allowed: &'static [u8],
}

struct Walker<'a> {
    bytes: &'a [u8],
    pos: usize,
    /// Por índice do constant pool: o atributo que aquele texto nomeia, se for dos que descem.
    names: Vec<Option<Nesting>>,
    /// Por índice do constant pool: quantos bytes de texto uma referência àquela entrada alcança.
    sizes: Vec<usize>,
    /// Por índice do constant pool: quantos parâmetros tem o texto, lido como descritor de método.
    parameters: Vec<usize>,
    /// O texto que as referências lidas até aqui alcançam, somado (com o custo dos parâmetros).
    text: usize,
    open: Vec<Open>,
}

impl<'a> Walker<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            names: Vec::new(),
            sizes: Vec::new(),
            parameters: Vec::new(),
            text: 0,
            open: Vec::new(),
        }
    }

    fn class(&mut self) -> Result<(), Stop> {
        self.skip(8)?; // número mágico e versões
        self.constant_pool()?;
        self.skip(2)?; // acesso
        self.reference()?; // esta classe
        self.reference()?; // a mãe
        let interfaces = self.u16()?;
        for _ in 0..interfaces {
            self.reference()?;
        }
        for item in [Item::Member, Item::Member, Item::Attribute { end: None }] {
            self.enter(item)?;
            self.walk()?;
        }
        Ok(())
    }

    fn constant_pool(&mut self) -> Result<(), Stop> {
        let count = usize::from(self.u16()?);
        // Por índice, o tipo da entrada; `None` nos que não têm entrada (o zero e o segundo de
        // `long` e `double`).
        let mut tags = vec![None];
        // Por índice, o tamanho do texto da própria entrada.
        let mut lengths = vec![0];
        // Podem apontar para a frente: só dá para conferir depois de ler tudo.
        let mut references = Vec::new();
        self.names.push(None);
        self.parameters.push(0);
        while tags.len() < count {
            let tag = self.u8()?;
            let mut name = None;
            let mut text = 0;
            let mut parameters = 0;
            // O que vem antes das referências e os tipos permitidos em cada uma.
            let (before, allowed): (usize, &[&'static [u8]]) = match tag {
                tag::UTF8 => {
                    let length = usize::from(self.u16()?);
                    let bytes = self.take(length)?;
                    name = Nesting::from_name(bytes);
                    parameters = parameters_of(bytes);
                    text = length;
                    (0, &[])
                }
                3 | 4 => (4, &[]),
                5 | 6 => (8, &[]),
                tag::CLASS | 8 | 16 | 19 | 20 => (0, &[&[tag::UTF8]]),
                tag::FIELD | tag::METHOD | tag::INTERFACE_METHOD => {
                    (0, &[&[tag::CLASS], &[tag::NAME_AND_TYPE]])
                }
                tag::NAME_AND_TYPE => (0, &[&[tag::UTF8], &[tag::UTF8]]),
                15 => (1, &[&[tag::FIELD, tag::METHOD, tag::INTERFACE_METHOD]]),
                17 | 18 => (2, &[&[tag::NAME_AND_TYPE]]),
                _ => return Err(Stop::NotUnderstood),
            };
            self.skip(before)?;
            for allowed in allowed {
                let target = self.u16()?;
                references.push(Reference {
                    source: tags.len(),
                    target,
                    allowed,
                });
            }
            self.names.push(name);
            self.parameters.push(parameters);
            tags.push(Some(tag));
            lengths.push(text);
            if matches!(tag, 5 | 6) {
                self.names.push(None);
                self.parameters.push(0);
                tags.push(None);
                lengths.push(0);
            }
        }
        let right = |reference: &Reference| {
            let target = tags.get(usize::from(reference.target)).copied().flatten();
            target.is_some_and(|tag| reference.allowed.contains(&tag))
        };
        if !references.iter().all(right) {
            return Err(Stop::WrongReference);
        }
        // O `cafebabe` também desmonta o descritor de um método citado e o de um tipo de método.
        let describes = |reference: &Reference| {
            matches!(
                tags.get(reference.source),
                Some(Some(tag::NAME_AND_TYPE | 16))
            )
        };
        if references
            .iter()
            .any(|r| describes(r) && self.parameters_at(r.target) > MAX_PARAMETERS)
        {
            return Err(Stop::TooManyParameters);
        }
        // Com os tipos certos, as referências descem no máximo quatro níveis: uma volta por nível
        // leva o tamanho dos textos até quem aponta para eles.
        let mut sizes = lengths.clone();
        for _ in 0..4 {
            let mut next = lengths.clone();
            for reference in &references {
                let size = sizes
                    .get(usize::from(reference.target))
                    .copied()
                    .unwrap_or(0);
                if let Some(total) = next.get_mut(reference.source) {
                    *total = total.saturating_add(size);
                }
            }
            sizes = next;
        }
        self.sizes = sizes;
        // Cada entrada composta é lida com os textos dela (`constantpool_iter`).
        for reference in &references {
            self.charge(reference.target)?;
        }
        Ok(())
    }

    /// Soma o texto alcançado por uma referência à entrada `index`.
    fn charge(&mut self, index: u16) -> Result<(), Stop> {
        let size = self.sizes.get(usize::from(index)).copied().unwrap_or(0);
        self.add(size)
    }

    fn add(&mut self, bytes: usize) -> Result<(), Stop> {
        self.text = self.text.saturating_add(bytes);
        if self.text > MAX_TEXT_BYTES {
            return Err(Stop::TooMuchText);
        }
        Ok(())
    }

    fn parameters_at(&self, index: u16) -> usize {
        self.parameters
            .get(usize::from(index))
            .copied()
            .unwrap_or(0)
    }

    /// Lê o descritor de um campo ou método: o texto e, no de método, os parâmetros.
    fn descriptor(&mut self) -> Result<(), Stop> {
        let index = self.u16()?;
        let parameters = self.parameters_at(index);
        if parameters > MAX_PARAMETERS {
            return Err(Stop::TooManyParameters);
        }
        self.charge(index)?;
        self.add(parameters * PARAMETER_BYTES)
    }

    /// Lê o índice de uma entrada do constant pool e soma o texto dela.
    fn reference(&mut self) -> Result<(), Stop> {
        let index = self.u16()?;
        self.charge(index)
    }

    /// Num trecho que a conferência não interpreta, soma cada par de bytes que apontaria para um
    /// texto comprido.
    fn charge_long_texts(&mut self, start: usize, end: usize) -> Result<(), Stop> {
        let bytes: &'a [u8] = self.bytes;
        for pair in bytes.get(start..end).unwrap_or_default().windows(2) {
            let index = u16::from_be_bytes([pair[0], pair[1]]);
            let size = self.sizes.get(usize::from(index)).copied().unwrap_or(0);
            if size >= LONG_TEXT {
                self.charge(index)?;
            }
        }
        Ok(())
    }

    /// Percorre o que está aberto até o fim.
    fn walk(&mut self) -> Result<(), Stop> {
        while let Some(open) = self.open.last_mut() {
            if let Item::Attribute { end: expected } = &mut open.item
                && expected.take().is_some_and(|end| end != self.pos)
            {
                return Err(Stop::NotUnderstood);
            }
            if open.left == 0 {
                self.open.pop();
                continue;
            }
            open.left -= 1;
            match open.item {
                Item::Member => {
                    self.skip(2)?; // acesso
                    self.reference()?; // nome
                    self.descriptor()?;
                    self.enter(Item::Attribute { end: None })?;
                }
                Item::Component => {
                    self.reference()?; // nome
                    self.reference()?; // descritor
                    self.enter(Item::Attribute { end: None })?;
                }
                Item::Attribute { .. } => self.attribute()?,
                Item::Parameter => self.enter(Item::Annotation)?,
                Item::Annotation => self.annotation()?,
                Item::TypeAnnotation => {
                    self.type_annotation_target()?;
                    self.annotation()?;
                }
                Item::Element => {
                    self.reference()?; // nome
                    self.value()?;
                }
                Item::Value => self.value()?,
            }
        }
        Ok(())
    }

    fn attribute(&mut self) -> Result<(), Stop> {
        let index = self.u16()?;
        self.charge(index)?;
        let name = usize::from(index);
        let length = usize::try_from(self.u32()?).map_err(|_| Stop::NotUnderstood)?;
        let end = self
            .pos
            .checked_add(length)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(Stop::NotUnderstood)?;
        let Some(nesting) = self.names.get(name).copied().flatten() else {
            // Os demais não têm nada aninhado; se o conteúdo não bater com o tamanho, o
            // `cafebabe` recusa a classe.
            self.charge_long_texts(self.pos, end)?;
            self.pos = end;
            return Ok(());
        };
        if let Some(open) = self.open.last_mut() {
            open.item = Item::Attribute { end: Some(end) };
        }
        match nesting {
            Nesting::Annotations => self.enter(Item::Annotation),
            Nesting::TypeAnnotations => self.enter(Item::TypeAnnotation),
            Nesting::ParameterAnnotations => {
                let count = self.u8()?;
                self.push(Item::Parameter, u16::from(count))
            }
            Nesting::AnnotationDefault => self.value(),
            Nesting::Record => self.enter(Item::Component),
            Nesting::Code => {
                self.skip(4)?; // pilha e variáveis
                let code = usize::try_from(self.u32()?).map_err(|_| Stop::NotUnderstood)?;
                self.skip(code)?;
                let exceptions = self.u16()?;
                let table = self.pos;
                self.skip(usize::from(exceptions) * 8)?;
                self.charge_long_texts(table, self.pos)?;
                self.enter(Item::Attribute { end: None })
            }
        }
    }

    fn annotation(&mut self) -> Result<(), Stop> {
        self.reference()?; // tipo
        self.enter(Item::Element)
    }

    fn value(&mut self) -> Result<(), Stop> {
        match self.u8()? {
            b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' | b's' | b'c' => self.reference(),
            b'e' => {
                self.reference()?; // tipo da enumeração
                self.reference() // constante
            }
            b'@' => self.annotation(),
            b'[' => self.enter(Item::Value),
            _ => Err(Stop::NotUnderstood),
        }
    }

    fn type_annotation_target(&mut self) -> Result<(), Stop> {
        match self.u8()? {
            0x13..=0x15 => {}
            0x00 | 0x01 | 0x16 => self.skip(1)?,
            0x10..=0x12 | 0x17 | 0x42..=0x46 => self.skip(2)?,
            0x47..=0x4B => self.skip(3)?,
            0x40 | 0x41 => {
                let ranges = self.u16()?;
                self.skip(usize::from(ranges) * 6)?;
            }
            _ => return Err(Stop::NotUnderstood),
        }
        let path = self.u8()?;
        self.skip(usize::from(path) * 2)
    }

    /// Lê a contagem (2 bytes) e abre a estrutura.
    fn enter(&mut self, item: Item) -> Result<(), Stop> {
        let left = self.u16()?;
        self.push(item, left)
    }

    fn push(&mut self, item: Item, left: u16) -> Result<(), Stop> {
        if self.open.len() >= MAX_OPEN {
            return Err(Stop::TooDeep);
        }
        self.open.push(Open { item, left });
        Ok(())
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Stop> {
        let end = self.pos.checked_add(length).ok_or(Stop::NotUnderstood)?;
        let taken = self.bytes.get(self.pos..end).ok_or(Stop::NotUnderstood)?;
        self.pos = end;
        Ok(taken)
    }

    fn skip(&mut self, length: usize) -> Result<(), Stop> {
        self.take(length).map(|_| ())
    }

    fn u8(&mut self) -> Result<u8, Stop> {
        self.array().map(|[byte]| byte)
    }

    fn u16(&mut self) -> Result<u16, Stop> {
        self.array().map(u16::from_be_bytes)
    }

    fn u32(&mut self) -> Result<u32, Stop> {
        self.array().map(u32::from_be_bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Stop> {
        self.take(N)?.try_into().map_err(|_| Stop::NotUnderstood)
    }
}
