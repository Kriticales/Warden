# ADR-0301: Ler o jar como o Java lê, com teto de trabalho

- **Status:** aceita · **Data:** 2026-12-27 · **Origem:** decisão técnica (revisão da tarefa W-01); substitui a parte "Leitura das classes" e os limites da [0300](0300-formato-e-limites-da-lista-de-sinais.md), e troca as bibliotecas que a [0040](0040-seguranca-dos-mods.md) previa

## Contexto

A revisão da W-01 montou jars que o Java 21 roda normalmente e em que a leitura não via nada, ou que fechavam ou travavam o app. As causas eram duas:

- **Líamos de um jeito, e o Java, de outro.** A crate `zip` para no CRC errado e acredita na posição e na quantidade de arquivos que o fim do zip declara. O `cafebabe` recusa a classe inteira por um atributo que a JVM ignora. Cada diferença dessas é um esconderijo, e várias custam 1 ou 2 bytes trocados.
- **O custo dependia do que o jar declarava, não do tamanho dele.** Recursão sem limite, milhares de constantes apontando para o mesmo texto, arquivos sobrepostos no zip e leituras que falhavam sem descontar de limite nenhum.

A segunda revisão mostrou que "o Java" são vários leitores: cada carregador abre o zip por um caminho, e um jar pode mostrar uma coisa a um e outra a outro.

### Quem lê o jar, e como acha os arquivos

Há três jeitos de achar um arquivo num zip, e todos os carregadores que o Warden suporta usam um deles ou mais. Conferido no código de cada um em 28/12/2026:

| Carregador | Jar do mod | Jar embutido |
|---|---|---|
| Forge 1.7.10 a 1.12.2 (`JarDiscoverer`, `CoreModManager`; LaunchWrapper 1.12, `LaunchClassLoader`) | `JarFile` | só o 1.12 (`LibraryManager`, `ContainedDeps`): o manifesto **em sequência**, e o jar vai para o disco e abre como `JarFile` |
| Forge 1.13 a 1.16.5 (`AbstractJarFileLocator`) | `zipfs` (Java 8) e `JarFile` | não tem |
| Forge 1.17 em diante (`securejarhandler` 1.0 e 2.1, depois `SecureModules`) e NeoForge até o FML 10 (`securejarhandler` 3.0, `JarContentsImpl`) | `zipfs`; o manifesto e as assinaturas, **em sequência** (`JarInputStream`) | `zipfs` sobre o arquivo embutido (`JarInJarDependencyLocator`, JarJar), com o caminho que o `metadata.json` der, de qualquer nome |
| NeoForge a partir do FML 13 (`JarFileContents`) | `JarFile` | tirado para uma pasta, e `JarFile` |
| Fabric Loader até o 0.11 (`ModResolver`) | `zipfs` | copiado para a memória, e `zipfs` |
| Fabric Loader 0.12 em diante (`ModDiscoverer`, `ModCandidateImpl`; conferido no 0.16.10) | `ZipFile`, e `zipfs` para os recursos | **em sequência** (`ZipInputStream`), inclusive o embutido do embutido; depois vai para o disco e abre como o de cima |

| Jeito de ler | Como acha os arquivos | Fonte (OpenJDK 8, 17, 21 e 25) |
|---|---|---|
| `ZipFile` e `JarFile` (também o `java -cp`) | do fim para o começo, o primeiro registro de fim cujo comentário acaba no fim do arquivo **ou** que aponta para um diretório; o diretório é o que vem logo antes dele | `java/util/zip/ZipFile.java`; no 8, `zip_util.c`, que não confere a marca do registro de 64 bits |
| `zipfs` | igual, mas **só** aceita o comentário exato; até o 21, não confere a marca do cabeçalho de cada arquivo | `jdk/nio/zipfs/ZipFileSystem.java`; no 8, `com/sun/nio/zipfs` |
| em sequência (`ZipInputStream` e `JarInputStream`) | do byte zero, um cabeçalho local atrás do outro, com o nome, o método e o tamanho que **eles** dizem; não olha o diretório | `java/util/zip/ZipInputStream.java` |

### Campo por campo

O que cada leitor faz com cada campo dos cabeçalhos, lido no código do OpenJDK 8, 17, 21 e 25 e, onde está dito, no 8u51 (o Java 8 do launcher oficial) e no 8u202. **Provado** quer dizer que um jar montado para isso foi aberto nesse Java; os jars estão em `tests/leitores.rs`. O resto é leitura do código. "Diretório" é o registro no diretório central; "cabeçalho", o que fica antes do conteúdo.

