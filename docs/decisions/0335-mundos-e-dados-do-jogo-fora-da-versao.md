# ADR-0335: Arquivo novo das pastas de dados do jogo não entra no histórico, com ou sem regra no `.gitignore`

- **Status:** aceita · **Data:** 2026-12-27 · **Origem:** decisão técnica (revisão completa de dezembro de 2026, achado pa-30); complementa a [0015](0015-versionamento-sobre-git.md)

## Contexto

O que mantinha os mundos de teste fora do histórico era só o `.gitignore` da pasta. Ele faz parte da versão: voltar para uma versão de antes da regra `/saves/` (de um pack importado, por exemplo) troca o arquivo pelo antigo, e o "Salvar versão" seguinte gravava os mundos. No git isso não se desfaz, e a publicação os levaria para o GitHub. A volta e os pontos de segurança já se protegiam; salvar e a lista de alterações, não.

## Decisão

Um arquivo **novo** (fora do último commit) de `saves/`, `screenshots/`, `logs/` ou `crash-reports/`, na raiz do pack, não entra nas alterações não salvas, nas versões nem nos pontos de segurança, mesmo sem regra que o exclua. O corte é um só (`PackRepo::game_data`), usado pela comparação com a pasta e pelo que põe os arquivos no índice, antes de o conteúdo ir para o `.git`. Exceções:

- o que já está no último commit continua como está (mudanças e remoções entram);
- o caminho listado no `index.toml`: o pack distribui o arquivo de propósito;
- o que o `.gitignore` da raiz libera com `!` numa linha que cita a pasta (`!/saves/`, `!saves/Exemplo/**`). Uma negação genérica (`!*/`, `!*.dat`) não libera.

A caixa dos nomes segue o `core.ignorecase` do repositório, como o `.gitignore`. O `.gitignore` e o `index.toml` não são alterados.

## Alternativas consideradas

- Acrescentar as regras ao `.gitignore` ao voltar ou ao salvar: mudaria um arquivo da versão sem a pessoa pedir, e a pasta deixaria de ficar igual à da versão.
- Usar as regras do `.gitignore` do último commit: depois do primeiro "Salvar versão", o último commit passa a ter o arquivo antigo.
- Tirar os arquivos do índice depois de `add_all`: o conteúdo já estaria dentro do `.git`.

## Consequências

- Quem quiser guardar um mundo no histórico sem distribuí-lo precisa do `!` no `.gitignore`.
- Um pack cujo `.packwizignore` também não exclui `/saves/` põe o mundo no `index.toml` no `refresh`, e aí ele conta como distribuído. A verificação de higiene já aponta dados do jogo no índice.
