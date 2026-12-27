# ADR-0310: Como o Warden acha a versão do pack de um jogador e o que ele esconde do log

- **Status:** aceita · **Data:** 2026-12-27 · **Origem:** decisão técnica (tarefa W-06); completa a [0043](0043-travamento-de-jogador.md)

## Contexto

A ADR-0043 fixou as fontes, a ordem de confiança e os limiares (100%, 90% e 50%). Ao escrever a W-06 com logs reais apareceram casos que ela não decide: entre 50% e 90%, versões que só mudam configs (o log não as distingue), mods opcionais, jars embutidos que o Forge lista como mods, nomes que o crash report do Forge corta, e instâncias chamadas `1.20.1` ou `Create`, cujo nome não pode sumir do log inteiro sem levar junto a versão do Minecraft ou o mod.

## Decisão

**Qual versão**

1. **O hash manda.** O `packFileHash` é comparado com o `pack.toml` publicado e com o salvo de **todas** as versões, não só das 20 mais novas. Se bater, a versão é exata, e a lista de mods do jogo só diz o que mudou na pasta depois.
2. **A escolhida é a que tem menos diferenças** entre as que chegam a 50% (mods a mais, faltando e com outra versão somados). A maior cobertura sozinha escolheria uma versão velha e menor, que o jogador tem inteira.
3. **Empate:** vale a publicada mais nova, e as outras saem em `tied`, para a tela poder dizer.
4. **Entre 50% e 90%** o resultado é `Unsure`: a versão mais parecida e as diferenças, sem afirmar que é ela.
5. **Contas:** opcionais que o jogador não tem ficam fora do total. Versão escondida conta como mod presente; se só os escondidos levam a versão aos 50%, o resultado é "log incompleto". Uma lista cortada no meio também é "log incompleto", e não "outro pack".
6. **Versão atual** é a publicada mais nova (a que o jogador pode ter) ou, sem nenhuma publicada, a salva mais nova.
7. **Sem o jar no cache**, um mod do Fabric não é dado como faltando: sai em `unverified`, e a leitura devolve os hashes para quem chama baixar.

**O que some do log**

1. Os nomes são aprendidos em todos os arquivos do travamento antes de redigir o primeiro.
2. O nome da pasta da instância some do texto inteiro. Se ele é só versão, loader ou palavra comum do log (`1.20.1`, `Forge`, `Test`), ou o nome de um mod da lista, some só do caminho.
3. A lista de mods é lida da **cópia redigida**: um marcador num nome de arquivo (`<ip>`, `<instância>`) vale como pedaço escondido, igual à máscara do mclo.gs. Assim nada do que é mostrado ou guardado vem do texto original.

## Alternativas consideradas

- Ler a lista do texto original e redigir depois cada nome mostrado: um esquecimento bastaria para guardar um dado pessoal.
- Esconder sempre o nome da instância em todo lugar: com o nome padrão do Prism (`1.20.1`), o diagnóstico perderia a versão do Minecraft.
- Escolher pela cobertura: ver o item 2.

## Consequências

- A `warden-diagnostics` passa a depender da `warden-versioning` (só leitura).
- Uma instância chamada `Create` continua legível fora do caminho dela, porque é o nome do mod.
- A SPEC não tem texto para o empate nem para a faixa entre 50% e 90%: a W-07 precisa deles do dono.
