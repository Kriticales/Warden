//! Montador mínimo de `.class` (versão 52, Java 8), sem `javac`. As classes nunca são executadas: o
//! que importa é o formato que a lista procura.

use std::collections::HashMap;

#[derive(Default)]
struct Pool {
    bytes: Vec<u8>,
    count: u16,
    known: HashMap<Vec<u8>, u16>,
}

impl Pool {
    fn push(&mut self, entry: Vec<u8>) -> u16 {
        if let Some(index) = self.known.get(&entry) {
            return *index;
        }
        self.count += 1;
        self.bytes.extend(&entry);
        self.known.insert(entry, self.count);
        self.count
    }

    fn utf8(&mut self, text: &str) -> u16 {
        self.raw_utf8(text.as_bytes())
    }

    fn raw_utf8(&mut self, text: &[u8]) -> u16 {
        let length = u16::try_from(text.len()).expect("texto curto");
        let mut entry = vec![1];
        entry.extend(length.to_be_bytes());
        entry.extend(text);
        self.push(entry)
    }

    /// Acrescenta a entrada mesmo que já exista uma igual.
    fn force(&mut self, tag: &[u8], indexes: &[u16]) {
        self.count += 1;
        self.bytes.extend(tag);
        let indexes = indexes.iter().flat_map(|index| index.to_be_bytes());
        self.bytes.extend(indexes);
    }

    fn pair(&mut self, tag: u8, indexes: &[u16]) -> u16 {
        let mut entry = vec![tag];
        entry.extend(indexes.iter().flat_map(|index| index.to_be_bytes()));
        self.push(entry)
    }

    fn class(&mut self, name: &str) -> u16 {
        let name = self.utf8(name);
        self.pair(7, &[name])
    }

    fn string(&mut self, text: &str) -> u16 {
        let text = self.utf8(text);
        self.pair(8, &[text])
    }

    fn method(&mut self, owner: &str, name: &str, descriptor: &str) -> u16 {
        let owner = self.class(owner);
        let name = self.utf8(name);
        let descriptor = self.utf8(descriptor);
        let signature = self.pair(12, &[name, descriptor]);
        self.pair(10, &[owner, signature])
    }
}

/// Um atributo: nome e conteúdo.
type Attribute = (String, Vec<u8>);

struct Method {
    name: String,
    /// Vêm antes do `Code`.
    attributes: Vec<Attribute>,
    code: Vec<u8>,
}

/// Uma classe com métodos estáticos, montados um depois do outro.
pub struct ClassGen {
    name: String,
    /// Menor e maior, como no arquivo.
    version: (u16, u16),
    pool: Pool,
    methods: Vec<Method>,
}

