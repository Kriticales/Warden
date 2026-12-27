<!-- gerado por gera-pendentes.py -->

# A busca do culpado separa melhor falhas parecidas e mostra só o servidor do próprio pack

- **Pacote:** `culpado-falhas-e-textos`
- **Gravidade mais alta:** baixa · **Achados:** 4 (gravidade: 4 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `app-busca-cancelar-e-limpar` (já entrou), `bisect-continuar-a-busca` (já entrou)
- **Vem antes de:** [`culpado-testes-firmes`](culpado-testes-firmes.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-bisect/src/watch.rs`: pb-138: Em watch.rs, extrair a config da frase do Mixin ("failed &lt;nome&gt;.json:&lt;Mixin&gt;") aceitando [\w.-]+\.json logo depois de "failed ", e manter a regra…
- `crates/warden-bisect/tests/golden.rs`: pb-138: teste: E o golden.rs continua igual.
- `apps/desktop/src/features/bisect/server/ServerNow.tsx`: pb-139: ServerNow recebe packId; servidor de outro pack conta como "preparando". BisectPage.tsx:355 passa o packId à seção.
- `apps/desktop/src/features/bisect/BisectPage.tsx`: pb-139: BisectPage.tsx:355 passa o packId à seção.
- `apps/desktop/src/features/bisect/server/BisectServer.test.tsx`: pb-139: teste: server/BisectServer.test.tsx: estado do servidor com outro packId, fase ready; hoje aparece a porta, depois aparece "preparando".
- `apps/desktop/src/i18n/pt-BR/busca-do-culpado.ts`: pb-140: só as frases deste achado
- `apps/desktop/src/features/bisect/Bisect.test.tsx`: pb-140: teste: Bisect.test.tsx:455 passa a esperar a frase nova.
- `apps/desktop/src-tauri/src/bisect_session/tests.rs`: pb-141: teste: O próprio caso: falha quando se renomeia mixin.apply_failed em log-patterns.toml (provar por mutação).

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Entre depois de app-busca-cancelar-e-limpar e bisect-continuar-a-busca. Uma busca pausada antes da atualização compara assinatura antiga com nova: confira o que bisect-continuar-a-busca faz nesse caso e diga no relatório. Desenho aprovado: só textos.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): BisectPage.tsx depois de bisect-continuar-a-busca; Bisect.test.tsx depois de bisect-continuar-a-busca; bisect_session/tests.rs depois de app-busca-cancelar-e-limpar, bisect-continuar-a-busca e antes de culpado-testes-firmes.

## Achados

### pb-138: Busca do culpado não reconhece mixins no estilo "mixins.modid.json" e pode juntar falhas de mods diferentes

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `crates/warden-bisect/src/watch.rs:769`

**Resumo.** A busca do culpado pode juntar falhas de mods diferentes quando o arquivo interno do mod tem um nome comum.

**O defeito.** Busca do culpado não reconhece mixins no estilo "mixins.modid.json" e pode juntar falhas de mods diferentes. Onde: crates/warden-bisect/src/watch.rs:769. Avisos do pacote: Entre depois de app-busca-cancelar-e-limpar e bisect-continuar-a-busca. Uma busca pausada antes da atualização compara assinatura antiga com nova: confira o que bisect-continuar-a-busca faz nesse caso e diga no relatório. Desenho aprovado: só textos.

**Quando acontece.** Dois mods com configs "mixins.a.json" e "mixins.b.json" falham com a mesma exceção em rodadas diferentes. A busca trata como o mesmo problema e pode seguir a pista do mod errado.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: MIXIN_CONFIG (watch.rs:769) só aceita *.mixins.json e *.mixin.json; sem ela mixin_subject devolve None e a assinatura fica só com o tipo da exceção. O catálogo aceita qualquer nome .json (log-patterns.toml:764).

**Plano de conserto.** Em watch.rs, extrair a config da frase do Mixin ("failed &lt;nome&gt;.json:&lt;Mixin&gt;") aceitando [\w.-]+\.json logo depois de "failed ", e manter a regra atual como segunda opção.

**Teste que deve falhar antes do conserto.** watch.rs: duas linhas FATAL com mixins.a.json e mixins.b.json e a mesma exceção; hoje a assinatura é igual, depois é diferente. E o golden.rs continua igual.

**Risco do conserto.** Uma busca pausada antes da atualização pode comparar assinatura antiga com nova: conferir no pacote bisect-continuar-a-busca, que cuida do estado guardado.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-57 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:767)

### pb-139: A busca do culpado mostra a porta e a fase do servidor de outro pack enquanto espera a vez

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src/features/bisect/server/ServerNow.tsx:13`

**Resumo.** Enquanto espera a vez, a busca do culpado mostra dados do servidor de outro pack.

**O defeito.** A busca do culpado mostra a porta e a fase do servidor de outro pack enquanto espera a vez. Onde: apps/desktop/src/features/bisect/server/ServerNow.tsx:13. Avisos do pacote: Entre depois de app-busca-cancelar-e-limpar e bisect-continuar-a-busca. Uma busca pausada antes da atualização compara assinatura antiga com nova: confira o que bisect-continuar-a-busca faz nesse caso e diga no relatório. Desenho aprovado: só textos.

**Quando acontece.** Com o servidor do pack A aberto, a rodada da busca do pack B espera. A tela de B diz "servidor pronto na porta X", que é o de A.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: ServerNow.tsx:13 usa useServerState() sem olhar server.packId.

**Plano de conserto.** ServerNow recebe packId; servidor de outro pack conta como "preparando". BisectPage.tsx:355 passa o packId à seção.

**Teste que deve falhar antes do conserto.** server/BisectServer.test.tsx: estado do servidor com outro packId, fase ready; hoje aparece a porta, depois aparece "preparando".

**Risco do conserto.** Nenhum além do conflito com bisect-continuar-a-busca, que também mexe em BisectPage.tsx.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-38 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:694,700)

### pb-140: Busca do culpado diz "O jogo está aberto" depois de o jogo fechar

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src/i18n/pt-BR/busca-do-culpado.ts:137-145`

**Resumo.** A busca diz "O jogo está aberto" depois de o jogo fechar.

**O defeito.** Busca do culpado diz "O jogo está aberto" depois de o jogo fechar. Onde: apps/desktop/src/i18n/pt-BR/busca-do-culpado.ts:137-145. Avisos do pacote: Entre depois de app-busca-cancelar-e-limpar e bisect-continuar-a-busca. Uma busca pausada antes da atualização compara assinatura antiga com nova: confira o que bisect-continuar-a-busca faz nesse caso e diga no relatório. Desenho aprovado: só textos.

**Quando acontece.** A pessoa testa, fecha o jogo e volta: lê que o jogo está aberto, logo acima de "Se você fechou o jogo, é só responder aqui."

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. A pergunta continua aberta com o jogo fechado (bisect_session.rs:1789-1801) e a frase não muda.

**Plano de conserto.** Trocar por frase verdadeira nos dois casos: "A rodada abriu o jogo com {{count}} mods. Faça no jogo o que causa o problema e diga o que aconteceu." Só texto; o desenho aprovado não muda.

**Teste que deve falhar antes do conserto.** Bisect.test.tsx:455 passa a esperar a frase nova.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-15 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:26,31 (acab-busca-responder-depois-de-fechar))

### pb-141: Nenhum teste cobre a frase do Mixin do Forge no filtro de avisos da busca do culpado

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/bisect_session/tests.rs:1307`

**Resumo.** Falta um teste automático para o texto que o Forge usa nessas falhas.

**O defeito.** Nenhum teste cobre a frase do Mixin do Forge no filtro de avisos da busca do culpado. Onde: apps/desktop/src-tauri/src/bisect_session/tests.rs:1307. Avisos do pacote: Entre depois de app-busca-cancelar-e-limpar e bisect-continuar-a-busca. Uma busca pausada antes da atualização compara assinatura antiga com nova: confira o que bisect-continuar-a-busca faz nesse caso e diga no relatório. Desenho aprovado: só textos.

**Quando acontece.** Se o id for renomeado no catálogo, o filtro para de valer no Forge e travamentos diferentes voltam a ser juntados, com a CI verde.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: apps/desktop/src-tauri/src/bisect_session/tests.rs:1307 só monta "Mixin apply for mod …"; "mixin.apply_failed" está escrito à mão em bisect_session.rs:2013.

**Plano de conserto.** Acrescentar o caso Forge ("Mixin apply failed x.mixins.json:M -&gt; alvo") em WARN esperando hash None e em FATAL esperando hash.

**Teste que deve falhar antes do conserto.** O próprio caso: falha quando se renomeia mixin.apply_failed em log-patterns.toml (provar por mutação).

**Risco do conserto.** Nenhum no app. app-busca-cancelar-e-limpar e bisect-continuar-a-busca mexem no mesmo arquivo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-58 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:769)
