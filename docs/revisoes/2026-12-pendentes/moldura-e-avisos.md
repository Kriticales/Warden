<!-- gerado por gera-pendentes.py -->

# A janela não fica menor do que a tela aguenta e os avisos não cobrem os botões

- **Pacote:** `moldura-e-avisos`
- **Gravidade mais alta:** baixa · **Achados:** 4 (gravidade: 4 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** [`export-resultado-ao-voltar`](export-resultado-ao-voltar.md) (pendente)
- **Vem antes de:** [`e2e-depois-dos-prs`](e2e-depois-dos-prs.md), [`rust-formatacao`](rust-formatacao.md), [`ui-pasta-que-volta-e-grafo-atual`](ui-pasta-que-volta-e-grafo-atual.md)

## O que o conserto pode alterar

- `design/system/components.css`: pb-160: Quando a faixa existe, .app__main vira coluna flexível e .content usa flex 1 0 auto, width 100% e min-height 0. Preferir uma classe posta pelo…; pb-161: .toasts soma ao bottom a altura que a tela de Exportar informa, sem :has(); pb-165: Acrescentar flex: none à .statusbar.
- `apps/desktop/src/features/pack-editor/layout/PackLayout.tsx`: pb-160: Quando a faixa existe, .app__main vira coluna flexível e .content usa flex 1 0 auto, width 100% e min-height 0. Preferir uma classe posta pelo…
- `apps/desktop/src/features/configs/places/PersonalMigration.tsx`: pb-160: Quando a faixa existe, .app__main vira coluna flexível e .content usa flex 1 0 auto, width 100% e min-height 0. Preferir uma classe posta pelo…
- `apps/desktop/e2e/player-test.e2e.ts`: pb-160: teste: No E2E do teste (player-test.e2e.ts ou o do console), com a faixa na tela: scrollHeight da área principal igual a clientHeight.; pb-165: teste: No E2E em janela de 1024 px, numa página longa: a altura do rodapé é igual a --size-statusbar.
- `apps/desktop/src/features/export/export.css`: pb-161: só o que for preciso para medir a barra
- `apps/desktop/src-tauri/tauri.conf.json`: pb-162: teste: Um teste que leia tauri.conf.json e tokens.json e exija minWidth igual a window-min-w.
- `docs/design/HANDOFF.md`: pb-162: só o trecho deste assunto (A janela pode ficar mais estreita que o mínimo da tela e cortar o lado direito)
- `apps/desktop/e2e/export.e2e.ts`: o caso do aviso sobre a barra de Exportar
- `apps/desktop/src/test/janela-minima.test.ts (novo)`: tauri.conf.json e tokens.json com o mesmo mínimo
- `apps/desktop/src/app/layout/content.ts`: só o comentário da linha 9
- `apps/desktop/src/features/export/ExportPage.tsx`: pb-161: pôr e tirar a marca de barra presa embaixo
- `apps/desktop/src/features/export/ExportPage.test.tsx`: pb-161: a marca sai quando a tela fecha, no fim

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Só encaixe, sem desenho novo; confira por captura em 1366 e 1024 px. NÃO TOQUE em smoke.e2e.ts, axe.e2e.ts, app-nao-pagina.e2e.ts nem settings.e2e.ts (são dos PRs da CI): os casos E2E deste pacote vão em player-test.e2e.ts e export.e2e.ts. O aviso sobre Exportar não usa :has(): a tela de Exportar põe uma marca enquanto está aberta e a tira ao sair. A ideia maior de redesenhar os avisos é da 1.2: aqui só a posição. DE CARONA (só comentário, no mesmo commit do achado mais próximo): app/layout/content.ts:9, PackLayout.tsx:10 e components.css:525: citar o Sensor Sculk entre as telas de largura toda. pb-160: a regra nova NÃO vale para .content--full (use .content:not(.content--full)): as telas de largura toda já têm a regra delas (flex: 1 1 auto; min-height: 0), e um seletor mais forte quebraria a rolagem por coluna. Confira Configs, Adicionar e Mods com o aviso das configs pessoais visível: em Configs e Adicionar, cada coluna continua rolando sozinha. pb-162: A altura mínima escrita no HANDOFF muda de 640 para 600. É documento de design: acrescente ali uma nota datada com o mínimo novo (1024 × 600) e o motivo (640 não cabe num notebook de 1366 × 768 com escala de 125%, e o app já usa 600). Cite essa mudança no relatório, em destaque.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): PackLayout.tsx antes de ui-pasta-que-volta-e-grafo-atual; export.e2e.ts antes de e2e-depois-dos-prs; ExportPage.tsx depois de export-resultado-ao-voltar; ExportPage.test.tsx depois de export-resultado-ao-voltar.

## Achados

### pb-160: Com a faixa das configs pessoais aberta, o fim do console do teste fica fora da tela

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `design/system/components.css:522 e 1579`

**Resumo.** Com a faixa das configs pessoais aberta, o fim do console do teste fica fora da tela.