| Campo | Em sequência (`ZipInputStream`) | `ZipFile` | `zipfs` | Warden |
|---|---|---|---|---|
| Marca do cabeçalho | sem ela, acaba | sem ela, erro no arquivo | o 8, o 17 e o 21 não conferem; o 25, sim | sem ela, lê e avisa |
| Marca do registro no diretório | não lê | sem ela, recusa o jar | igual | igual |
| Versão, datas, disco, atributos | ignora | ignora | ignora | ignora |
| Marca de cifrado (bit 0) | para | recusa o jar | recusa | no diretório, ignora e lê; no cabeçalho, nada depois dela existe para quem lê em sequência |
| Tamanho depois do conteúdo (bit 3) | com compressão, acha o fim sozinho; sem, para | ignora | ignora | igual a cada um |
| Método | do cabeçalho; outro que não 0 e 8, para | do diretório; outro, recusa | igual ao `ZipFile` | os dois; outro, avisa |
| CRC | errado, erro **depois** de entregar o conteúdo | ignora | ignora | ignora |
| Tamanho comprimido | ignora: com compressão, acha o fim sozinho | do diretório; **o 8 o ignora no que não tem compressão** e usa o tamanho (provado: 8u202, 8u514) | do diretório | dos dois jeitos |
| Tamanho | sem compressão, é onde o arquivo acaba; negativo vale zero | só informa, fora o caso acima | só informa | igual a cada um |
| Zip64 (`0x0001`) no cabeçalho | se **um** dos dois tamanhos é `0xFFFFFFFF`, **os dois** vêm do campo, que precisa de 16 bytes; com vários campos, vale o **último** (provado: 8, 17, 21, 25) | ignora | só informa | igual a cada um |
| Zip64 no diretório | não lê | só o primeiro campo, e só os valores que são `0xFFFFFFFF`, em ordem; no 8, sem o tamanho comprimido do que não tem compressão, e o campo pode passar do fim (provado: 8) | todos os campos, um depois do outro, e um valor pode passar do fim de um campo (provado: 8, 17, 21, 25) | dos três jeitos |
| Posição | não lê | contada de onde o zip começa; negativa, soma do mesmo jeito | igual, mas **o 8 lê os tamanhos do nome e do campo extra sem somar o que há antes do zip** (provado: 8u202, 8u514) | dos dois jeitos; o do 8 só vira aviso se houver código ali |
| Tamanho do nome e do campo extra | do cabeçalho; passa do fim do jar, para | do cabeçalho, para achar o conteúdo | igual ao `ZipFile` | igual; passa do fim, avisa |
| Nome | do cabeçalho | do diretório; `Main.class/` também serve de `Main.class` | do diretório; do 17 em diante, sem barra no começo, repetida ou no fim | os dois; as regras por nome olham também o nome arrumado e sem `META-INF/versions/N/` |
| Nome em UTF-8 (bit 11) ou não | sempre UTF-8, porque nenhum carregador pede outra codificação; inválido, para | igual; inválido, o 17 em diante recusa o jar | igual | lê o arquivo com qualquer nome |
| Nome Unicode (`0x7075`) | ignora (provado: 8, 17, 21, 25) | ignora (provado) | ignora (provado) | ignora |
| Datas no campo extra (`0x000A`, `0x5455`, `0x000D`) | só a data | só a data | só a data; o `0x5455` relê o cabeçalho e pode falhar | ignora |
| Outros campos extras | ignora | ignora | ignora | ignora |
| Fim de 64 bits | não lê | vale se não contradiz o comum; **até a 8u202, vale mesmo contradizendo, se um valor do comum for o maior possível, e só nesse caso** (provado: 8u202; igual no código do 8u51) | igual, e a mesma diferença até a 8u202 (provado: 8u202) | os dois diretórios, se algum leitor usaria cada um |

O Java 8 importa: é o do Forge 1.7.10 a 1.16.5. Do 17 ao 25 as recusas aumentam, e o que um recusa outro ainda abre: por isso o Warden lê e avisa em vez de recusar.

## Decisão

**Leitores próprios, só do que interessa.** Todos andam em linha reta, sem recursão e sem reservar memória pelo tamanho declarado:

| Parte | O que faz | Por que não a biblioteca |
|---|---|---|
| diretório do zip | acha o fim e o diretório como cada leitor acima, e lê todos os que algum deles usaria: o diretório é o que vem logo antes do fim, e todos os registros dele contam, até os de nome repetido | a `zip` usa a posição e a contagem declaradas |
| descompactação | decodificador do deflate próprio, sem conferir CRC, tamanho declarado nem marca de cifrado; o que saiu antes de um defeito também é lido | a `zip` permite ignorar o CRC, mas não o tamanho declarado, e nenhuma biblioteca diz **quantos blocos** passaram (abaixo) |
| instruções | tamanho de cada instrução e as poucas que a lista usa; só o atributo `Code` dos métodos, e até 65.535 bytes, como na JVM | o `cafebabe` desce por recursão, guarda uma estrutura por instrução e recusa a classe por qualquer atributo inválido |

