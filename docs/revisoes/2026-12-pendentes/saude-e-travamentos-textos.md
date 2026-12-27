<!-- gerado por gera-pendentes.py -->

# Pequenos acertos de texto e alinhamento em Saúde do pack e Travamentos

- **Pacote:** `saude-e-travamentos-textos`
- **Gravidade mais alta:** baixa · **Achados:** 3 (gravidade: 3 baixas)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/i18n/pt-BR/saude.ts`: pb-145: só as frases deste achado
- `apps/desktop/src/features/diagnostics/health/HealthLosses.tsx`: pb-145: Trocar por pontosRotulo_one e pontosRotulo_other, com count.
- `apps/desktop/src/features/diagnostics/health/Health.test.tsx`: pb-145: teste: Health.test.tsx: perda de 1 deve ter o rótulo "menos 1 ponto".
- `apps/desktop/src/features/diagnostics/health/health.css`: pb-146: Em health.css: .losses + .health-panel__more { margin-left: calc(48px + var(--space-3)); }.
- `apps/desktop/e2e/saude.e2e.ts`: pb-146: teste: Prova: E2E em saude.e2e.ts comparando o começo do rótulo com o do texto do item, ou captura antes e depois.
- `apps/desktop/src/i18n/pt-BR/travamentos.ts`: pb-147: só as frases deste achado
- `apps/desktop/src/features/diagnostics/crashes/CrashesBlock.tsx`: pb-147: Frase completa: "Travamentos dos seus testes, agrupados pela causa".
- `apps/desktop/src/features/diagnostics/crashes/Crashes.test.tsx`: pb-147: teste: Crashes.test.tsx: esperar a frase completa.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Só texto e posição.

## Achados

### pb-145: Leitor de tela diz "menos 1 pontos"

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/i18n/pt-BR/saude.ts:31; apps/desktop/src/features/diagnostics/health/HealthLosses.tsx:231`
- **Também em:** `apps/desktop/src/features/diagnostics/health/HealthLosses.tsx:231`

**Resumo.** O leitor de tela diz "menos 1 pontos".

**O defeito.** Leitor de tela diz "menos 1 pontos". Onde: apps/desktop/src/i18n/pt-BR/saude.ts:31; apps/desktop/src/features/diagnostics/health/HealthLosses.tsx:231. Avisos do pacote: Só texto e posição.

**Quando acontece.** Problema que tira 1 ponto da nota: o leitor fala o plural errado.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. | Outra fonte (registro-37): Lido: pontosRotulo: "menos {{pontos}} pontos", usado em HealthLosses.tsx:231.

**Plano de conserto.** Trocar por pontosRotulo_one e pontosRotulo_other, com count.

**Teste que deve falhar antes do conserto.** Health.test.tsx: perda de 1 deve ter o rótulo "menos 1 ponto".

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-57 (&lt;registros da revisão&gt;/para-depois.md:92); registro-37 (docs/revisoes/2026-12-revisao-completa.md:235); s6-78 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3074)

### pb-146: "Mostrar mais" desalinhado no grupo "Ignorados por você"

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/diagnostics/health/health.css:7-11; apps/desktop/src/features/diagnostics/health/HealthLosses.tsx:209-227`
- **Também em:** `apps/desktop/src/features/diagnostics/health/HealthLosses.tsx:209-227`

**Resumo.** "Mostrar mais" fica desalinhado no grupo "Ignorados por você".

**O defeito.** "Mostrar mais" desalinhado no grupo "Ignorados por você". Onde: apps/desktop/src/features/diagnostics/health/health.css:7-11; apps/desktop/src/features/diagnostics/health/HealthLosses.tsx:209-227. Avisos do pacote: Só texto e posição.

**Quando acontece.** Ignorar 6 avisos e abrir "Ignorados por você": o botão encosta na borda esquerda, fora do alinhamento do texto.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: nas categorias o botão fica dentro de .losses__txt, na segunda coluna; no grupo dos ignorados é irmão da lista, sem o recuo da coluna de pontos (48 px + var(--space-3)).

**Plano de conserto.** Em health.css: .losses + .health-panel__more { margin-left: calc(48px + var(--space-3)); }. Só casa com o grupo dos ignorados, porque nas categorias a lista anterior é .losses__whys. Conferir se o botão tem respiro próprio a descontar.

**Teste que deve falhar antes do conserto.** Teste de unidade não mede posição. Prova: E2E em saude.e2e.ts comparando o começo do rótulo com o do texto do item, ou captura antes e depois.

**Risco do conserto.** Nenhum além da posição.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-27 (para-depois.md:251); s6-80 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3089)

### pb-147: Texto do cartão Travamentos começa sem começo

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/i18n/pt-BR/travamentos.ts:8; apps/desktop/src/features/diagnostics/crashes/CrashesBlock.tsx:105`
- **Também em:** `apps/desktop/src/features/diagnostics/crashes/CrashesBlock.tsx:105`

**Resumo.** O texto do cartão Travamentos começa no meio da frase.

**O defeito.** Texto do cartão Travamentos começa sem começo. Onde: apps/desktop/src/i18n/pt-BR/travamentos.ts:8; apps/desktop/src/features/diagnostics/crashes/CrashesBlock.tsx:105. Avisos do pacote: Só texto e posição.

**Quando acontece.** Sem travamentos, o rodapé diz "dos seus testes, agrupados pela causa.": no protótipo era subtítulo colado ao título.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18). | Outra fonte (pdC-2): Confirmado por leitura: o subtítulo foi escrito para vir colado ao título (design/prototipo-final/screens-pack.js:247), mas o código o põe no começo do rodapé. Aparece com e sem travamentos; não é contagem vazia.

**Plano de conserto.** Frase completa: "Travamentos dos seus testes, agrupados pela causa".

**Teste que deve falhar antes do conserto.** Crashes.test.tsx: esperar a frase completa.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-72 (&lt;registros da revisão&gt;/para-depois.md:207 (fora do intervalo pedido)); pdC-2 (para-depois.md:207)
