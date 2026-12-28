# ADR-0348: Conferência de chaves nas "Notas para os jogadores" e chaves com algo colado antes

- **Status:** aceita · **Data:** 2026-12-28 · **Origem:** decisão técnica (segunda revisão da W-08, achados 2 a 4; revisão independente desta mudança)

## Contexto

As "Notas para os jogadores" do Publicar vão para a Release, o `CHANGELOG.md` e a tag num repositório público, e a varredura de segredos (ARCHITECTURE §11.1) só olhava os arquivos do pack. O que sai não volta.

As formas conhecidas de chave começavam com `\b`, e `_` conta como letra: `_ghp_…_` (itálico), `__ghp_…__` (negrito) e `minha_ghp_…` passavam, na publicação e na redação do que vai para a IA (§9.4).

As notas são publicadas como Markdown: `ghp\_…`, uma entidade HTML no lugar de um caractere ou um `*` no meio aparecem para o leitor como a chave inteira, e nenhuma forma conhecida as reconhecia.

## Decisão

1. `publish_run` confere as notas com as mesmas regras dos arquivos (formas conhecidas, nomes de chave e valores do cofre) antes de qualquer pedido de rede. O erro é o `PUBLISH_SECRET_FOUND` que já existe, com o nome do campo no lugar do arquivo.
2. Um `_` colado antes não esconde nenhuma forma. Letra ou número colado antes só não esconde a chave da CurseForge (`$2a$…`) e o `github_pat_…`, começos que o acaso não produz. Os outros (`gh?_…`, `AIza…`, `sk-…`, JWT e o webhook sem `https://`) continuam pedindo começo de palavra: sem isso, `task-…` seria acusado, e um texto longo em base64 barraria a publicação por acaso (medição abaixo).
3. Nas notas, além do texto como está, é conferida uma cópia sem a marcação que parte uma chave: a `\` de escape, as entidades HTML (numéricas e as que valem um caractere de chave ou um invisível), os `*` e os caracteres invisíveis. O `*` e o invisível saem de duas formas: somem (juntam a chave que partiram) e viram espaço (senão `**Token**ghp\_…` colaria a palavra na chave). Nenhuma quebra de linha entra ou sai, para a linha do achado continuar a do campo.
4. A cópia sem marcação é só das notas. Os arquivos do pack são conferidos como estão: neles, `\` e `*` têm outros sentidos.
5. O webhook do Discord fica numa expressão à parte das outras formas. Juntos, ele e o `(?:\b|_)` tiravam o pré-filtro da `regex`, e a conferência dos arquivos ficava dezenas de vezes mais lenta. Um teste confere o pré-filtro das duas expressões sem depender do relógio da máquina.

## Medição do acaso

Fração de textos aleatórios de 1 MiB com pelo menos um achado (400 textos de cada tipo, 28/12/2026):

| Forma | base64 comum | base64url |
|---|---|---|
| `AIza…` com letra colada | 4% | 8,5% |
| `AIza…` com começo de palavra ou `_` | 0,2% | 0,2% |
| `gh?_…` com letra colada | 0% | 16% |
| `gh?_…` com começo de palavra ou `_` | 0% | 1% |
| `github_pat_…` com letra colada | 0% | 0% |
| `sk-…` com começo de palavra (como já era) | 0% | 6% |
| `sk-…` com começo de palavra ou `_` | 0% | 13% |

A base64 comum não tem `_` nem `-`; a base64url, rara em arquivos de pack, tem os dois. A linha das `sk-…` é o preço de aceitar o `_`: sem ele, `_sk-…_` de um itálico passaria.

## Medição do tempo

Só as formas de chave sobre os 3,2 MB de logs do corpus da `warden-diagnostics`, em release, 5 repetições (28/12/2026):

| Versão | Tempo |
|---|---|
| antes desta mudança (`main`) | 0,8 a 1,2 ms |
| uma expressão só, com `(?:\b|_)` e o webhook | 520 a 590 ms |
| duas expressões | 1,0 a 1,6 ms |

A redação da IA não mudou de ordem de grandeza: as formas dela já rodavam sem pré-filtro na `main` (1,5 a 1,9 s no mesmo texto; 1,1 a 1,3 s agora).

## Limites conhecidos

Continuam passando nas notas, porque barrar acusaria texto comum ou pediria ler o Markdown como o GitHub o lê:

- espaço (também o espaço sem quebra) ou quebra de linha no meio da chave;
- chave `gh?_…`, `AIza…`, `sk-…` ou JWT com letra ou número colado antes (também o `%3D` de um endereço e o `\n` escrito dentro de um JSON), nas notas, nos arquivos e na redação;
- outra marcação no meio: crases, `~~`, comentário HTML, `<wbr>`, `<b></b>`, `<span>` e outras etiquetas, link em um trecho;
- invisíveis raros no meio, fora da lista conferida (entre eles `&NegativeThinSpace;`, `&af;`, `&InvisibleTimes;`, U+2065, U+115F, U+3164, U+E0020 e U+E0100);
- o `_` de itálico no meio (`_sk_-…`, `$2a$10$_…_`), que também é caractere de chave e por isso não sai;
- chave partida no meio por `*` ou invisível e, ao mesmo tempo, colada por um deles na palavra de antes;
- chave escrita de outra forma (em pedaços, invertida, em base64).

A conferência pega o descuido, não quem quer publicar uma chave de propósito.

Há um alarme falso raro, aceito:

- nas notas, um texto como `**Secret:** https://discord.gg/…`: sem a marcação, vira um nome de chave seguido de um valor longo com letras e números;
- nas notas, nos arquivos e na redação, um nome como `desk_sk-models-pack-for-minecraft-1.20`: o `_sk-` conta como começo de chave.

"Tentar de novo" de uma Release pendente não confere as notas: elas já foram publicadas na tag e no `CHANGELOG.md`.

## Alternativas consideradas

- **Conferir no plano, enquanto a pessoa digita:** pede um comando e um estado de tela novos.
- **Barrar também espaços e quebras no meio:** juntar as palavras cria falsas chaves em texto comum.
- **Converter o Markdown em texto com uma biblioteca:** mais uma dependência, e o resultado ainda dependeria de imitar o GitHub.
- **Aceitar letra colada para `AIza…` e `gh?_…`:** pegaria `chaveAIza…`, que ninguém escreve, ao preço de barrar um pack de verdade por um trecho em base64 que a pessoa não tem como reconhecer.

## Consequências

- Uma publicação com chave nas notas para antes de enviar qualquer coisa; a pessoa apaga a chave do campo e publica de novo.
- A redação da IA troca as mesmas chaves com `_` colado; o `_` continua no texto.
