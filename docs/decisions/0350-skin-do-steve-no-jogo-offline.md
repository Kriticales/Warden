# ADR-0350: O jogador offline aparece com a skin do Steve clássico

- **Status:** aceita · **Data:** 2027-01-02 · **Origem:** pedido do dono ("quero que a skin padrão seja a do Steve"); a forma é decisão técnica

## Contexto

O launcher do Warden é só offline: sem conta, o jogo mostra uma das skins padrão, escolhida pelo `hashCode()` do UUID do jogador. O Warden entregava o UUID que o próprio jogo calcula para o nome, e o nome padrão, `Jogador`, dava Steve até a 1.19.2 e Zuri de braço fino da 1.19.3 em diante.

A regra foi conferida no cliente da Mojang, não de memória: a classe que escolhe a skin foi carregada em Java e respondeu por 100 UUIDs em 30 versões, da 1.8 à 26.4.1 (3.000 respostas, todas de acordo com a tabela). Na 1.7.10 a leitura foi do bytecode: só existe a textura do Steve.

| Versões | Regra do jogo | Steve clássico (braço largo) |
|---|---|---|
| antes da 1.8-pre1 | uma textura só | qualquer UUID |
| 1.8-pre1 a 22w44a (até a 1.19.2) | `hashCode() & 1`: par é Steve, ímpar é Alex | hash par |
| 22w45a (1.19.3) em diante | `floorMod(hashCode(), 18)`: 9 skins de braço fino e as mesmas 9 de braço largo | resto 15 |

As datas de corte saíram dos jars dos snapshots vizinhos (14w34d e 1.8-pre1; 22w44a e 22w45a). Resto 15 numa divisão por 18 só sai de hash ímpar: **nenhum UUID dá o Steve nas duas últimas faixas**.

## Decisão

1. O `--uuid` depende do nome e da faixa da versão aberta, dada pelo `releaseTime` do vanilla, como as outras faixas do launcher.
2. Se o UUID que o jogo calcularia para o nome já dá o Steve clássico naquela faixa, é ele que vai.
3. Senão, vai o mesmo UUID com o último bloco de 32 bits acertado. O `hashCode()` do Java é o XOR dos quatro blocos, então trocar o último basta para levar o hash ao vizinho certo. A conta é direta: não há tentativa, sorteio, gravação nem rede.
4. A versão (3) e a variante continuam as do UUID de partida. A versão 3 importa: as contas da Mojang têm UUID de versão 4, e várias versões do jogo consultam as texturas do UUID na Mojang. Um UUID nosso nunca é o de uma conta de verdade.
5. A redação de dados pessoais troca por `<uuid>` o UUID do nome e os dois derivados. Ela consulta um conjunto, e não uma expressão com todos: com três por jogador, um log de servidor com centenas deles passava do tamanho que a `regex` aceita, e nenhum sumia. A `warden-diagnostics` não depende da `warden-launcher`, então a conta está nas duas, e um teste de propriedade confere que dizem o mesmo.

| `Jogador` | UUID |
|---|---|
| até a 1.19.2 (igual a antes) | `2795c4b4-1ca4-3ec3-b9e1-710a2039743b` |
| 1.19.3 em diante (antes: o de cima) | `2795c4b4-1ca4-3ec3-b9e1-710a20397430` |

## O custo para mundos que já existem

Vale só para quem recebe um UUID diferente do de antes (com `Jogador`, os packs da 1.19.3 em diante). Num mundo de um jogador:

- **Fica:** o mundo, e o inventário do próprio jogo, a posição e a experiência do dono do mundo. O jogo os lê do `level.dat`; da 26.1 em diante, do arquivo do jogador cujo UUID o `level.dat` guarda, e passa a salvar no novo.
- **Recomeça:** as conquistas e as estatísticas (`<uuid>.json` nas pastas `advancements/` e `stats/` do mundo; na 26.x, dentro de `players/`), e o que um mod guardar pelo UUID (progresso de missões, por exemplo; depende do mod). Animais domados e outras entidades com dono guardam o UUID antigo e deixam de reconhecer o jogador.
- **Com mods, pode sumir ou travar** (não testado): item que um mod guarde à parte pelo UUID, como a armadura cosmética do Cosmetic Armor Reworked; baú, máquina ou área trancados no nome do dono; túmulo com os itens de quem morreu. Depende de cada mod.
- Os arquivos antigos continuam no disco.

**Levar um mundo de uma faixa para outra também troca o UUID.** Antes ele era o mesmo em toda versão. Agora, abrir num pack da 1.19.3 ou mais nova um mundo de um pack até a 1.19.2 tem o custo acima, com qualquer nome, também `Jogador`, se o mundo vem da 1.8 à 1.19.2: nenhum UUID dá o Steve nas duas faixas. Se o mundo vem de antes da 1.8, depende do nome. O mesmo custo aparece ao abrir num pack da 1.8 à 1.19.2 um mundo de antes da 1.8 (da 1.7.10, por exemplo), mas só com os nomes que davam a Alex nessa faixa: `Steve` troca de UUID, `Jogador` não. Nenhuma dessas passagens foi testada em jogo; a conclusão sai da regra.

Executado no cliente real, sem loader, da 1.20.1 e da 26.4.1, com o nome `Jogador`: o mesmo mundo, aberto com o UUID antigo (Zuri) e depois com o novo (Steve), manteve itens, nível e posição; conquistas e estatísticas recomeçaram num arquivo novo, ao lado do antigo. O que é dos mods e dos animais domados vem da leitura do código e da forma como guardam o dono, sem teste.

Mudar o nome do jogador nas Configurações já tinha esse mesmo custo.

## Limites

- **Servidor local do teste e qualquer servidor offline:** quem dá o UUID é o servidor, pelo nome. A skin ali continua a do nome: `Jogador` é Steve até a 1.19.2 e Zuri de braço fino da 1.19.3 em diante.
- **Mundo aberto para LAN:** quem abriu o mundo continua Steve, também para os outros. Quem entra sem conta é recusado pelo próprio jogo, que pede autenticação; um mod que tire essa exigência dá ao convidado o UUID do nome.
- Um mod ou pacote de recursos que troque a skin ou a textura do Steve continua valendo.
- Se uma versão futura mudar a lista, a regra precisa de uma faixa nova em `default_skin.rs`.

## Alternativas consideradas

- **Trocar o nome padrão:** só serviria a quem não escolheu nome, nenhum nome dá Steve nas duas faixas com o UUID do jogo, e o nome aparece na tela.
- **Procurar por tentativa um UUID que sirva (hash do nome com um contador):** mesmo resultado, com um laço sem limite certo e um UUID sem relação com o antigo.
- **Um UUID fixo do Warden:** nomes diferentes dividiriam os mesmos dados no mundo.
- **Mod ou pacote de recursos no teste:** mudaria o pack que está sendo testado.
- **Textura no perfil (`--userProperties`):** o argumento só existe nas versões antigas; a 1.20.1 e a 26.4.1 já não o têm.
- **Copiar conquistas e estatísticas para o UUID novo:** o Warden nunca mexe em `saves/`, e os dados dos mods ficariam de fora do mesmo jeito.

## Consequências

- Em mundo de um jogador, o dono vê o Steve clássico em toda versão aceita, com qualquer nome.
- Os UUIDs derivados não podem mudar sem repetir o custo acima: um teste fixa os valores.