impl ClassGen {
    /// `name`: nome interno, `com/exemplo/Mod`.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            version: (0, 52),
            pool: Pool::default(),
            methods: Vec::new(),
        }
    }

    pub fn version(mut self, major: u16, minor: u16) -> Self {
        self.version = (minor, major);
        self
    }

    /// Começa um método; as instruções seguintes são dele.
    pub fn method(mut self, name: &str) -> Self {
        self.methods.push(Method {
            name: name.to_owned(),
            attributes: Vec::new(),
            code: Vec::new(),
        });
        self
    }

    /// Põe um atributo no método aberto, antes das instruções.
    pub fn attribute(mut self, name: &str, body: &[u8]) -> Self {
        let method = self.methods.last_mut().expect("um método aberto");
        method.attributes.push((name.to_owned(), body.to_vec()));
        self
    }

    /// Acrescenta textos que o código não usa.
    pub fn unused_texts(mut self, texts: impl IntoIterator<Item = Vec<u8>>) -> Self {
        for text in texts {
            self.pool.raw_utf8(&text);
        }
        self
    }

    /// Acrescenta `count` constantes de texto, todas com o mesmo conteúdo.
    pub fn same_text(mut self, text: &str, count: usize) -> Self {
        let text = self.pool.utf8(text);
        for _ in 0..count {
            self.pool.force(&[8], &[text]);
        }
        self
    }

    /// Acrescenta `count` citações do mesmo método.
    pub fn same_call(mut self, owner: &str, name: &str, count: usize) -> Self {
        let owner = self.pool.class(owner);
        let name = self.pool.utf8(name);
        let descriptor = self.pool.utf8("()V");
        let signature = self.pool.pair(12, &[name, descriptor]);
        for _ in 0..count {
            self.pool.force(&[10], &[owner, signature]);
        }
        self
    }

    /// Empilha um texto com os bytes dados, que podem não ser UTF-8 comum.
    pub fn raw_text(mut self, text: &[u8]) -> Self {
        let text = self.pool.raw_utf8(text);
        let index = self.pool.pair(8, &[text]);
        self.with_index(0x13, index)
    }

    fn code(&mut self) -> &mut Vec<u8> {
        &mut self.methods.last_mut().expect("um método aberto").code
    }

    pub fn raw(mut self, bytes: &[u8]) -> Self {
        self.code().extend(bytes);
        self
    }

    fn with_index(mut self, opcode: u8, index: u16) -> Self {
        self.code().push(opcode);
        self.code().extend(index.to_be_bytes());
        self
    }

    pub fn int(self, value: i32) -> Self {
        if let Ok(small @ -1..=5) = i8::try_from(value) {
            return self.raw(&[(3 + small).cast_unsigned()]);
        }
        if let Ok(byte) = i8::try_from(value) {
            return self.raw(&[0x10, byte.cast_unsigned()]);
        }
        let short = i16::try_from(value).expect("cabe em 16 bits");
        self.with_index(0x11, short.cast_unsigned())
    }

    /// Empilha um texto literal.
    pub fn text(mut self, text: &str) -> Self {
        let index = self.pool.string(text);
        self.with_index(0x13, index)
    }

    /// Chama `dono.metodo(descritor)`; o tipo da chamada não importa para a lista.
    pub fn call(mut self, owner: &str, name: &str, descriptor: &str) -> Self {
        let index = self.pool.method(owner, name, descriptor);
        self.with_index(0xB8, index)
    }

    /// Chama no formato da lista: `dono/Classe.metodo`, com ou sem descritor.
    pub fn call_like(self, pattern: &str) -> Self {
        let (path, descriptor) = match pattern.find('(') {
            Some(at) => pattern.split_at(at),
            None => (pattern, "()V"),
        };
        let (owner, name) = path.rsplit_once('.').expect("dono.metodo");
        let owner = if owner == "*" {
            "com/exemplo/Outra"
        } else {
            owner
        };
        self.call(owner, name, descriptor)
    }

    /// `new String(new byte[]{…})`, com as instruções que o `javac` gera.
    pub fn hidden_text(self, text: &str) -> Self {
        let values: Vec<i32> = text.bytes().map(|b| i32::from(b.cast_signed())).collect();
        self.array_text(8, 0x54, &values, "([B)V")
    }

    /// `new String(new char[]{…})`.
    pub fn hidden_chars(self, text: &str) -> Self {
        let values: Vec<i32> = text.encode_utf16().map(i32::from).collect();
        self.array_text(5, 0x55, &values, "([C)V")
    }

    fn array_text(mut self, kind: u8, store: u8, values: &[i32], constructor: &str) -> Self {
        let string = self.pool.class("java/lang/String");
        self = self.with_index(0xBB, string).raw(&[0x59]);
        self = self
            .int(i32::try_from(values.len()).expect("tamanho"))
            .raw(&[0xBC, kind]);
        for (index, value) in values.iter().enumerate() {
            self = self
                .raw(&[0x59])
                .int(i32::try_from(index).expect("posição"))
                .int(*value)
                .raw(&[store]);
        }
        self.call("java/lang/String", "<init>", constructor)
    }

    pub fn build(mut self) -> Vec<u8> {
        let this = self.pool.class(&self.name);
        let parent = self.pool.class("java/lang/Object");
        let code_name = self.pool.utf8("Code");
        let descriptor = self.pool.utf8("()V");
        let count = u16::try_from(self.methods.len()).expect("poucos métodos");
        // Antes da versão 45.3, a pilha e as variáveis tinham 1 byte, e o tamanho do código, 2.
        let old_layout = self.version.1 == 45 && self.version.0 < 3;
        let mut methods = Vec::new();
        for method in std::mem::take(&mut self.methods) {
            let mut code = method.code;
            code.push(0xB1); // return
            let mut body = Vec::new();
            if old_layout {
                body.extend([16, 8]);
                let length = u16::try_from(code.len()).expect("método curto");
                body.extend(length.to_be_bytes());
            } else {
                body.extend(16u16.to_be_bytes()); // pilha
                body.extend(8u16.to_be_bytes()); // variáveis
                let length = u32::try_from(code.len()).expect("método curto");
                body.extend(length.to_be_bytes());
            }
            body.extend(code);
            body.extend([0; 4]); // sem exceções nem atributos
            let mut attributes: Vec<(u16, Vec<u8>)> = Vec::new();
            for (name, content) in method.attributes {
                attributes.push((self.pool.utf8(&name), content));
            }
            // Um `Code` montado pelo teste entra no lugar do comum.
            if attributes.iter().all(|(name, _)| *name != code_name) {
                attributes.push((code_name, body));
            }
            let name = self.pool.utf8(&method.name);
            let attribute_count = u16::try_from(attributes.len()).expect("poucos atributos");
            for value in [0x0009, name, descriptor, attribute_count] {
                methods.extend(value.to_be_bytes());
            }
            for (name, body) in attributes {
                methods.extend(name.to_be_bytes());
                let length = u32::try_from(body.len()).expect("atributo curto");
                methods.extend(length.to_be_bytes());
                methods.extend(body);
            }
        }
        let mut out = vec![0xCA, 0xFE, 0xBA, 0xBE];
        out.extend(self.version.0.to_be_bytes());
        out.extend(self.version.1.to_be_bytes());
        out.extend((self.pool.count + 1).to_be_bytes());
        out.extend(&self.pool.bytes);
        for value in [0x0021, this, parent, 0, 0, count] {
            out.extend(value.to_be_bytes());
        }
        out.extend(methods);
        out.extend(0u16.to_be_bytes());
        out
    }
}
