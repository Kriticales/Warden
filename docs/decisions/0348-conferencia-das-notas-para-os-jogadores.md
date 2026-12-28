# ADR-0348: Conferência de chaves nas "Notas para os jogadores" e chaves com algo colado antes

- **Status:** aceita · **Data:** 2026-12-28 · **Origem:** decisão técnica (segunda revisão da W-08, achados 2 a 4)

## Contexto

As "Notas para os jogadores" do Publicar vão para a Release, o `CHANGELOG.md` e a tag num repositório público, e a varredura de segredos (ARCHITECTURE §11.1) só olhava os arquivos do pack. O que sai não volta.

As formas conhecidas de chave começavam com `\b`, e `_` conta como letra: `_ghp_…_` (itálico), `__ghp_…__` (negrito) e `minha_ghp_…` passavam, na publicação e na redação do que vai para a IA (§9.4).

As notas são publicadas como Markdown: `ghp\_…`, uma entidade HTML no lugar de um caractere ou um `*` no meio aparecem para o leitor como a chave inteira, e nenhuma forma conhecida as reconhecia.

## Decisão

1. `publish_run` confere as notas com as mesmas regras dos arquivos (formas conhecidas, nomes de chave e valores do cofre) antes de qualquer pedido de rede. O erro é o `PUBLISH_SECRET_FOUND` que já existe, com o nome do campo no lugar do arquivo.
2. Um `_` colado antes não esconde nenhuma forma. Letra ou número colado antes também não esconde a chave da CurseForge, os tokens do GitHub nem a chave do Google. As `sk-…`, o JWT e o webhook sem `https://` continuam pedindo começo de palavra: sem isso, `task-…` seria acusado.
3. Nas notas, além do texto como está, é conferida uma cópia sem a marcação que parte uma chave: a `\` de escape, as entidades HTML (numéricas e as que valem um caractere de chave ou um invisível), os `*` e os caracteres invisíveis. Nenhuma quebra de linha entra ou sai, para a linha do achado continuar a do campo.
4. A cópia sem marcação é só das notas. Os arquivos do pack são conferidos como estão: neles, `\` e `*` têm outros sentidos.

## Limites conhecidos

Continuam passando nas notas, porque barrar acusaria texto comum ou pediria ler o Markdown como o GitHub o lê:

- espaço (também o espaço sem quebra) ou quebra de linha no meio da chave;
- outra marcação no meio: crases, `~~`, etiquetas e comentários HTML, links;
- chave escrita de outra forma (em pedaços, invertida, em base64).

A conferência pega o descuido, não quem quer publicar uma chave de propósito.

Sem começo de palavra, um texto longo em base64 pode conter por acaso `AIza` seguido de 20 caracteres (perto de 8% de chance por megabyte), e a publicação é barrada apontando a linha.

"Tentar de novo" de uma Release pendente não confere as notas: elas já foram publicadas na tag e no `CHANGELOG.md`.

## Alternativas consideradas

- **Conferir no plano, enquanto a pessoa digita:** pede um comando e um estado de tela novos.
- **Barrar também espaços e quebras no meio:** juntar as palavras cria falsas chaves em texto comum.
- **Converter o Markdown em texto com uma biblioteca:** mais uma dependência, e o resultado ainda dependeria de imitar o GitHub.
- **Manter o `\b` para a chave do Google:** evita o falso positivo em base64, e deixa passar `chaveAIza…` e o `\n` de um texto em JSON.

## Consequências

- Uma publicação com chave nas notas para antes de enviar qualquer coisa; a pessoa apaga a chave do campo e publica de novo.
- A redação da IA troca as mesmas chaves com `_` colado; o `_` continua no texto.
