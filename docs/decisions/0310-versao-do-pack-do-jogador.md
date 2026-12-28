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
7. **Sem o jar no cache**, um mod do Fabric não é dado como faltando: sai em `unverified`, e a leitura devolve os hashes para quem chama baixar. A linha do OptiFine tem nome de arquivo, mas não muda isso.
8. **Jar solto do jogador:** quando a lista diz o arquivo, só o nome do arquivo mostra que ele é um dos embutidos do pack. O id não basta: uma cópia solta de um mod embutido é "a mais", e costuma ser a causa.
9. **Versão exata com um arquivo quebrado:** o hash diz qual é, mas não há comparação (`comparison: None`).

**O que some do log**

1. Os nomes são aprendidos em todos os arquivos do travamento antes de redigir o primeiro.
2. O nome da pasta da instância some do texto inteiro. Se ele é só versão, loader ou palavra comum do log (`1.20.1`, `Forge`, `Test`), ou o nome de um mod da lista, some só do caminho.
3. A lista de mods é lida da **cópia redigida**, e assim nada do que é mostrado ou guardado vem do texto original. Um marcador no nome do arquivo ou no id (`<jogador>smobs`, para um jogador chamado `Alex`) casa por partes. Só um marcador que pode ser a versão (`<ip>`, `**.**`) conta como "versão escondida".
4. **Versão não é endereço:** nas linhas das listas de mods que a leitura reconhece, quatro números na coluna da versão ou no nome do jar ficam (`jei 15.2.0.20`). Com porta, barra ou arroba, em outra coluna ou em outra linha, somem como sempre. O hash do `pack.toml` no `packwiz.json` também fica inteiro.
5. **UUID da conta** (`GameProfile`, `UUID …`, `playerdata/…`) some, porque leva ao nome numa consulta pública.
6. **Códigos de cor** (`§a`, ANSI) saem da cópia: eles podem separar as letras de um nome.
7. **Nome que o texto não prova** some só do lugar: o autor em `[CHAT] [VIP] Nome: oi` (um mod também escreve `[CHAT] [Mapa] Press: J`) e a pasta de `/media/<nome>/` (pode ser um disco). O de `/run/media/<nome>/` é sempre o usuário, e some do texto inteiro.
8. **Na dúvida, falha.** Um arquivo passa de 10 MB, um travamento traz mais de 20 mil nomes ou uma busca não compila: a redação devolve erro e não há cópia. Nas outras telas, que usam o redator da D-02 sem erro, o texto inteiro vira `<segredo>`.

**Limites conhecidos**

- `Nome was slain by Zombie`, sem nenhum outro sinal do nome no log, continua à vista. As mensagens de morte são dezenas, mudam com o idioma e com os mods, e valem também para animais e monstros com nome. O nome só some dali quando outra linha o apresenta.
- Nomes que continuam à vista quando nenhuma outra linha os apresenta (o jogador do próprio log costuma ser aprendido pelo `Setting user:`; o que sobra tende a ser de outras pessoas do servidor):
  - no chat, sem cargo entre colchetes: `[CHAT] Nome: oi`, `[CHAT] Nome » oi`, `<VIP Nome>`, `<VIP | Nome>`, e um apelido com outros caracteres;
  - no `/list` com cargo (`online: [Dono] Nome`), em `Disconnecting Nome:` e em `Nome issued server command:`;
  - o usuário em `/media/<usuário>` e `/run/media/<usuário>` no fim do caminho, sem barra depois, e em `/mnt/<usuário>`.
- UUIDs de conta escritos de outro jeito também ficam: `UUID [<uuid>]`, `api.mojang.com/user/profiles/<uuid>/names`, `cosmetics for <uuid>`.
- **Pessoa com o nome igual ao id inteiro de um mod** (`Jade`, `create`): o id vira só o marcador e casa com qualquer mod que sobrou. Se há mais alguma diferença, o resultado pode trocar qual mod falta e qual mudou de versão. Com tudo igual, sai certo.
- **A versão do NeoForge 26.x** tem quatro números (`version 26.2.0.88`) e, fora das listas de mods, vira `<ip>` na cópia, a não ser que quem redige informe as versões do pack (`with_known_versions`). Os achados do diagnóstico não mudam.
- **Um arquivo acima de 10 MB** é recusado e derruba a análise de todos os arquivos enviados juntos. O limite da SPEC é o do download por link; aqui ele vale também para o arquivo escolhido, e o `debug.log` de um pack grande pode passar dele.

## Alternativas consideradas

- Ler a lista do texto original e redigir depois cada nome mostrado: um esquecimento bastaria para guardar um dado pessoal.
- Esconder sempre o nome da instância em todo lugar: com o nome padrão do Prism (`1.20.1`), o diagnóstico perderia a versão do Minecraft.
- Escolher pela cobertura: ver o item 2.
- Não trocar o nome do jogador dentro do id de um mod: a cópia mostraria o nome em ids como `alexsmobs`, que podem ser do próprio jogador.
- Esconder no log inteiro qualquer nome de `[CHAT] [X] Nome: …`: palavras comuns sumiriam de pilhas e de nomes de classe.

## Consequências

- A `warden-diagnostics` passa a depender da `warden-versioning` (só leitura).
- Uma instância chamada `Create` continua legível fora do caminho dela, porque é o nome do mod.
- A SPEC não tem texto para o empate nem para a faixa entre 50% e 90%: a W-07 precisa deles do dono.