A `zip` continua nos testes, para montar os jars, e o `cafebabe` continua no raio-x de mixins, que precisa das anotações.

**Tudo o que qualquer um desses leitores consegue ver, o Warden olha; onde eles discordam, a leitura é no mínimo "não deu para ler tudo"** (`ambiguousArchive`). Ler a união é o que dá para mostrar de útil, e avisar é preciso porque um jar comum não discorda: só um montado para isso.

- **Dois diretórios.** Se o `ZipFile` e o `zipfs` escolhem registros de fim diferentes, os dois diretórios são lidos.
- **Arquivo fora do diretório.** Nenhum dos três jeitos acha um arquivo sem a marca `PK\x03\x04` no cabeçalho dele, fora o `zipfs` antigo, que vem do diretório. Então o Warden procura essa marca no jar inteiro e nos embutidos. Cada uma tem de ser um arquivo do diretório, com o mesmo nome, método e tamanho, ou estar dentro do conteúdo de um só arquivo, que acabe onde o diretório e o cabeçalho dizem e que nenhum outro invada. Se uma só não for nem uma coisa nem outra, quem lê em sequência pode ir parar no meio de qualquer conteúdo: aí todas as que o diretório não mostra são lidas como ele as leria, e sai o aviso. Assim não importa por onde um leitor em sequência começa. Onde ele **para** importa: "dentro do conteúdo de um só arquivo" depende de o Warden calcular o tamanho desse arquivo pelo cabeçalho exatamente como o `ZipInputStream` calcula (a terceira revisão achou um mod escondido aí). A tabela "Campo por campo" diz como cada leitor lê cada campo.
- **Registro que os leitores entendem de jeitos diferentes.** O tamanho e a posição de um arquivo podem estar no campo extra do zip64, e cada leitor os tira de lá de um jeito. O registro é lido dos três jeitos, e se eles diferem sai o aviso.
- **Embutido sem diretório.** Não abre como jar, mas o Fabric ainda acharia os jars que ele leva: eles são lidos.

**O conteúdo decide o que um arquivo é.** Todos são lidos até o fim, inclusive imagens e JSON, sem ficar na memória: um zip com outra coisa antes também é um zip para o Java, e o que o denuncia é a marca do fim. Isso vale também para uma classe: um zip pode vir depois dela, ou dentro de um atributo que a JVM ignora, e então o arquivo é lido como as duas coisas. O nome vale só quando o conteúdo não diz nada.

**Tudo sai de um orçamento por jar**, com o resultado aproveitado ou não: 512 MB descompactados e guardados, 100 mil classes e jars, e um teto de trabalho (mais ou menos um por byte olhado, por etapa). O cancelamento é conferido a cada 1 MB de trabalho. Um byte comprimido conta por dois, e cada bloco conta 1.024 além dos bytes, porque montar as tabelas dele custa isso: um bloco vazio tem 12 bytes, e com o custo só em bytes um jar de 1,1 MB ocupava o app por 199 s. Contando os blocos, o mesmo jar para no teto. É por isso que o decodificador é próprio: o `flate2` não os informa, e cobrar o bastante por byte comprimido deixaria incompleta a leitura dos mods grandes, de mais de 100 MB. Ele é testado contra a zlib, a que o Java usa, com entradas certas e estragadas. O nome e o campo extra de cada cabeçalho também contam: milhares deles podem apontar para os mesmos 64 KB, e sem isso um jar de 8 MB levava 213 s. O limite é em trabalho, e não em segundos, para o mesmo jar dar o mesmo resultado em qualquer computador: o relatório fica em cache pelo hash. Não há tamanho máximo de classe.

**O teto de trabalho cresce com o arquivo: 512 MB, mais 40 vezes o tamanho do jar, até 4 GB.** Um mod grande precisa de mais, e um jar feito para travar a leitura é pequeno, porque o que o torna lento é repetir ou comprimir muito. Medido nos 433 jars mais baixados em 28/12/2026:

