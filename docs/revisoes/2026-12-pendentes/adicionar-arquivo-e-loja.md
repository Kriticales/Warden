<!-- gerado por gera-pendentes.py -->

# Adicionar mods não aceita o que o pack não vai carregar e não fica preso em "Lendo 0 arquivos"

- **Pacote:** `adicionar-arquivo-e-loja`
- **Gravidade mais alta:** baixa · **Achados:** 6 (gravidade: 6 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** nada
- **Vem antes de:** [`abrir-e-criar-pack`](abrir-e-criar-pack.md), [`adicionar-tela`](adicionar-tela.md), [`mods-iniciais-tudo-ou-nada`](mods-iniciais-tudo-ou-nada.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-project/src/add/local.rs`: pb-117: teste: tests/add_local.rs: pack com índice em subpasta; hoje adiciona, depois recusa sem gravar nada.
- `crates/warden-project/src/add/mod.rs`: pb-117: IndexRules::check recusa caminho fora da pasta do índice com motivo claro, como a exportação já recusa esses packs (native.rs:212).
- `crates/warden-project/tests/add_local.rs`: pb-117: teste: tests/add_local.rs: pack com índice em subpasta; hoje adiciona, depois recusa sem gravar nada.
- `apps/desktop/src/features/add/local/LocalFilesPanel.tsx`: pb-118: Sem nenhum arquivo aceito, mostrar a lista vazia com o aviso que já existe (arquivo.nenhum e arquivo.ignorados), sem esperar a leitura.
- `apps/desktop/src/features/add/local/local.test.tsx`: pb-118: teste: Em local.test.tsx: emitir local-files-dropped com files vazio e ignored 2; não pode haver "Lendo 0 arquivos…" e o aviso dos ignorados…; pb-119: teste: Em local.test.tsx, com a gravação presa: o botão de referência está desabilitado.; pb-120: teste: Em local.test.tsx, no grupo do ui-add-12: link colado, arquivos soltos, trocar o tipo; o tipo escolhido fica e a busca aparece.; pb-122: teste: local.test.tsx: trocar o Tipo e esperar que o aviso suma; hoje fica.
- `apps/desktop/src/features/add/local/FileCard.tsx`: pb-119: disabled={adding} no botão de referência.; pb-122: Mostrar o aviso só quando a pasta de report.inPack.path for a do Tipo escolhido.
- `apps/desktop/src/features/add/AddPanel.tsx`: pb-120: Na troca manual de tipo e em changeFilters, quando a lista de arquivos está aberta e o campo tem um link, limpar o texto. Separar a troca manual da…
- `apps/desktop/src/features/add/common/model.ts`: pb-121: knownSources deixa de contar a fonte cujo aviso é keyMissing; a que está fora do ar continua contando.
- `apps/desktop/src/features/add/common/model.test.ts`: pb-121: teste: Um caso em model.test.ts.
- `apps/desktop/src/features/add/discover/discover.test.tsx`: pb-121: teste: discover.test.tsx:593 com o aviso keyMissing no simulado, como o backend faz: o filtro não aparece.
- `apps/desktop/src/features/add/local/model.ts`: pb-117: o motivo novo em REASONS; pb-122: mostrar o aviso só quando a pasta de report.inPack.path for a do Tipo escolhido
- `apps/desktop/src/i18n/pt-BR/adicionar-arquivo.ts`: pb-117: só a frase erros.indexInSubfolder
- `apps/desktop/src/features/add/dependencies/DependenciesDialog.tsx`: pb-117: só o ApplyError
- `apps/desktop/src/features/add/dependencies/DependenciesDialog.test.tsx`: pb-117: caso novo, no fim

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

No primeiro achado o caminho é recusar com motivo claro: não tente dar suporte a índice em subpasta. Não crie outro CÓDIGO de erro; um MOTIVO novo, sim: INVALID_INPUT com reason indexInSubfolder. Nada do que existe serve: INVALID_INPUT sem motivo mostra "Confira os dados informados para o pack."; INVALID_PACK diz que não foi possível ler o pack; "ignored" culpa uma linha do .packwizignore; e a exportação devolve erro interno (native.rs, indexed_files). O pacote abrir-e-criar-pack vem DEPOIS e leva a frase para as outras telas.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): add/mod.rs antes de mods-iniciais-tudo-ou-nada; AddPanel.tsx antes de adicionar-tela; discover.test.tsx antes de adicionar-tela; DependenciesDialog.tsx antes de abrir-e-criar-pack.

## Achados

### pb-117: Em pack com o índice numa subpasta, o mod adicionado não entra no pack

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `crates/warden-project/src/add/local.rs:125-177; crates/warden-project/src/add/mod.rs:716,765`
- **Também em:** `crates/warden-project/src/add/mod.rs:716,765`, `apps/desktop/src/features/add/dependencies/DependenciesDialog.tsx:232-247`, `apps/desktop/src/features/add/local/model.ts:40-51`

**Resumo.** Num pack com o índice numa subpasta, o mod adicionado parece entrar, mas não entra.

**O defeito.** Em pack com o índice numa subpasta, o mod adicionado não entra no pack. Onde: crates/warden-project/src/add/local.rs:125-177; crates/warden-project/src/add/mod.rs:716,765. Avisos do pacote: No primeiro achado o caminho é recusar com motivo claro: não tente dar suporte a índice em subpasta. Não crie outro CÓDIGO de erro; um MOTIVO novo, sim: INVALID_INPUT com reason indexInSubfolder. Nada do que existe serve: INVALID_INPUT sem motivo mostra "Confira os dados informados para o pack."; INVALID_PACK diz que não foi possível ler o pack; "ignored" culpa uma linha do .packwizignore; e a exportação devolve erro interno (native.rs, indexed_files). O pacote abrir-e-criar-pack vem DEPOIS e leva a frase para as outras telas.

**Quando acontece.** pack.toml aponta para sub/index.toml. Adicionar grava em mods/ da raiz, fora da pasta do índice; o app diz que adicionou e o mod não faz parte do pack.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, por leitura (não executado). | Outra fonte (registro-19): Lido: o caminho é item.kind.folder() + nome em local.rs:855 e 924 e também em add/mod.rs:764 (lojas); IndexRules::check deixa passar o que está fora da pasta do índice (local.rs:155-162). O inventário já soma a pasta do índice (inventory.rs:215, join em 306). O defeito não é só de Adicionar arquivo.

**Plano de conserto.** IndexRules::check recusa caminho fora da pasta do índice com o código INVALID_INPUT, que já existe, e um motivo NOVO, indexInSubfolder (params name e folder). A tela ganha a frase em i18n/pt-BR/adicionar-arquivo.ts (erros.indexInSubfolder): “{{name}} não entraria no pack: a lista de arquivos dele fica na pasta {{folder}}, e só o que está dentro dela faz parte do pack. O Warden não adiciona arquivos a packs assim.” O motivo entra em REASONS (features/add/local/model.ts), e o ApplyError das lojas (DependenciesDialog.tsx:232) passa a mostrar a frase dele, e não só a de "ignored".

**Teste que deve falhar antes do conserto.** tests/add_local.rs: pack com índice em subpasta; hoje adiciona, depois recusa sem gravar nada, com o motivo indexInSubfolder. local.test.tsx e DependenciesDialog.test.tsx: a frase nova aparece, e não a genérica.

**Risco do conserto.** Packs assim deixam de aceitar Adicionar, mas hoje o resultado já não serve.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-29 (&lt;registros da revisão&gt;/para-depois.md:141); registro-19 (docs/revisoes/2026-12-revisao-completa.md:207); s4-101 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1968)

### pb-118: Soltar só arquivos que não são .jar nem .zip deixa a Loja em "Lendo 0 arquivos…" para sempre

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src/features/add/local/LocalFilesPanel.tsx:146-153`

**Resumo.** Soltar só arquivos que não são mods deixa a Loja em "Lendo 0 arquivos…" para sempre.

**O defeito.** Soltar só arquivos que não são .jar nem .zip deixa a Loja em "Lendo 0 arquivos…" para sempre. Onde: apps/desktop/src/features/add/local/LocalFilesPanel.tsx:146-153. Avisos do pacote: No primeiro achado o caminho é recusar com motivo claro: não tente dar suporte a índice em subpasta. Não crie outro CÓDIGO de erro; um MOTIVO novo, sim: INVALID_INPUT com reason indexInSubfolder. Nada do que existe serve: INVALID_INPUT sem motivo mostra "Confira os dados informados para o pack."; INVALID_PACK diz que não foi possível ler o pack; "ignored" culpa uma linha do .packwizignore; e a exportação devolve erro interno (native.rs, indexed_files). O pacote abrir-e-criar-pack vem DEPOIS e leva a frase para as outras telas.

**Quando acontece.** A pessoa solta um .rar ou uma pasta na janela, em Mods ou na Loja: o carregador nunca termina. "Voltar para a busca" sai dali.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, por leitura: AddPanel abre a lista com ignored &gt; 0 e nenhum arquivo; useLocalInspect fica desligada (local/api.ts:24), e no TanStack Query uma consulta desligada e sem dados continua isPending. O Rust manda o evento também sem arquivos aceitos (commands/add_local.rs:191-193).

**Plano de conserto.** Sem nenhum arquivo aceito, mostrar a lista vazia com o aviso que já existe (arquivo.nenhum e arquivo.ignorados), sem esperar a leitura.

**Teste que deve falhar antes do conserto.** Em local.test.tsx: emitir local-files-dropped com files vazio e ignored 2; não pode haver "Lendo 0 arquivos…" e o aviso dos ignorados aparece.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-114 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2622)

### pb-119: Dá para adicionar o mesmo mod duas vezes: como arquivo e como referência

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src/features/add/local/FileCard.tsx:166-176`

**Resumo.** Dá para adicionar o mesmo mod duas vezes, uma como arquivo e outra como referência da loja.

**O defeito.** Dá para adicionar o mesmo mod duas vezes: como arquivo e como referência. Onde: apps/desktop/src/features/add/local/FileCard.tsx:166-176. Avisos do pacote: No primeiro achado o caminho é recusar com motivo claro: não tente dar suporte a índice em subpasta. Não crie outro CÓDIGO de erro; um MOTIVO novo, sim: INVALID_INPUT com reason indexInSubfolder. Nada do que existe serve: INVALID_INPUT sem motivo mostra "Confira os dados informados para o pack."; INVALID_PACK diz que não foi possível ler o pack; "ignored" culpa uma linha do .packwizignore; e a exportação devolve erro interno (native.rs, indexed_files). O pacote abrir-e-criar-pack vem DEPOIS e leva a frase para as outras telas.

**Quando acontece.** Num jar conhecido pela loja, clicar em "Adicionar como arquivo" e logo em "Adicionar como referência": o diálogo abre e o pack pode terminar com o mesmo mod duas vezes, o que impede o jogo de abrir.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: durante a gravação do arquivo local, só o outro botão recebe loading={adding}; o de referência continua ligado.

**Plano de conserto.** disabled={adding} no botão de referência.

**Teste que deve falhar antes do conserto.** Em local.test.tsx, com a gravação presa: o botão de referência está desabilitado. Hoje não está.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-115 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2623)

### pb-120: Loja: com um link no campo e arquivos soltos por cima, trocar o tipo é desfeito sozinho

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src/features/add/AddPanel.tsx:232-258`

**Resumo.** Com um link colado e arquivos soltos por cima, trocar o tipo é desfeito sozinho.

**O defeito.** Loja: com um link no campo e arquivos soltos por cima, trocar o tipo é desfeito sozinho. Onde: apps/desktop/src/features/add/AddPanel.tsx:232-258. Avisos do pacote: No primeiro achado o caminho é recusar com motivo claro: não tente dar suporte a índice em subpasta. Não crie outro CÓDIGO de erro; um MOTIVO novo, sim: INVALID_INPUT com reason indexInSubfolder. Nada do que existe serve: INVALID_INPUT sem motivo mostra "Confira os dados informados para o pack."; INVALID_PACK diz que não foi possível ler o pack; "ignored" culpa uma linha do .packwizignore; e a exportação devolve erro interno (native.rs, indexed_files). O pacote abrir-e-criar-pack vem DEPOIS e leva a frase para as outras telas.

**Quando acontece.** Colar um link do Modrinth, arrastar um jar, trocar o tipo para Shaders: a tela volta sozinha para Mods. Com link direto, o download recomeça. Contraria a resposta 12A do dono (fecha a lista e mostra a busca).

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, por leitura: changeKind e changeFilters fecham a lista, mas o texto continua sendo o link; ModrinthLinkPanel é montado de novo com handled zerado e reabre o link; onModrinthProject (linha 287) volta ao tipo do link.

**Plano de conserto.** Na troca manual de tipo e em changeFilters, quando a lista de arquivos está aberta e o campo tem um link, limpar o texto. Separar a troca manual da troca pedida pelo link, que não pode apagar o texto.

**Teste que deve falhar antes do conserto.** Em local.test.tsx, no grupo do ui-add-12: link colado, arquivos soltos, trocar o tipo; o tipo escolhido fica e a busca aparece. Um caso com filtro.

**Risco do conserto.** Não limpar quando a lista não está aberta.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-112 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2616)

