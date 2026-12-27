<!-- gerado por gera-pendentes.py -->

# Os testes automáticos de tela conferem o pack certo e não falham por causa de animação

- **Pacote:** `e2e-firmes`
- **Gravidade mais alta:** média · **Achados:** 6 (gravidade: 2 médias, 4 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** [`configs-aparencia`](configs-aparencia.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/e2e/test.e2e.ts`: pb-167: teste: Criar uma pasta de instância alheia antes, com nome que vem primeiro na ordem: o teste deve seguir olhando a certa.
- `apps/desktop/e2e/configs.e2e.ts`: pb-168: teste: Não há teste novo: a ajuda comum já tem os próprios casos em axe.e2e.ts. Prova: os três roteiros verdes na CI e nenhuma função repetida.
- `apps/desktop/e2e/configs-busca.e2e.ts`: pb-168: teste: Não há teste novo: a ajuda comum já tem os próprios casos em axe.e2e.ts. Prova: os três roteiros verdes na CI e nenhuma função repetida.
- `apps/desktop/e2e/export-formats.e2e.ts`: pb-168: teste: Não há teste novo: a ajuda comum já tem os próprios casos em axe.e2e.ts. Prova: os três roteiros verdes na CI e nenhuma função repetida.
- `apps/desktop/e2e/editor.e2e.ts`: pb-169: teste: Sem teste próprio; conferir a captura na CI.; pb-170: teste: O próprio caso: com o conteúdo cabendo, deve reprovar.; pb-171: teste: Prova por injeção: um scrollTo(0) disparado quando o último bloco termina de carregar tem de reprovar; hoje passa.
- `apps/desktop/e2e/mock-server/github.ts`: pb-172: Exportar uma limpeza de github.ts e chamá-la no close do servidor, sem lançar se falhar.
- `apps/desktop/e2e/mock-server/server.ts`: pb-172: teste: Contar as pastas antes e depois de abrir e fechar o servidor.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

NÃO TOQUE em axe.e2e.ts, smoke.e2e.ts, app-nao-pagina.e2e.ts, settings.e2e.ts nem wdio.conf.ts (PRs da CI): use axe.ts como está. Nenhuma conferência fica mais frouxa. Um teste que passe a reprovar por defeito do app é achado novo: relate.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): configs.e2e.ts depois de configs-aparencia; configs-busca.e2e.ts depois de configs-aparencia.

## Achados

### pb-167: test.e2e.ts confere a primeira pasta de instances, não a do seu pack

- **Gravidade:** média · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/e2e/test.e2e.ts:87-93 (usos em :184 e :221)`

**Resumo.** Um teste de tela confere a pasta do primeiro pack que encontra, não a do pack testado.

**O defeito.** test.e2e.ts confere a primeira pasta de instances, não a do seu pack. Onde: apps/desktop/e2e/test.e2e.ts:87-93 (usos em :184 e :221). Avisos do pacote: NÃO TOQUE em axe.e2e.ts, smoke.e2e.ts, app-nao-pagina.e2e.ts, settings.e2e.ts nem wdio.conf.ts (PRs da CI): use axe.ts como está. Nenhuma conferência fica mais frouxa. Um teste que passe a reprovar por defeito do app é achado novo: relate.

**Quando acontece.** Na rodada completa, outros testes deixam instâncias; a parte de disco do CA-T13-03 olha a pasta de outro pack e passa sem provar nada.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li instanceGameDir (test.e2e.ts:88): pega o primeiro nome de readdirSync(instances). | LEVANTAMENTO: Sim. | Outra fonte (registro-47): Lido: instanceGameDir pega readdirSync(instances)[0]; as linhas 239-240 conferem que biblioteca.jar NÃO existe, o que passa numa pasta alheia.

**Plano de conserto.** Achar o id do pack em packs.json pelo caminho, como serverDir() em server.e2e.ts.

**Teste que deve falhar antes do conserto.** Criar uma pasta de instância alheia antes, com nome que vem primeiro na ordem: o teste deve seguir olhando a certa.

**Risco do conserto.** Pode revelar uma falha escondida do app; se revelar, é achado novo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-22 (&lt;registros da revisão&gt;/para-depois.md:39); registro-47 (docs/revisoes/2026-12-revisao-completa.md:247)

### pb-168: Três roteiros E2E medem acessibilidade com uma cópia antiga, que falha durante animação

- **Gravidade:** média · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/e2e/configs.e2e.ts:115; apps/desktop/e2e/configs-busca.e2e.ts:71; apps/desktop/e2e/export-formats.e2e.ts:97`
- **Também em:** `apps/desktop/e2e/configs-busca.e2e.ts:71`, `apps/desktop/e2e/export-formats.e2e.ts:97`

**Resumo.** Três testes de tela medem a acessibilidade com uma cópia antiga da ferramenta, que falha durante animações.

**O defeito.** Três roteiros E2E medem acessibilidade com uma cópia antiga, que falha durante animação. Onde: apps/desktop/e2e/configs.e2e.ts:115; apps/desktop/e2e/configs-busca.e2e.ts:71; apps/desktop/e2e/export-formats.e2e.ts:97. Avisos do pacote: NÃO TOQUE em axe.e2e.ts, smoke.e2e.ts, app-nao-pagina.e2e.ts, settings.e2e.ts nem wdio.conf.ts (PRs da CI): use axe.ts como está. Nenhuma conferência fica mais frouxa. Um teste que passe a reprovar por defeito do app é achado novo: relate.

**Quando acontece.** Um aviso entra ou sai durante a medição e o contraste passageiro reprova o teste sem defeito na tela.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li seriousViolations em configs-busca.e2e.ts:71: mede uma vez, sem esperar a tela parar. | LEVANTAMENTO: Sim. As três cópias medem uma vez, sem esperar a tela parar. A fonte citava duas; export-formats é a terceira.

**Plano de conserto.** Apagar as três cópias e usar seriousViolationSummaries de axe.ts, que devolve o mesmo formato. Pedido do dono: consertar testes instáveis.

**Teste que deve falhar antes do conserto.** Não há teste novo: a ajuda comum já tem os próprios casos em axe.e2e.ts. Prova: os três roteiros verdes na CI e nenhuma função repetida.

**Risco do conserto.** O axe comum é mais exigente ao confirmar, não mais frouxo. configs-busca também é tocado por pa-7 (onda3); os PRs da CI mexem em axe.e2e.ts, não em axe.ts.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-11 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:207 (acab-e2e-axe-e-clique))

### pb-169: Captura de 1024 px do editor sem esperar o quadro novo

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/e2e/editor.e2e.ts:446-456`

**Resumo.** Um teste tira a foto da tela antes de ela terminar de se desenhar.

**O defeito.** Captura de 1024 px do editor sem esperar o quadro novo. Onde: apps/desktop/e2e/editor.e2e.ts:446-456. Avisos do pacote: NÃO TOQUE em axe.e2e.ts, smoke.e2e.ts, app-nao-pagina.e2e.ts, settings.e2e.ts nem wdio.conf.ts (PRs da CI): use axe.ts como está. Nenhuma conferência fica mais frouxa. Um teste que passe a reprovar por defeito do app é achado novo: relate.

**Quando acontece.** A imagem guardada pela CI pode sair com o desenho anterior; o app não tem defeito.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: há só browser.pause(300).

**Plano de conserto.** Esperar dois requestAnimationFrame antes da captura, como drawerPainted() no mesmo arquivo.

**Teste que deve falhar antes do conserto.** Sem teste próprio; conferir a captura na CI.

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-19 (&lt;registros da revisão&gt;/para-depois.md:34)

### pb-170: E2E: a prova da roda do mouse é pulada em silêncio quando o conteúdo cabe

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/e2e/editor.e2e.ts:192-230, 474-488`

**Resumo.** Um teste da roda do mouse é pulado em silêncio.

**O defeito.** E2E: a prova da roda do mouse é pulada em silêncio quando o conteúdo cabe. Onde: apps/desktop/e2e/editor.e2e.ts:192-230, 474-488. Avisos do pacote: NÃO TOQUE em axe.e2e.ts, smoke.e2e.ts, app-nao-pagina.e2e.ts, settings.e2e.ts nem wdio.conf.ts (PRs da CI): use axe.ts como está. Nenhuma conferência fica mais frouxa. Um teste que passe a reprovar por defeito do app é achado novo: relate.

**Quando acontece.** Um defeito na rolagem do painel com blocos abertos passaria pela CI.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim.

**Plano de conserto.** Nos casos com blocos abertos em 1280x800, exigir que o conteúdo passe da altura visível antes de testar a roda.

**Teste que deve falhar antes do conserto.** O próprio caso: com o conteúdo cabendo, deve reprovar.

**Risco do conserto.** Se a exigência falhar, trocar o arquivo do cenário por um maior, sem tirar a exigência.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-52 (&lt;registros da revisão&gt;/para-depois.md:81); s6-72 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3026)

### pb-171: O teste do painel de detalhes só confere por dois quadros que a rolagem não volta ao topo

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/e2e/editor.e2e.ts:216-221`

**Resumo.** Um teste do painel de detalhes confere cedo demais.

**O defeito.** O teste do painel de detalhes só confere por dois quadros que a rolagem não volta ao topo. Onde: apps/desktop/e2e/editor.e2e.ts:216-221. Avisos do pacote: NÃO TOQUE em axe.e2e.ts, smoke.e2e.ts, app-nao-pagina.e2e.ts, settings.e2e.ts nem wdio.conf.ts (PRs da CI): use axe.ts como está. Nenhuma conferência fica mais frouxa. Um teste que passe a reprovar por defeito do app é achado novo: relate.

**Quando acontece.** Uma resposta de rede que chega centenas de milissegundos depois remonta um bloco e joga o painel para o topo: o teste passa.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: depois da roda, espera scrollTop &gt; 0, dois quadros, e confere de novo. Depois disso, o próprio teste rola até o fim por script, o que esconderia uma volta tardia. É cobertura, não teste instável.

**Plano de conserto.** Depois da roda e antes do scrollTo final, esperar os blocos de carregamento do painel sumirem, dois quadros, e conferir scrollTop &gt; 0 outra vez. Não usar espera fixa.

**Teste que deve falhar antes do conserto.** Prova por injeção: um scrollTo(0) disparado quando o último bloco termina de carregar tem de reprovar; hoje passa.

**Risco do conserto.** Se algum bloco nunca sair do carregamento, a espera precisa de prazo e mensagem próprios.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-13 (para-depois.md:228); s3-47 (pendentes/sobras-2612.md:1231-1232)

### pb-172: Servidor simulado dos E2E deixa pastas warden-e2e-github-* em /tmp

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/e2e/mock-server/github.ts:45-50; apps/desktop/e2e/mock-server/server.ts:415`
- **Também em:** `apps/desktop/e2e/mock-server/server.ts:415`

**Resumo.** Os testes deixam pastas temporárias no computador.

**O defeito.** Servidor simulado dos E2E deixa pastas warden-e2e-github-* em /tmp. Onde: apps/desktop/e2e/mock-server/github.ts:45-50; apps/desktop/e2e/mock-server/server.ts:415. Avisos do pacote: NÃO TOQUE em axe.e2e.ts, smoke.e2e.ts, app-nao-pagina.e2e.ts, settings.e2e.ts nem wdio.conf.ts (PRs da CI): use axe.ts como está. Nenhuma conferência fica mais frouxa. Um teste que passe a reprovar por defeito do app é achado novo: relate.

**Quando acontece.** O disco da máquina de testes enche aos poucos.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: há mkdtempSync e nenhum rmSync.

**Plano de conserto.** Exportar uma limpeza de github.ts e chamá-la no close do servidor, sem lançar se falhar.

**Teste que deve falhar antes do conserto.** Contar as pastas antes e depois de abrir e fechar o servidor.

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-35 (&lt;registros da revisão&gt;/para-depois.md:53); s3-71 (pendentes/sobras-2612.md:1333)
