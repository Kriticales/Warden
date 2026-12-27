<!-- gerado por gera-pendentes.py -->

# No Sensor Sculk, o foco vai para a conversa aberta e a lista não some sozinha

- **Pacote:** `sculk-foco-e-lista`
- **Gravidade mais alta:** baixa · **Achados:** 4 (gravidade: 4 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/diagnostics/ai/SculkPage.tsx`: pb-148: No estado de carregamento, desenhar ChatHead com o título que a lista já tem (list.data) acima do carregador, e manter o mesmo elemento quando a…; pb-149: setDrawer(false) em goNew, nos dois arquivos.
- `apps/desktop/src/features/diagnostics/ai-sem-pack/StandalonePage.tsx`: pb-148: No estado de carregamento, desenhar ChatHead com o título que a lista já tem (list.data) acima do carregador, e manter o mesmo elemento quando a…; pb-149: setDrawer(false) em goNew, nos dois arquivos.
- `apps/desktop/src/features/diagnostics/ai/SculkLayout.test.tsx`: pb-148: teste: Em SculkLayout.test.tsx: clicar numa conversa ainda não lida e, com a resposta chegando, o foco está no título dela.; pb-149: teste: Em SculkLayout.test.tsx: abrir Detalhes, Nova conversa, abrir outra conversa; a gaveta não está na tela.
- `apps/desktop/src/features/diagnostics/ai-sem-pack/StandalonePage.test.tsx`: pb-148: teste: O mesmo em StandalonePage.test.tsx.; pb-149: teste: O mesmo em StandalonePage.test.tsx.
- `apps/desktop/src/lib/scroll-within.ts`: pb-150: Exportar da lib e usar em Thread.tsx.
- `apps/desktop/src/features/diagnostics/ai/Thread.tsx`: pb-150: Exportar da lib e usar em Thread.tsx.
- `apps/desktop/src/features/diagnostics/ai/Ai.test.tsx`: pb-151: teste: Com scrollTo tirado de revealQuestion (sem commit), o teste ajustado falha; o de hoje passa.
- `apps/desktop/src/lib/scroll-within.test.ts`: confere, sem mudar

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Não tome o foco se a pessoa já foi para outro lugar.

## Achados

### pb-148: Sensor Sculk: ao abrir uma conversa pela primeira vez, o foco não vai para o título dela

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/diagnostics/ai/SculkPage.tsx:484-490; apps/desktop/src/features/diagnostics/ai-sem-pack/StandalonePage.tsx:171-177`
- **Também em:** `apps/desktop/src/features/diagnostics/ai-sem-pack/StandalonePage.tsx:171-177`

**Resumo.** Ao abrir uma conversa pela primeira vez, quem usa o teclado ou leitor de tela não é levado ao título dela.

**O defeito.** Sensor Sculk: ao abrir uma conversa pela primeira vez, o foco não vai para o título dela. Onde: apps/desktop/src/features/diagnostics/ai/SculkPage.tsx:484-490; apps/desktop/src/features/diagnostics/ai-sem-pack/StandalonePage.tsx:171-177. Avisos do pacote: Não tome o foco se a pessoa já foi para outro lugar.

**Quando acontece.** Quem usa leitor de tela abre uma conversa da lista: ouve "Sensor Sculk", e não o nome da conversa. Da segunda vez, funciona.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, por leitura: enquanto a conversa carrega não há ChatHead; focusPageTitle roda no onResolved (useFocusOnNavigation.ts:14) e cai no título da tela. A ADR-0180, item 6, e o HANDOFF.md:192 afirmam o contrário.

**Plano de conserto.** No estado de carregamento, desenhar ChatHead com o título que a lista já tem (list.data) acima do carregador, e manter o mesmo elemento quando a conversa chega. Sem título na lista, focar o título interno ao carregar se o foco ainda estiver no da tela.

**Teste que deve falhar antes do conserto.** Em SculkLayout.test.tsx: clicar numa conversa ainda não lida e, com a resposta chegando, o foco está no título dela. O mesmo em StandalonePage.test.tsx.

**Risco do conserto.** O foco não pode ser tomado se a pessoa já foi para outro lugar.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-78 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2486)