### pb-121: Sem a chave da CurseForge, o filtro Fonte aparece e deixa escolher a CurseForge

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src/features/add/common/model.ts:53-60`

**Resumo.** Sem a chave da CurseForge, o filtro ainda deixa escolher a CurseForge.

**O defeito.** Sem a chave da CurseForge, o filtro Fonte aparece e deixa escolher a CurseForge. Onde: apps/desktop/src/features/add/common/model.ts:53-60. Avisos do pacote: No primeiro achado o caminho é recusar com motivo claro: não tente dar suporte a índice em subpasta. Não crie outro CÓDIGO de erro; um MOTIVO novo, sim: INVALID_INPUT com reason indexInSubfolder. Nada do que existe serve: INVALID_INPUT sem motivo mostra "Confira os dados informados para o pack."; INVALID_PACK diz que não foi possível ler o pack; "ignored" culpa uma linha do .packwizignore; e a exportação devolve erro interno (native.rs, indexed_files). O pacote abrir-e-criar-pack vem DEPOIS e leva a frase para as outras telas.

**Quando acontece.** Sem chave, a pessoa busca "map": aparece o filtro Fonte; ela escolhe CurseForge e não vem resultado nenhum.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: knownSources soma page.warnings, e sem chave a busca devolve o aviso keyMissing (crates/warden-project/src/search/mod.rs:843-850). A SPEC T08 pede o filtro só com as duas fontes ligadas. O teste discover.test.tsx:593 passa porque o simulado não manda o aviso.

**Plano de conserto.** knownSources deixa de contar a fonte cujo aviso é keyMissing; a que está fora do ar continua contando.

**Teste que deve falhar antes do conserto.** discover.test.tsx:593 com o aviso keyMissing no simulado, como o backend faz: o filtro não aparece. Hoje aparece. Um caso em model.test.ts.

**Risco do conserto.** Baixo. Conferir quem mais usa knownSources (só AddPanel.tsx:183).

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-110 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2604,2608)

### pb-122: Aviso de nome repetido não acompanha a troca do Tipo ao adicionar arquivo

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src/features/add/local/FileCard.tsx:90; crates/warden-project/src/add/local.rs:582`
- **Também em:** `crates/warden-project/src/add/local.rs:582`

