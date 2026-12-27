<!-- gerado por gera-pendentes.py -->

# A tela do teste percebe que o jogo já fechou

- **Pacote:** `teste-tela-jogo-fechado`
- **Gravidade mais alta:** baixa · **Achados:** 5 (gravidade: 5 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `teste-mundos-e-capturas-de-tela` (já entrou), [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/test/TestButton.tsx`: pb-97: teste: Test.test.tsx: com o passo test.windowOpen, o botão não diz "Jogo aberto"; hoje diz.
- `apps/desktop/src/features/test/views/LiveViews.tsx`: pb-97: Quando o passo do teste for test.windowOpen (o mesmo sinal que LiveViews.tsx:224 usa), o botão mostra outro texto, por exemplo "O jogo fechou: ver…; pb-98: Abrir o diálogo só com confirmStop e sem windowOpen.; pb-99: Não mostrar o botão quando windowOpen for verdadeiro.; pb-100: Com profiles.isError, mostrar o mesmo tipo de aviso do Java (texto próprio, "Não foi possível ler"); enquanto carrega, "…"; "Automática" só com o…
- `apps/desktop/src/i18n/pt-BR/teste.ts`: pb-97: teste: Test.test.tsx: com o passo test.windowOpen, o botão não diz "Jogo aberto"; hoje diz.; pb-100: teste: TestLayout.test.tsx: test_profiles_get com erro; a memória não pode dizer "Automática". Hoje diz.
- `apps/desktop/src/features/test/Test.test.tsx`: pb-97: teste: Test.test.tsx: com o passo test.windowOpen, o botão não diz "Jogo aberto"; hoje diz.; pb-98: teste: Em Test.test.tsx: abrir a confirmação e emitir a etapa test.windowOpen; o diálogo some.; pb-99: teste: Em Test.test.tsx: com test.windowOpen o botão não existe.; pb-101: teste: Em Test.test.tsx, menu com teste em preparo e sem instância: hoje aparece "Feche o jogo antes".
- `apps/desktop/src/features/test/views/TestLayout.test.tsx`: pb-100: teste: TestLayout.test.tsx: test_profiles_get com erro; a memória não pode dizer "Automática".
- `apps/desktop/src/features/test/menu-items.ts`: pb-101: Sem instância, usar menu.semInstancia, como o item "abrir pasta" logo acima; menu.comJogoAberto só com instância.
- `apps/desktop/src/features/test/steps.ts`: a constante do passo test.windowOpen, se for este o lugar

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Só textos e condições; nenhum desenho novo. A constante do passo test.windowOpen passa a existir num lugar só.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): teste.ts depois de teste-mundos-e-capturas-de-tela; Test.test.tsx depois de teste-mundos-e-capturas-de-tela; steps.ts depois de fim-do-teste-sem-espera.

## Achados

### pb-97: Com o jogo já fechado, o botão do cabeçalho continua dizendo "Jogo aberto: ver teste"

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/test/TestButton.tsx:98; apps/desktop/src/i18n/pt-BR/teste.ts:13`
- **Também em:** `apps/desktop/src/i18n/pt-BR/teste.ts:13`

**Resumo.** Com o jogo já fechado, o botão do alto continua dizendo "Jogo aberto: ver teste".

**O defeito.** Com o jogo já fechado, o botão do cabeçalho continua dizendo "Jogo aberto: ver teste". Onde: apps/desktop/src/features/test/TestButton.tsx:98; apps/desktop/src/i18n/pt-BR/teste.ts:13. Avisos do pacote: Só textos e condições; nenhum desenho novo. A constante do passo test.windowOpen passa a existir num lugar só.

**Quando acontece.** O jogo trava e a janela do Crash Assistant fica aberta: a tela do teste diz que o jogo fechou, mas o botão do cabeçalho diz que está aberto.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Quando o passo do teste for test.windowOpen (o mesmo sinal que LiveViews.tsx:224 usa), o botão mostra outro texto, por exemplo "O jogo fechou: ver teste". A constante do passo passa a ser uma só.

**Teste que deve falhar antes do conserto.** Test.test.tsx: com o passo test.windowOpen, o botão não diz "Jogo aberto"; hoje diz.

**Risco do conserto.** Nenhum; não muda desenho.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-14 (&lt;registros da revisão&gt;/para-depois.md:133); s4-22 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1706)

### pb-98: Confirmação de Parar jogo continua falando de progresso não salvo com o jogo já fechado

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/test/views/LiveViews.tsx:224,290`

**Resumo.** A pergunta sobre progresso não salvo continua na tela depois de o jogo fechar.

**O defeito.** Confirmação de Parar jogo continua falando de progresso não salvo com o jogo já fechado. Onde: apps/desktop/src/features/test/views/LiveViews.tsx:224,290. Avisos do pacote: Só textos e condições; nenhum desenho novo. A constante do passo test.windowOpen passa a existir num lugar só.

**Quando acontece.** A pessoa abre a confirmação de Parar jogo e o jogo trava nesse instante. O diálogo segue oferecendo "Continuar jogando" um jogo que já fechou.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Abrir o diálogo só com confirmStop e sem windowOpen.

**Teste que deve falhar antes do conserto.** Em Test.test.tsx: abrir a confirmação e emitir a etapa test.windowOpen; o diálogo some. Hoje fica.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-18 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1698-1699)

### pb-99: "Recarregar scripts" continua na tela com o jogo já fechado

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/test/views/LiveViews.tsx:235`

**Resumo.** "Recarregar scripts" continua na tela com o jogo já fechado.

**O defeito.** "Recarregar scripts" continua na tela com o jogo já fechado. Onde: apps/desktop/src/features/test/views/LiveViews.tsx:235. Avisos do pacote: Só textos e condições; nenhum desenho novo. A constante do passo test.windowOpen passa a existir num lugar só.

**Quando acontece.** Durante a espera da janela do Crash Assistant, o botão oferece recarregar scripts num jogo que já saiu, e a ação não tem efeito.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Não mostrar o botão quando windowOpen for verdadeiro.

**Teste que deve falhar antes do conserto.** Em Test.test.tsx: com test.windowOpen o botão não existe. Hoje existe.

**Risco do conserto.** Baixo. Fazer junto de pb-98.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-19 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1700-1701)