| Os cinco que mais gastam | Tamanho | Gasto | Teto | Uso |
|---|---|---|---|---|
| Cobblemon 1.8.4 (Fabric) | 133,5 MB | 1.501 MB | 4.096 MB | 37% |
| Essential (Forge antigo) | 54,5 MB | 1.172 MB | 2.690 MB | 44% |
| Cobblemon (NeoForge) | 135,1 MB | 1.165 MB | 4.096 MB | 28% |
| Essential (Fabric) | 51,5 MB | 1.129 MB | 2.572 MB | 44% |
| Essential (outra versão) | 50,4 MB | 1.032 MB | 2.528 MB | 41% |

Por megabyte, o que mais gasta é um mod de 1,8 MB (32 vezes o tamanho), e os 40 passam disso. Os 512 MB fixos são para os pequenos, em que o custo de abrir cada arquivo pesa mais. Os 4 GB são o que um jar enorme e hostil ainda pode custar: de 16 a 28 s na VPS, conforme a carga dela, com o cancelamento funcionando. Os outros dois limites também ficam longe: o que mais descompacta usa 192 dos 512 MB, e o que tem mais classes, 27 mil das 100 mil.

**Memória.** Um jar que passa de 64 MB na memória espera a vez, para vários não serem lidos ao mesmo tempo.

**"Não achei nada" e "não consegui olhar tudo" são resultados diferentes.** `JarReport::outcome(origem)` devolve `nothingFound`, `notFullyRead` ou `found` (com `fullyRead`), e a lista de achados não é um campo público: vazia, ela pareceria um jar limpo. Qualquer problema de leitura torna a leitura incompleta. Nos jars mais baixados não apareceu nenhum, então mostrar isso não incomoda quem usa mods comuns. O contrato para quem chama:

- a interface recebe o `Outcome`, nunca o `JarReport`, que em JSON leva a lista de achados;
- um erro de leitura (o arquivo não abre em nenhum leitor do Java, é grande demais ou não deu para ler do disco) nunca é um jar limpo: aparece como "não conferido". Um jar com lixo depois do fim abre, e é lido, até onde o Java o abriria (uns 65.600 bytes).

## Alternativas consideradas

- **Consertar cada caso com as bibliotecas** (conferir antes de entregar a elas, tirar as anotações da classe): cada conferência repetiria o percurso da biblioteca, e uma diferença entre as duas foi justamente o que derrubou o app. Os leitores próprios ficaram menores que as conferências.
- **Imitar cada leitor, um por um** (abrir com o diretório, depois em sequência, e comparar): foi o que deixou passar dois casos, e o próximo leitor abriria outro. Conferir as marcas cobre qualquer ordem de leitura; o que ainda se imita é como cada leitor tira tamanho e posição dos campos, e isso está na tabela "Campo por campo".
- **Recusar o jar em que a leitura da `zip` e a do Java diferem:** só serviria para avisar, e daria para ler.
- **Limite em segundos:** um computador lento mudaria o resultado, e ele iria para o cache.

## Consequências

- Ao mudar qualquer leitor, suba `SCANNER` em `rules.rs`: ele faz parte da versão da lista e invalida o cache.
- Um truque novo que o Java aceite e a leitura não veja é defeito: entra em `tests/hostil.rs`.
- Limites conhecidos, em que a leitura termina **completa** e não vê nada:
  - textos cifrados, montados por contas, letra por letra num `StringBuilder` ou guardados num arquivo de dados;
  - texto montado em bytes numa classe e transformado em texto noutra: as instruções de uma classe só são lidas se ela mesma faz a transformação;
  - texto guardado numa anotação;
  - código baixado com o jogo aberto, ou guardado comprimido ou cifrado dentro do jar;
  - classes que não são carregadas pelo Java como vieram, porque outro mod as altera na memória.
  - **código num arquivo ao lado do jar.** O manifesto pode ter um `Class-Path`, e o `URLClassLoader` do Java carrega classes do arquivo que ele cita, com qualquer nome (provado no Java 8, 17, 21 e 25: um `mod.jar` sem classe nenhuma roda a de `dados.bin`). O `LaunchClassLoader` do Forge até o 1.12 é um `URLClassLoader`; se o Fabric e o Forge novo seguem o `Class-Path`, não foi conferido. A leitura só depende dos bytes de um jar, e não vê o arquivo ao lado. Não vira aviso aqui: 16 dos 433 jars mais baixados declaram um `Class-Path`, e seria alarme falso. Quem conhece a pasta do pack é a W-02: o que um `Class-Path` citar **e existir na pasta** deve ser lido como mais um jar, ou avisado.
- Limites conhecidos, em que a leitura sai como **incompleta**: jar que os carregadores leriam de jeitos diferentes, jar que passa do orçamento, jar embutido fundo demais, classe ou compressão malformada.