**Resumo.** O aviso de nome repetido não acompanha a troca do tipo do arquivo.

**O defeito.** Aviso de nome repetido não acompanha a troca do Tipo ao adicionar arquivo. Onde: apps/desktop/src/features/add/local/FileCard.tsx:90; crates/warden-project/src/add/local.rs:582. Avisos do pacote: No primeiro achado o caminho é recusar com motivo claro: não tente dar suporte a índice em subpasta. Não crie outro CÓDIGO de erro; um MOTIVO novo, sim: INVALID_INPUT com reason indexInSubfolder. Nada do que existe serve: INVALID_INPUT sem motivo mostra "Confira os dados informados para o pack."; INVALID_PACK diz que não foi possível ler o pack; "ignored" culpa uma linha do .packwizignore; e a exportação devolve erro interno (native.rs, indexed_files). O pacote abrir-e-criar-pack vem DEPOIS e leva a frase para as outras telas.

**Quando acontece.** O arquivo foi detectado como mod e há um igual em mods/; o usuário troca o Tipo para Resource pack e o aviso de que já existe continua, embora vá para outra pasta.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Mostrar o aviso só quando a pasta de report.inPack.path for a do Tipo escolhido.

**Teste que deve falhar antes do conserto.** local.test.tsx: trocar o Tipo e esperar que o aviso suma; hoje fica.

**Risco do conserto.** O caso contrário (repetido só na pasta nova) segue conferido na gravação.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-30 (&lt;registros da revisão&gt;/para-depois.md:141); s4-99 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1962-1963,1969)