### pb-100: "Este teste" diz memória "Automática" quando não conseguiu ler o perfil

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/test/views/LiveViews.tsx:197-198`

**Resumo.** "Este teste" diz memória "Automática" quando não conseguiu ler o ajuste.

**O defeito.** "Este teste" diz memória "Automática" quando não conseguiu ler o perfil. Onde: apps/desktop/src/features/test/views/LiveViews.tsx:197-198. Avisos do pacote: Só textos e condições; nenhum desenho novo. A constante do passo test.windowOpen passa a existir num lugar só.

**Quando acontece.** O perfil tem 4 GB fixos e a leitura dele falha: a tela diz "Automática", e a pessoa procura o motivo do jogo lento no lugar errado. O mesmo por um instante enquanto carrega.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: a linha do Java trata profiles.isError e a espera; a da memória cai sempre em "Automática" quando não há perfil.

**Plano de conserto.** Com profiles.isError, mostrar o mesmo tipo de aviso do Java (texto próprio, "Não foi possível ler"); enquanto carrega, "…"; "Automática" só com o perfil lido.

**Teste que deve falhar antes do conserto.** TestLayout.test.tsx: test_profiles_get com erro; a memória não pode dizer "Automática". Hoje diz.

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-97 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3162)

### pb-101: No primeiro teste de um pack, o menu do Testar manda fechar um jogo que não abriu

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/test/menu-items.ts:186 e 198`

**Resumo.** No primeiro teste de um pack, o menu manda fechar um jogo que nunca abriu.

**O defeito.** No primeiro teste de um pack, o menu do Testar manda fechar um jogo que não abriu. Onde: apps/desktop/src/features/test/menu-items.ts:186 e 198. Avisos do pacote: Só textos e condições; nenhum desenho novo. A constante do passo test.windowOpen passa a existir num lugar só.

**Quando acontece.** Durante o preparo do primeiro teste, "Apagar mundos de teste" e "Recriar instância" dizem "Feche o jogo antes".

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: a descrição olha só o jogo; o item já está bloqueado por não haver instância.

**Plano de conserto.** Sem instância, usar menu.semInstancia, como o item "abrir pasta" logo acima; menu.comJogoAberto só com instância.

**Teste que deve falhar antes do conserto.** Em Test.test.tsx, menu com teste em preparo e sem instância: hoje aparece "Feche o jogo antes".

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-35 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:482 (acab-ui-textos-do-teste))
