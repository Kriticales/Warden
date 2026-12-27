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
        let length = u16::try_from(text.len()).expect("texto curto");
        let mut entry = vec![1];
        entry.extend(length.to_be_bytes());
        entry.extend(text.as_bytes());
        self.push(entry)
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

/// Uma classe com métodos estáticos, montados um depois do outro.
pub struct ClassGen {
    name: String,
    pool: Pool,
    methods: Vec<(String, Vec<u8>)>,
}

impl ClassGen {
    /// `name`: nome interno, `com/exemplo/Mod`.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            pool: Pool::default(),
            methods: Vec::new(),
        }
    }

    /// Começa um método; as instruções seguintes são dele.
    pub fn method(mut self, name: &str) -> Self {
        self.methods.push((name.to_owned(), Vec::new()));
        self
    }

    fn code(&mut self) -> &mut Vec<u8> {
        &mut self.methods.last_mut().expect("um método aberto").1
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
        let mut methods = Vec::new();
        for (name, mut code) in std::mem::take(&mut self.methods) {
            code.push(0xB1); // return
            let name = self.pool.utf8(&name);
            for value in [0x0009, name, descriptor, 1, code_name] {
                methods.extend(value.to_be_bytes());
            }
            let length = u32::try_from(code.len()).expect("método curto");
            methods.extend((length + 12).to_be_bytes());
            methods.extend(16u16.to_be_bytes()); // pilha
            methods.extend(8u16.to_be_bytes()); // variáveis
            methods.extend(length.to_be_bytes());
            methods.extend(code);
            methods.extend([0; 4]); // sem exceções nem atributos
        }
        let mut out = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 52];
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
