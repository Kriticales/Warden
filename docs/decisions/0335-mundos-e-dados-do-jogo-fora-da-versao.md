# ADR-0335: Mundos e outros dados do jogo só entram no pack quando ele já os distribui

- **Status:** aceita · **Data:** 2026-12-27 · **Origem:** decisão técnica (revisão completa de dezembro de 2026, achado pa-30, e a revisão do conserto); complementa a [0015](0015-versionamento-sobre-git.md)

## Contexto

O que mantinha os mundos de teste fora era só o `.gitignore` (no histórico) e o `.packwizignore` (no índice). Os dois fazem parte da versão: voltar para uma versão de antes da regra `/saves/` (de um pack importado, por exemplo) troca os dois pelos antigos. O "Salvar versão" seguinte, ou qualquer ação que atualize o índice, punha o mundo no `index.toml` e no histórico. No git isso não se desfaz, e a publicação o levaria para o GitHub e para quem joga.

## Decisão

Em uma frase: **de `saves/`, `screenshots/`, `logs/` e `crash-reports/`, o Warden só guarda e distribui o que o pack já distribuía (o arquivo, ou a pasta inteira onde ele está, como um mundo de exemplo) ou o que o `.gitignore` libera com `!`.**

Em detalhe:

- "Já distribui" é o que o `index.toml` lista **antes** do `refresh`. Um arquivo listado dentro de uma subpasta (`saves/Exemplo/level.dat`) distribui a subpasta toda (`saves/Exemplo/`); um arquivo solto (`screenshots/capa.png`) distribui só ele.
- "Libera" é uma linha `!` do `.gitignore` da raiz que cita a pasta (`!/saves/`, `!saves/Exemplo/**`). Uma negação genérica (`!*/`, `!*.dat`) não libera.
- **No índice:** depois de cada `refresh` da pasta do pack (`PackTransaction`), as entradas novas que não passam pela regra saem do `index.toml`, e o hash dele é atualizado no `pack.toml`. Sai também o que o git ignora, mesmo numa pasta distribuída ou liberada: o índice listaria um arquivo que a versão não tem.
- **No histórico:** um arquivo novo (fora do último commit) que não passa pela regra não entra nas alterações não salvas, nas versões nem nos pontos de segurança. O que já está no último commit continua como está (mudanças e remoções entram). O corte é feito antes de o conteúdo ir para o `.git`.

A caixa dos nomes segue o `core.ignorecase` do repositório, como o `.gitignore`. O `.gitignore` e o `.packwizignore` não são alterados.

## Alternativas consideradas

- Acrescentar as regras ao `.gitignore` e ao `.packwizignore` ao voltar ou ao salvar: mudaria arquivos da versão sem a pessoa pedir, e a pasta deixaria de ficar igual à da versão. Além disso, `/saves/` tiraria também o mundo que o pack distribui, e uma linha por mundo dependeria de o nome dele ser um padrão válido do packwiz.
- Ignorar o `index.toml` só no histórico: o índice listaria um arquivo que a versão não tem.
- Usar as regras do último commit: depois do primeiro "Salvar versão", o último commit passa a ter os arquivos antigos.

## Consequências

- Para distribuir um mundo novo é preciso liberá-lo com `!` no `.gitignore` (e não excluí-lo no `.packwizignore`); apagar as regras dos dois arquivos já não basta. O git não reinclui o que está numa pasta excluída inteira, então `/saves/` tem de virar `/saves/*`, seguido de `!/saves/Exemplo/`.
- Um `refresh` feito por fora, com o packwiz na mão, ainda põe no índice o que o `.packwizignore` não exclui, e aí o pack passa a distribuir. O mesmo vale para um índice que já tinha o mundo antes desta regra. Nos dois casos o mundo aparece nas alterações, e a verificação de higiene aponta dados do jogo no índice.
- Se o Warden for encerrado entre o `refresh` e a limpeza do índice, o índice fica com as entradas a mais, como no caso acima.
