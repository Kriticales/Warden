//! Conferência do que, num `.class`, faria o `cafebabe` estourar a pilha. Vem antes de entregar a
//! classe a ele. Fica aqui porque as duas crates que leem classes, `warden-mixin` e
//! `warden-security`, dependem desta.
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
//! [`class_may_overflow`] percorre só essas estruturas, com pilha própria, **na mesma ordem e com as
//! mesmas contagens do `cafebabe`**. O que ela não entende (classe truncada, etiqueta desconhecida,
//! tamanho que não bate) também é erro lá, no mesmo ponto e sem descer mais; por isso ela para e
//! deixa o `cafebabe` recusar. Ao atualizar o `cafebabe`, confira se ele passou a descer em mais
//! algum atributo.

/// Quantas estruturas abertas ao mesmo tempo (membro, atributo, anotação, elemento, lista...).
/// Compiladores ficam longe disso (o máximo em 23 mil classes do JDK 21 e de bibliotecas foi 5): o
/// tipo de uma anotação não pode conter a si mesmo, e `Code` e `Record` não se repetem dentro
/// deles próprios.
const MAX_OPEN: usize = 32;

/// `true` se ler a classe com o `cafebabe` pode pedir mais recursão do que a pilha de uma thread
/// aguenta com folga. Chame sempre antes de entregar a ele uma classe que veio de um jar.
#[must_use]
pub fn class_may_overflow(bytes: &[u8]) -> bool {
    matches!(
        Walker::new(bytes).class(),
        Err(Stop::TooDeep | Stop::WrongReference)
    )
}

/// Por que a conferência parou antes do fim.
enum Stop {
    TooDeep,
    /// Entrada do constant pool que aponta para um tipo que o formato não permite ali.
    WrongReference,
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

/// Referência de uma entrada do constant pool a outra.
struct Reference {
    target: u16,
    /// Tipos que o formato permite no alvo.
    allowed: &'static [u8],
}

struct Walker<'a> {
    bytes: &'a [u8],
    pos: usize,
    /// Por índice do constant pool: o atributo que aquele texto nomeia, se for dos que descem.
    names: Vec<Option<Nesting>>,
    open: Vec<Open>,
}

impl<'a> Walker<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            names: Vec::new(),
            open: Vec::new(),
        }
    }

    fn class(&mut self) -> Result<(), Stop> {
        self.skip(8)?; // número mágico e versões
        self.constant_pool()?;
        self.skip(6)?; // acesso, esta classe e a mãe
        let interfaces = self.u16()?;
        self.skip(usize::from(interfaces) * 2)?;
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
        // Podem apontar para a frente: só dá para conferir depois de ler tudo.
        let mut references = Vec::new();
        self.names.push(None);
        while tags.len() < count {
            let tag = self.u8()?;
            let mut name = None;
            // O que vem antes das referências e os tipos permitidos em cada uma.
            let (before, allowed): (usize, &[&'static [u8]]) = match tag {
                tag::UTF8 => {
                    let length = usize::from(self.u16()?);
                    name = Nesting::from_name(self.take(length)?);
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
                references.push(Reference { target, allowed });
            }
            self.names.push(name);
            tags.push(Some(tag));
            if matches!(tag, 5 | 6) {
                self.names.push(None);
                tags.push(None);
            }
        }
        let right = |reference: &Reference| {
            let target = tags.get(usize::from(reference.target)).copied().flatten();
            target.is_some_and(|tag| reference.allowed.contains(&tag))
        };
        if references.iter().all(right) {
            Ok(())
        } else {
            Err(Stop::WrongReference)
        }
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
                    self.skip(6)?; // acesso, nome e descritor
                    self.enter(Item::Attribute { end: None })?;
                }
                Item::Component => {
                    self.skip(4)?; // nome e descritor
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
                    self.skip(2)?; // nome
                    self.value()?;
                }
                Item::Value => self.value()?,
            }
        }
        Ok(())
    }

    fn attribute(&mut self) -> Result<(), Stop> {
        let name = usize::from(self.u16()?);
        let length = usize::try_from(self.u32()?).map_err(|_| Stop::NotUnderstood)?;
        let end = self
            .pos
            .checked_add(length)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(Stop::NotUnderstood)?;
        let Some(nesting) = self.names.get(name).copied().flatten() else {
            // Os demais não têm nada aninhado; se o conteúdo não bater com o tamanho, o
            // `cafebabe` recusa a classe.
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
                self.skip(usize::from(exceptions) * 8)?;
                self.enter(Item::Attribute { end: None })
            }
        }
    }

    fn annotation(&mut self) -> Result<(), Stop> {
        self.skip(2)?; // tipo
        self.enter(Item::Element)
    }

    fn value(&mut self) -> Result<(), Stop> {
        match self.u8()? {
            b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' | b's' | b'c' => self.skip(2),
            b'e' => self.skip(4),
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
