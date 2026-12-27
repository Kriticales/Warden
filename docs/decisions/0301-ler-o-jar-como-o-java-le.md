# ADR-0301: Ler o jar como o Java lê, com teto de trabalho

- **Status:** aceita · **Data:** 2026-12-27 · **Origem:** decisão técnica (revisão da tarefa W-01); substitui a parte "Leitura das classes" e os limites da [0300](0300-formato-e-limites-da-lista-de-sinais.md), e troca as bibliotecas que a [0040](0040-seguranca-dos-mods.md) previa

## Contexto

A revisão da W-01 montou jars que o Java 21 roda normalmente e em que a leitura não via nada, ou que fechavam ou travavam o app. As causas eram duas:

- **Líamos de um jeito, e o Java, de outro.** A crate `zip` para no CRC errado e acredita na posição e na quantidade de arquivos que o fim do zip declara. O `cafebabe` recusa a classe inteira por um atributo que a JVM ignora. Cada diferença dessas é um esconderijo, e várias custam 1 ou 2 bytes trocados.
- **O custo dependia do que o jar declarava, não do tamanho dele.** Recursão sem limite, milhares de constantes apontando para o mesmo texto, arquivos sobrepostos no zip e leituras que falhavam sem descontar de limite nenhum.

## Decisão

**Leitores próprios, só do que interessa.** Todos andam em linha reta, sem recursão e sem reservar memória pelo tamanho declarado:

| Parte | O que faz | Por que não a biblioteca |
|---|---|---|
| diretório do zip | acha o fim e o diretório como o `java.util.zip` e o `zipfs`: o diretório é o que vem logo antes do fim, e todos os registros dele contam, até os de nome repetido | a `zip` usa a posição e a contagem declaradas |
| descompactação | `flate2` direto, sem conferir CRC, tamanho declarado nem marca de cifrado; o que saiu antes de um defeito também é lido | a `zip` permite ignorar o CRC, mas não o tamanho declarado |
| instruções | tamanho de cada instrução e as poucas que a lista usa; só o atributo `Code` dos métodos, e até 65.535 bytes, como na JVM | o `cafebabe` desce por recursão, guarda uma estrutura por instrução e recusa a classe por qualquer atributo inválido |

A `zip` continua nos testes, para montar os jars, e o `cafebabe` continua no raio-x de mixins, que precisa das anotações.

**O conteúdo decide o que um arquivo é.** O começo de todos é olhado, inclusive o de imagens e JSON. O nome vale só quando o conteúdo não diz nada.

**Tudo sai de um orçamento por jar**, com o resultado aproveitado ou não: 512 MB descompactados, 50 mil classes e jars, e 4 GB de trabalho (mais ou menos um por byte olhado, por etapa). O cancelamento é conferido a cada 1 MB de trabalho. O limite é em trabalho, e não em segundos, para o mesmo jar dar o mesmo resultado em qualquer computador: o relatório fica em cache pelo hash. Não há tamanho máximo de classe.

**Memória.** Um jar que passa de 64 MB na memória espera a vez, para vários não serem lidos ao mesmo tempo.

**"Não achei nada" e "não consegui olhar tudo" são resultados diferentes.** `JarReport::outcome(origem)` devolve `nothingFound`, `notFullyRead` ou `found` (com `fullyRead`), e a lista de achados não é um campo público: vazia, ela pareceria um jar limpo. Qualquer problema de leitura torna a leitura incompleta. Nos jars mais baixados não apareceu nenhum, então mostrar isso não incomoda quem usa mods comuns.

## Alternativas consideradas

- **Consertar cada caso com as bibliotecas** (conferir antes de entregar a elas, tirar as anotações da classe): cada conferência repetiria o percurso da biblioteca, e uma diferença entre as duas foi justamente o que derrubou o app. Os leitores próprios ficaram menores que as conferências.
- **Recusar o jar em que a leitura da `zip` e a do Java diferem:** só serviria para avisar, e daria para ler.
- **Limite em segundos:** um computador lento mudaria o resultado, e ele iria para o cache.

## Consequências

- Ao mudar qualquer leitor, suba `SCANNER` em `rules.rs`: ele faz parte da versão da lista e invalida o cache.
- Um truque novo que o Java aceite e a leitura não veja é defeito: entra em `tests/hostil.rs`.
- Limites conhecidos, em que a leitura termina **completa** e não vê nada:
  - textos cifrados, montados por contas, letra por letra num `StringBuilder` ou guardados num arquivo de dados;
  - código baixado com o jogo aberto, ou guardado comprimido ou cifrado dentro do jar;
  - um jar embutido com outra coisa antes do zip **e** nome sem `.jar` (com o nome, é aberto);
  - um arquivo que está no zip e não no diretório: o Java não o vê, mas um programa que leia o jar em sequência veria;
  - classes que não são carregadas pelo Java como vieram, porque outro mod as altera na memória.
- Limites conhecidos, em que a leitura sai como **incompleta**: jar que passa do orçamento, jar embutido fundo demais, classe ou compressão malformada.