**O defeito.** Com a faixa das configs pessoais aberta, o fim do console do teste fica fora da tela. Onde: design/system/components.css:522 e 1579. Avisos do pacote: Só encaixe, sem desenho novo; confira por captura em 1366 e 1024 px. NÃO TOQUE em smoke.e2e.ts, axe.e2e.ts, app-nao-pagina.e2e.ts nem settings.e2e.ts (são dos PRs da CI): os casos E2E deste pacote vão em player-test.e2e.ts e export.e2e.ts. O aviso sobre Exportar não usa :has(): a tela de Exportar põe uma marca enquanto está aberta e a tira ao sair. A ideia maior de redesenhar os avisos é da 1.2: aqui só a posição. DE CARONA (só comentário, no mesmo commit do achado mais próximo): app/layout/content.ts:9, PackLayout.tsx:10 e components.css:525: citar o Sensor Sculk entre as telas de largura toda.

**Quando acontece.** Pack com configs pessoais ainda no pack: durante o teste, as linhas mais novas do log só aparecem rolando a página.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, por leitura: .content pede min-height de 100% além da faixa, que fica acima dela (PackLayout.tsx:103). O agente mediu 64 px.

**Plano de conserto.** Quando a faixa existe, .app__main vira coluna flexível e .content usa flex 1 0 auto, width 100% e min-height 0. Preferir uma classe posta pelo PackLayout a um :has(), que o próprio arquivo diz pesar na lista de Mods. A regra nova NÃO vale para .content--full (use .content:not(.content--full)): as telas de largura toda já têm a regra delas (flex: 1 1 auto; min-height: 0), e um seletor mais forte quebraria a rolagem por coluna.

**Teste que deve falhar antes do conserto.** No E2E do teste (player-test.e2e.ts ou o do console), com a faixa na tela: scrollHeight da área principal igual a clientHeight.

**Risco do conserto.** Vale para todas as telas do pack: conferir, com o aviso visível, Mods, Configs, Adicionar, Sensor Sculk, Problemas e um estado vazio centralizado.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-84 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2508,2515)

### pb-161: Avisos flutuantes cobrem por segundos o rodapé do painel e a barra de Exportar

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `design/system/components.css:874; apps/desktop/src/features/export/export.css:72`
- **Também em:** `apps/desktop/src/features/export/export.css:72`

**Resumo.** Os avisos que aparecem no canto cobrem por alguns segundos os botões de Exportar.

**O defeito.** Avisos flutuantes cobrem por segundos o rodapé do painel e a barra de Exportar. Onde: design/system/components.css:874; apps/desktop/src/features/export/export.css:72. Avisos do pacote: Só encaixe, sem desenho novo; confira por captura em 1366 e 1024 px. NÃO TOQUE em smoke.e2e.ts, axe.e2e.ts, app-nao-pagina.e2e.ts nem settings.e2e.ts (são dos PRs da CI): os casos E2E deste pacote vão em player-test.e2e.ts e export.e2e.ts. O aviso sobre Exportar não usa :has(): a tela de Exportar põe uma marca enquanto está aberta e a tira ao sair. A ideia maior de redesenhar os avisos é da 1.2: aqui só a posição. DE CARONA (só comentário, no mesmo commit do achado mais próximo): app/layout/content.ts:9, PackLayout.tsx:10 e components.css:525: citar o Sensor Sculk entre as telas de largura toda.

**Quando acontece.** Um aviso surge no canto e cobre o botão de Exportar por uns 6 segundos ou até ser fechado no X.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18). | Outra fonte (pdC-1): Lido: .toasts é fixo em right/bottom com 380 px e z-index 60, e nada olha se há painel lateral aberto. warden.css:138 só tira os marcadores. | Outra fonte (s5-72): Sim, por leitura: .toasts fica 16 px acima do rodapé, no canto direito, onde está a barra fixa de ações de Exportar. Outra fonte do levantamento confirmou e tem o plano. | Outra fonte (registro-51): Lido: .toasts é fixed no canto direito de baixo, 380 px, e cada aviso fica 6 s (toast.tsx:21) ou até fechar. Que a roda não role o painel de trás é inferência, não medida. | Outra fonte (soltos-21): Lido: .toasts é fixa no canto de baixo à direita, por cima do painel. Mudar o lugar é desenho. Outros leitores o puseram como conserto (pb-161, pb-161) ou ideia (pb-161): o planejador escolhe um só.

**Plano de conserto.** A tela de Exportar diz que tem barra presa embaixo, com uma classe ou variável posta por ela (por exemplo --toasts-lift no elemento raiz, enquanto a tela está aberta), e .toasts soma essa altura ao bottom. Sem :has(): a .export-action não fica dentro de .toasts (a regra não casaria), e um :has() na raiz pesa na lista de Mods, como components.css:526 avisa. Pequeno ajuste de posição, sem desenho novo.

