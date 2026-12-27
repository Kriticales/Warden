<!-- gerado por gera-pendentes.py -->

# As colunas da Loja ficam alinhadas

- **Pacote:** `adicionar-tela`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** [`mods-imagem-da-curseforge-na-lista`](mods-imagem-da-curseforge-na-lista.md) (pendente), [`adicionar-arquivo-e-loja`](adicionar-arquivo-e-loja.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/add/AddPanel.tsx`: pb-123: Pôr className="tsum" na terceira Skeleton dos dois arquivos (conferir que Skeleton repassa a classe) ou, só no CSS, esconder o terceiro filho das…
- `apps/desktop/src/features/add/discover/DiscoverHome.tsx`: pb-123: Pôr className="tsum" na terceira Skeleton dos dois arquivos (conferir que Skeleton repassa a classe) ou, só no CSS, esconder o terceiro filho das…
- `apps/desktop/src/features/add/AddPanel.test.tsx`: pb-123: teste: Em AddPanel.test.tsx e discover.test.tsx: a terceira barra do carregamento tem a classe tsum.
- `apps/desktop/src/features/add/discover/discover.test.tsx`: pb-123: teste: Em AddPanel.test.tsx e discover.test.tsx: a terceira barra do carregamento tem a classe tsum.
- `apps/desktop/src/features/add/common/add.css`: pb-124: Alargar a coluna Situação para 136 px nas regras de 1000 e 860 px (e na maior, se a medição pedir); o Nome e o Resumo cedem o espaço.
- `apps/desktop/e2e/add-curseforge.e2e.ts`: pb-124: teste: Em add-curseforge.e2e.ts, a borda direita da etiqueta não pode passar da célula.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Só encaixe; confira por captura a 1366 e 1024 px. O nome do mod pode perder até 8 px.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): AddPanel.tsx depois de adicionar-arquivo-e-loja; discover.test.tsx depois de adicionar-arquivo-e-loja; add-curseforge.e2e.ts depois de mods-imagem-da-curseforge-na-lista.

## Achados

### pb-123: Desenho de carregamento da Loja sai desalinhado na janela padrão

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/add/common/add.css:777-785`

**Resumo.** O desenho de carregamento da Loja sai desalinhado na janela padrão.

**O defeito.** Desenho de carregamento da Loja sai desalinhado na janela padrão. Onde: apps/desktop/src/features/add/common/add.css:777-785. Avisos do pacote: Só encaixe; confira por captura a 1366 e 1024 px. O nome do mod pode perder até 8 px.

**Quando acontece.** Janela de 1280 px com o menu do pack aberto: enquanto a busca carrega, cada linha quebra em duas e as barras ficam em colunas trocadas, até os resultados chegarem.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, por leitura. A regra agora é por largura da coluna (@container add até 860 px): a grade fica com 6 colunas e .tsum some, mas ResultsSkeleton (AddPanel.tsx:789) e HomeSkeleton (DiscoverHome.tsx:146) têm 7 filhos, sem a classe. Abaixo de 680 px o terceiro filho já some.

**Plano de conserto.** Pôr className="tsum" na terceira Skeleton dos dois arquivos (conferir que Skeleton repassa a classe) ou, só no CSS, esconder o terceiro filho das linhas de .tbl[aria-busy].

**Teste que deve falhar antes do conserto.** Em AddPanel.test.tsx e discover.test.tsx: a terceira barra do carregamento tem a classe tsum. Medida real só no E2E.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-58 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2373)

### pb-124: "Download manual" passa até 6 px da coluna Situação

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/add/common/add.css:169, 768, 780`

**Resumo.** A etiqueta "Download manual" passa um pouco da coluna dela.

**O defeito.** "Download manual" passa até 6 px da coluna Situação. Onde: apps/desktop/src/features/add/common/add.css:169, 768, 780. Avisos do pacote: Só encaixe; confira por captura a 1366 e 1024 px. O nome do mod pode perder até 8 px.

**Quando acontece.** Loja de mods numa janela estreita com um mod da CurseForge bloqueado: a etiqueta sai da coluna.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, pelo CSS: a coluna tem 128 px nas larguras menores e 132 px na maior. Os 6 px são da medição do pacote; não medi de novo.

**Plano de conserto.** Alargar a coluna Situação para 136 px nas regras de 1000 e 860 px (e na maior, se a medição pedir); o Nome e o Resumo cedem o espaço.

**Teste que deve falhar antes do conserto.** Em add-curseforge.e2e.ts, a borda direita da etiqueta não pode passar da célula.

**Risco do conserto.** O nome do mod perde até 8 px: conferir a captura.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-62 (&lt;registros da revisão&gt;/para-depois.md:99); s6-64 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2984)