### pb-149: Sensor Sculk: em janela estreita, a lista de conversas some logo depois de escolher uma

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/diagnostics/ai/SculkPage.tsx:77 e apps/desktop/src/features/diagnostics/ai-sem-pack/StandalonePage.tsx:67`

**Resumo.** Em janela estreita, a lista de conversas some logo depois de escolher uma.

**O defeito.** Sensor Sculk: em janela estreita, a lista de conversas some logo depois de escolher uma. Onde: apps/desktop/src/features/diagnostics/ai/SculkPage.tsx:77 e apps/desktop/src/features/diagnostics/ai-sem-pack/StandalonePage.tsx:67. Avisos do pacote: Não tome o foco se a pessoa já foi para outro lugar.

**Quando acontece.** Janela de até uns 1240 px: Detalhes aberto, clicar em Nova conversa, escolher outra conversa. A gaveta reabre sozinha e a lista some.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: goNew só navega e drawer continua verdadeiro; abaixo de 1020 px a gaveta esconde a lista (sculk.css:965-971).

**Plano de conserto.** setDrawer(false) em goNew, nos dois arquivos.

**Teste que deve falhar antes do conserto.** Em SculkLayout.test.tsx: abrir Detalhes, Nova conversa, abrir outra conversa; a gaveta não está na tela. Hoje está. O mesmo em StandalonePage.test.tsx.

**Risco do conserto.** Em janela larga, Detalhes também fecha ao ir para Nova conversa (lá ele não existe).

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-79 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2488)

### pb-150: reducedMotion duplicada

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/lib/scroll-within.ts:2-4; apps/desktop/src/features/diagnostics/ai/Thread.tsx:95-98`
- **Também em:** `apps/desktop/src/features/diagnostics/ai/Thread.tsx:95-98`

**Resumo.** Uma função pequena está escrita duas vezes no código.

**O defeito.** reducedMotion duplicada. Onde: apps/desktop/src/lib/scroll-within.ts:2-4; apps/desktop/src/features/diagnostics/ai/Thread.tsx:95-98. Avisos do pacote: Não tome o foco se a pessoa já foi para outro lugar.

**Quando acontece.** Sem efeito para a pessoa.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. | Outra fonte (registro-49): Lido: a mesma função em lib/scroll-within.ts:2 e Thread.tsx:95. | Outra fonte (s6-75): Continua em lib/scroll-within.ts:2 e features/diagnostics/ai/Thread.tsx:95. Só organização do código, sem defeito.

**Plano de conserto.** Exportar da lib e usar em Thread.tsx.

**Teste que deve falhar antes do conserto.** Não se aplica; scroll-within.test.ts continua verde.

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-53 (&lt;registros da revisão&gt;/para-depois.md:84); registro-49 (docs/revisoes/2026-12-revisao-completa.md:249); s6-75 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3048,3054)

### pb-151: O teste de "ir até a pergunta" não percebe se a tela deixar de rolar

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/diagnostics/ai/Ai.test.tsx:1366-1380`

**Resumo.** Um teste automático não percebe se a tela deixar de rolar até a pergunta.

**O defeito.** O teste de "ir até a pergunta" não percebe se a tela deixar de rolar. Onde: apps/desktop/src/features/diagnostics/ai/Ai.test.tsx:1366-1380. Avisos do pacote: Não tome o foco se a pessoa já foi para outro lugar.

**Quando acontece.** Alguém tira a rolagem: clicar em "Tudo o que foi enviado" não leva a pessoa à pergunta e a CI fica verde.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o teste só confere o foco; revealQuestion (Thread.tsx) foca com preventScroll e rola à parte.

**Plano de conserto.** Usar o scrollIntoView simulado que já existe no arquivo (linhas 1089-1106) e exigir que ele foi chamado no article da segunda pergunta.

**Teste que deve falhar antes do conserto.** Com scrollTo tirado de revealQuestion (sem commit), o teste ajustado falha; o de hoje passa.

**Risco do conserto.** Nenhum: só teste.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-85 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3106)