**Teste que deve falhar antes do conserto.** E2E: retângulo do aviso não cruza o da barra de exportar; hoje cruza. E, ao sair de Exportar, a pilha volta ao lugar de sempre.

**Risco do conserto.** Conferir por captura a 1366x860 e 1024 px.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-71 (&lt;registros da revisão&gt;/para-depois.md:206 (fora do intervalo pedido)); pdC-1 (para-depois.md:206 (e 218, só a consequência)); s5-72 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2439); registro-51 (docs/revisoes/2026-12-revisao-completa.md:254); soltos-21 (acabamento/revisao-de-liberacao-113-resultado.json e acabamento/revisao-da-diferenca-113-resultado.json: cobertura (avisos flutuantes))

### pb-162: A janela pode ficar mais estreita que o mínimo da tela e cortar o lado direito

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src-tauri/tauri.conf.json:20; docs/design/HANDOFF.md:184`
- **Também em:** `docs/design/HANDOFF.md:184`

**Resumo.** A janela pode ficar mais estreita do que o app aguenta e cortar o lado direito.

**O defeito.** A janela pode ficar mais estreita que o mínimo da tela e cortar o lado direito. Onde: apps/desktop/src-tauri/tauri.conf.json:20; docs/design/HANDOFF.md:184. Avisos do pacote: Só encaixe, sem desenho novo; confira por captura em 1366 e 1024 px. NÃO TOQUE em smoke.e2e.ts, axe.e2e.ts, app-nao-pagina.e2e.ts nem settings.e2e.ts (são dos PRs da CI): os casos E2E deste pacote vão em player-test.e2e.ts e export.e2e.ts. O aviso sobre Exportar não usa :has(): a tela de Exportar põe uma marca enquanto está aberta e a tira ao sair. A ideia maior de redesenhar os avisos é da 1.2: aqui só a posição. DE CARONA (só comentário, no mesmo commit do achado mais próximo): app/layout/content.ts:9, PackLayout.tsx:10 e components.css:525: citar o Sensor Sculk entre as telas de largura toda.

**Quando acontece.** A pessoa estreita a janela até 960 px: os 64 px da direita ficam fora da janela, sem rolagem. Botões do cabeçalho do pack ficam cortados.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: minWidth 960 e minHeight 600; o HANDOFF §5 e o token window-min-w dizem 1024 (e altura 640). .app tem min-width de 1024 px (design/system/components.css:514) e o body não rola (styles/warden.css:18).

**Plano de conserto.** minWidth 1024. Manter minHeight 600 e corrigir o HANDOFF para 1024 × 600: 640 não cabe num notebook de 1366 × 768 com escala de 125%. A altura mínima escrita no HANDOFF muda de 640 para 600. É documento de design: acrescente ali uma nota datada com o mínimo novo (1024 × 600) e o motivo (640 não cabe num notebook de 1366 × 768 com escala de 125%, e o app já usa 600).

**Teste que deve falhar antes do conserto.** Um teste que leia tauri.conf.json e tokens.json e exija minWidth igual a window-min-w. Hoje falha.

**Risco do conserto.** Em tela com menos de 1024 px úteis (1366 com escala de 150%), a janela já não cabia inteira.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-82 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2495)

### pb-165: O rodapé do app encolhe em página longa

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `design/system/components.css:548`

**Resumo.** A linha de baixo do app encolhe em página longa.

**O defeito.** O rodapé do app encolhe em página longa. Onde: design/system/components.css:548. Avisos do pacote: Só encaixe, sem desenho novo; confira por captura em 1366 e 1024 px. NÃO TOQUE em smoke.e2e.ts, axe.e2e.ts, app-nao-pagina.e2e.ts nem settings.e2e.ts (são dos PRs da CI): os casos E2E deste pacote vão em player-test.e2e.ts e export.e2e.ts. O aviso sobre Exportar não usa :has(): a tela de Exportar põe uma marca enquanto está aberta e a tira ao sair. A ideia maior de redesenhar os avisos é da 1.2: aqui só a posição. DE CARONA (só comentário, no mesmo commit do achado mais próximo): app/layout/content.ts:9, PackLayout.tsx:10 e components.css:525: citar o Sensor Sculk entre as telas de largura toda.

**Quando acontece.** Janela pequena com página longa: o rodapé fica mais baixo e o texto dele, apertado; muda de tamanho ao trocar de tela.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: .statusbar tem height, mas não flex: none, e é filho da coluna flexível .app. O agente mediu 30 px virando 24 em 1024 × 640.

**Plano de conserto.** Acrescentar flex: none à .statusbar. NÃO use smoke.e2e.ts (é de um PR da CI): o caso vai em player-test.e2e.ts.

**Teste que deve falhar antes do conserto.** No E2E em janela de 1024 px, numa página longa: a altura do rodapé é igual a --size-statusbar.

**Risco do conserto.** Nenhum: a área principal rola 6 px a mais. smoke.e2e.ts é mexido por um dos PRs da CI (2 a 9); se já estiver na main, partir dele.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-86 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2514)
