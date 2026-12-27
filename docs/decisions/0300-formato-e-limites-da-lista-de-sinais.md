# ADR-0300: Formato da lista de sinais, leitura das classes e jars sintéticos

- **Status:** aceita · **Data:** 2026-12-27 · **Origem:** decisão técnica (tarefa W-01); detalha a [0040](0040-seguranca-dos-mods.md) e a [0041](0041-lista-de-sinais-embutida.md)

## Contexto

A ADR-0040 decidiu procurar sinais nos jars com `zip` e `cafebabe`, e a ADR-0041, embutir a lista. Faltava decidir o formato das regras, o que fazer com jars feitos para enganar quem os lê e onde ficam os jars de teste. Ao escrever a crate apareceram quatro fatos:

- Parte dos arquivos maliciosos do fractureiser e do Windows Borderless foi publicada **só com SHA-1**, e não com SHA-256.
- O `cafebabe` 0.9 reserva memória para a tabela de um `switch` pelo tamanho que ela **declara**. Uma classe de 100 bytes consegue pedir 16 GB, e falta de memória encerra o app.
- O padrão do estágio 0 do fractureiser é a **ordem** das chamadas num método. O endereço muda, a ordem não.
- Antivírus reconhecem o formato do estágio 0 até num jar que não faz nada. Um jar desses versionado pode ser apagado do computador de quem clona o repositório.

## Decisão

**Formato.** `data/signatures.toml` tem `formato`, `data` e as `[[regra]]`, com `id`, `nivel`, `descricao` e `fonte`. Cada regra tem um só tipo de padrão:

| Tipo | Campos | Onde casa |
|---|---|---|
| de classe | `textos`, `ocultos`, `chamadas`, `sequencia` | tudo na mesma classe; a `sequencia`, em ordem num mesmo método |
| de caminho | `caminhos` | nomes dos arquivos de um jar |
| de hash | `classes_sha256`, `arquivos_sha256`, `arquivos_sha1` | uma classe ou um jar inteiro |

As listas de textos, chamadas e caminhos são "todas estas condições, cada uma com alternativas". Um texto é um trecho contido, um texto exato ou uma expressão regular, que leva um exemplo. O exemplo permite testar cada alternativa sozinha. O SHA-1 entra só para os casos publicados assim: serve para reconhecer um arquivo conhecido, não para confiar em um.

**Leitura das classes** (substituída pela [0301](0301-ler-o-jar-como-o-java-le.md))**.** Um leitor próprio do constant pool, sem recursão, lê todas as classes. O `cafebabe` só abre as que têm algo da lista ou que montam textos a partir de vetores. Antes dele passam duas conferências: a de recursão, que já existia no raio-x de mixins e foi para `warden_jarmeta::class_may_overflow`, e a do tamanho das tabelas de `switch`. Se o `cafebabe` recusar a classe, vale o que o constant pool mostrou, e o relatório avisa que ela não foi lida por inteiro.

**Os dois níveis são sempre guardados.** A leitura não sabe se o jar é oficial, porque a conferência precisa dos hashes que a própria leitura calcula. O relatório guarda sinais e pontos de atenção, e `JarReport::outcome(origem)` esconde os pontos de atenção de um arquivo oficial. Se o jar deixar de ser oficial, não é preciso ler de novo.

**Cache.** A versão da lista é a data, o número do leitor e um pedaço do SHA-256 do arquivo da lista. Qualquer mudança na lista invalida o cache, mesmo que a pessoa esqueça de mudar a data.

**Limites que param no meio não são erro** (os valores são os da [0301](0301-ler-o-jar-como-o-java-le.md))**.** Passar dos 512 MB descompactados ou dos 50 mil arquivos lidos (classes e jars; texturas não contam) termina a leitura e entra no relatório como problema, com o que já foi achado. Só um arquivo que não é zip, ou maior que 1 GB, é erro.

**Jars sintéticos fora do repositório.** Os testes e o `cargo xtask check-signatures` os montam na memória, um por alternativa de cada regra. O `cargo xtask fixtures-security` grava os mesmos em `target/`, para olhar à mão.

**O que é "sinal conhecido".** O padrão tem de vir de um caso publicado e não pode aparecer em mods legítimos. Por isso ficaram de fora seis hashes de classes que parecem ser do modelo de mod do Fabric (`ExampleMod`, `ExampleMixin`, `ExampleClientMixin`), que qualquer mod pode ter iguais (a sétima, do Weedhack, é um carregador de classes e entrou), e viraram pontos de atenção os nomes de pacote comuns.

## Alternativas consideradas

- **Só o `cafebabe`, para tudo:** mais lento, e uma classe malformada de propósito não mostraria nada.
- **Decodificar as instruções com leitor próprio e dispensar o `cafebabe`:** contraria a ADR-0040 e repete o que ele já faz bem. (A revisão mostrou o contrário; ver a [0301](0301-ler-o-jar-como-o-java-le.md).)
- **Sequência de bytes, como o jar-infection-scanner:** quebra se o compilador trocar a ordem das constantes.
- **Aplicar os pontos de atenção só quando o chamador diz que o jar não é oficial:** obrigaria a ler o jar duas vezes ou a guardar dois resultados.
- **Regra para "penalidades escondidas"** (pesquisa R7 §9, item 6, caso Gabou's Libs): não entrou. Não achei publicação que descreva o padrão no código, e "penalidade ativada por condição" descreve metade dos mods de dificuldade. Entra quando houver um caso concreto para copiar.

## Consequências

- Regra nova precisa de `fonte` e, se usar expressão regular, de exemplo. O `check-signatures`, que roda na CI, recusa a que não casa com o próprio jar.
- Cada sinal tem em `tests/casos.rs` os valores copiados de novo da fonte e textos quase iguais que não podem acusar: um jar montado a partir da própria regra não mostra que ela está errada.
- Limites conhecidos: na [0301](0301-ler-o-jar-como-o-java-le.md).
