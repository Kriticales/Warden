<!-- gerado por gera-pendentes.py -->

# Textos longos em Configs não cobrem nem empurram o que está ao lado

- **Pacote:** `configs-aparencia`
- **Gravidade mais alta:** média · **Achados:** 4 (gravidade: 1 média, 3 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** [`configs-gravacao-avisada`](configs-gravacao-avisada.md) (pendente)
- **Vem antes de:** [`configs-tela`](configs-tela.md), [`e2e-firmes`](e2e-firmes.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/configs/search/search.css`: pb-58: Só em search.css: .cfg-search .hit com grid-template-columns minmax(0,1fr) fit-content(60%), e min-width 0 com overflow-wrap anywhere em hit__key…
- `apps/desktop/e2e/configs-busca.e2e.ts`: pb-58: teste: Em configs-busca.e2e.ts, config com lista de 160 caracteres sem espaço: scrollWidth do painel não passa de clientWidth e as caixas da chave…
- `apps/desktop/src/features/configs/components/codemirror.ts`: pb-59: No tema: trocar o outline de &amp;.cm-focused por um &amp;.cm-focused::after com position absolute, inset 0, borda da mesma cor e espessura, pointer-events…
- `apps/desktop/e2e/configs.e2e.ts`: pb-59: teste: E2E em configs.e2e.ts: com o editor em foco, o estilo ::after existe, cobre a largura toda e tem z-index maior que o de .cm-gutters.; pb-60: teste: E2E em configs.e2e.ts a 1024 px: a altura de .editor__foot é a de uma linha.
- `apps/desktop/src/features/configs/configs.css`: pb-60: Em configs.css, só no rodapé do editor de configs: a situação não quebra (white-space: nowrap, flex: none) e o texto da direita fica numa linha com…
- `apps/desktop/src/features/configs/components/ConfigEditor.tsx`: pb-60: Em configs.css, só no rodapé do editor de configs: a situação não quebra (white-space: nowrap, flex: none) e o texto da direita fica numa linha com…
- `apps/desktop/src/i18n/pt-BR/configs-formulario.ts`: pb-61: só as frases deste achado
- `crates/warden-configs/src/meta/mod.rs`: pb-61: Trocar a frase por "Texto com quebra de linha: edite no texto para manter o jeito do arquivo." Completar o comentário do enum e regenerar o…
- `apps/desktop/src/lib/ipc/bindings.ts`: pb-61: Trocar a frase por "Texto com quebra de linha: edite no texto para manter o jeito do arquivo." Completar o comentário do enum e regenerar o…
- `apps/desktop/src/features/configs/form/ConfigForm.test.tsx`: só o caso da frase nova

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Nenhum desenho novo: só encaixe. Confira por captura em 1366 e 1024 px. Os casos E2E novos vão no fim dos arquivos.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): configs-busca.e2e.ts antes de e2e-firmes; configs.e2e.ts antes de e2e-firmes; ConfigEditor.tsx depois de configs-gravacao-avisada e antes de configs-tela; ConfigForm.test.tsx antes de configs-tela.

## Achados

### pb-58: Buscar nas configs: valor longo sem espaço cobre o nome da chave

- **Gravidade:** média · **Esforço:** P · **Categoria:** ui
- **Onde:** `design/system/components.css:1266-1271; apps/desktop/src/features/configs/search/search.css`
- **Também em:** `apps/desktop/src/features/configs/search/search.css`

**Resumo.** Na busca de configs, um valor comprido sem espaços cobre o nome da opção.

**O defeito.** Buscar nas configs: valor longo sem espaço cobre o nome da chave. Onde: design/system/components.css:1266-1271; apps/desktop/src/features/configs/search/search.css. Avisos do pacote: Nenhum desenho novo: só encaixe. Confira por captura em 1366 e 1024 px. Os casos E2E novos vão no fim dos arquivos.

**Quando acontece.** Buscar um id numa lista como S:blacklist=mod:a,mod:b,... : o valor toma a largura toda, o nome da chave encolhe e fica por baixo, e o painel ganha rolagem lateral.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li .hit (design/system/components.css): grid minmax(0,1fr) auto, sem quebra no valor; search.css não a corrige. Não vi a tela. | LEVANTAMENTO: Sim, por leitura do CSS: a coluna do valor é auto e nada quebra a linha. Não vi a tela.

**Plano de conserto.** Só em search.css: .cfg-search .hit com grid-template-columns minmax(0,1fr) fit-content(60%), e min-width 0 com overflow-wrap anywhere em hit__key, hit__val e hit__ctx.

**Teste que deve falhar antes do conserto.** Em configs-busca.e2e.ts, config com lista de 160 caracteres sem espaço: scrollWidth do painel não passa de clientWidth e as caixas da chave e do valor não se cruzam.

**Risco do conserto.** Baixo; conferir a captura de tela.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-10 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:72 (acab-configs-busca-trecho))

### pb-59: Contorno de foco do editor de configs incompleto à esquerda

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/configs/components/codemirror.ts:76-87`

**Resumo.** O contorno que mostra onde está o teclado no editor de configs fica incompleto do lado esquerdo.

**O defeito.** Contorno de foco do editor de configs incompleto à esquerda. Onde: apps/desktop/src/features/configs/components/codemirror.ts:76-87. Avisos do pacote: Nenhum desenho novo: só encaixe. Confira por captura em 1366 e 1024 px. Os casos E2E novos vão no fim dos arquivos.

**Quando acontece.** Focar o texto de uma config pelo teclado: o retângulo de foco fica aberto do lado esquerdo.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Visto na captura capturas/tronco-101c6da53/44-configs-1024.png: o contorno some em cima da numeração das linhas. Causa por leitura e inferência: o contorno é do .cm-editor, para dentro (-2px), e a coluna de números, fixa e com fundo próprio, é desenhada por cima. Deve acontecer em qualquer largura. | Outra fonte (registro-52): Visto na captura 44-configs-1024.png: o contorno some na faixa dos números de linha. Pela leitura, o contorno é desenhado para dentro (-2px) e a faixa .cm-gutters, com fundo próprio, fica por cima; então não é só em 1024 px.

**Plano de conserto.** No tema: trocar o outline de &amp;.cm-focused por um &amp;.cm-focused::after com position absolute, inset 0, borda da mesma cor e espessura, pointer-events none e z-index acima da coluna de números; outline none no elemento. Conferir com a barra de rolagem e a busca do editor, e no editor do "O que mudou durante o teste", se usar o mesmo tema.

**Teste que deve falhar antes do conserto.** E2E em configs.e2e.ts: com o editor em foco, o estilo ::after existe, cobre a largura toda e tem z-index maior que o de .cm-gutters. Conferir também por captura.

**Risco do conserto.** Baixo; cuidar para o ::after não receber clique.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-45 (para-depois.md:276 (primeira parte)); registro-52 (docs/revisoes/2026-12-revisao-completa.md:255)

### pb-60: Rodapé do editor de configs quebra em duas linhas em 1024 px

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `design/system/components.css:1011; apps/desktop/src/features/configs/components/ConfigEditor.tsx:689-709`
- **Também em:** `apps/desktop/src/features/configs/components/ConfigEditor.tsx:689-709`

**Resumo.** Em janela estreita, a linha de baixo do editor de configs quebra em duas.

**O defeito.** Rodapé do editor de configs quebra em duas linhas em 1024 px. Onde: design/system/components.css:1011; apps/desktop/src/features/configs/components/ConfigEditor.tsx:689-709. Avisos do pacote: Nenhum desenho novo: só encaixe. Confira por captura em 1366 e 1024 px. Os casos E2E novos vão no fim dos arquivos.

**Quando acontece.** Janela de 1024 px com Detalhes aberto: o rodapé dobra de altura e o editor muda de tamanho.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Visto na mesma captura: "Sem alterações" e "Propriedades · UTF-8 · LF · linha 2, coluna 9" quebram com Detalhes aberto. Nada fica escondido. | Outra fonte (registro-53): Visto na mesma captura: "Sem alterações" e "Propriedades · UTF-8 · LF · linha 2, coluna 9" quebram. Nada some nem fica fora da tela.

**Plano de conserto.** Em configs.css, só no rodapé do editor de configs: a situação não quebra (white-space: nowrap, flex: none) e o texto da direita fica numa linha com reticências e o texto inteiro na dica (title). O que sai primeiro é a coluna do cursor.

**Teste que deve falhar antes do conserto.** E2E em configs.e2e.ts a 1024 px: a altura de .editor__foot é a de uma linha. Hoje é a de duas.

**Risco do conserto.** O fim do texto pode ficar cortado em janela estreita; por isso a dica. O botão Salvar que desce de linha, citado nas notas, é outro item, fora desta fonte.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-46 (para-depois.md:276 (segunda parte)); registro-53 (docs/revisoes/2026-12-revisao-completa.md:255)

### pb-61: Formulário de config diz "escrito em várias linhas" de um texto que está numa linha só

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/i18n/pt-BR/configs-formulario.ts:62`

**Resumo.** O formulário diz "escrito em várias linhas" de um texto que está numa linha só.

**O defeito.** Formulário de config diz "escrito em várias linhas" de um texto que está numa linha só. Onde: apps/desktop/src/i18n/pt-BR/configs-formulario.ts:62. Avisos do pacote: Nenhum desenho novo: só encaixe. Confira por captura em 1366 e 1024 px. Os casos E2E novos vão no fim dos arquivos.

**Quando acontece.** Uma mensagem com \n no meio, numa linha só do arquivo. A pessoa lê "Valor escrito em várias linhas", abre o texto e não acha.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: configs-formulario.ts:62; written_items (meta/mod.rs:636) usa o mesmo motivo para \n escapado. O comentário do enum (meta/mod.rs:264) também só fala de várias linhas.

**Plano de conserto.** Trocar a frase por "Texto com quebra de linha: edite no texto para manter o jeito do arquivo." Completar o comentário do enum e regenerar o bindings.ts no mesmo commit.

**Teste que deve falhar antes do conserto.** Teste do formulário em features/configs: campo com motivo multilineValue mostra a frase nova.

**Risco do conserto.** Nenhum; o bindings.ts muda só em comentário.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-109 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:948)
