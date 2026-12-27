<!-- gerado por gera-pendentes.py -->

# A busca de configs volta a ficar atual sozinha depois de uma falha

- **Pacote:** `configs-busca-e-marcas`
- **Gravidade mais alta:** baixa · **Achados:** 5 (gravidade: 5 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md), [`testes-rust-firmes`](testes-rust-firmes.md)

## O que o conserto pode alterar

- `crates/warden-configs/src/index/live.rs`: pb-155: No Err: registrar aviso no log, devolver os caminhos a pending.forced, marcar dirty e tentar de novo com espera curta crescente e teto (por exemplo…
- `crates/warden-configs/tests/index.rs`: pb-155: teste: crates/warden-configs/tests/index.rs: lister que falha na segunda chamada e acerta depois; editar um arquivo uma vez e esperar o resultado…; pb-158: teste: Teste com um lister que segura a tentativa 0: o settle não pode voltar antes de o conteúdo da tentativa 1 aparecer.
- `crates/warden-scripts/src/problems.rs`: pb-156: teste: Em problems.rs: client.log com 600 erros com arquivo e server.log com 1; o do servidor tem de estar no resultado.
- `crates/warden-server/src/markers.rs`: pb-157: teste: Em markers.rs: ERROR inofensivo, mais de 12 linhas comuns, depois 'Exception in thread "main" …' e o stack: o trecho tem de conter a…
- `crates/warden-project/src/configs.rs`: pb-159: Corrigir os três comentários e regenerar bindings.ts.
- `apps/desktop/src-tauri/src/commands/configs.rs`: pb-159: Corrigir os três comentários e regenerar bindings.ts.
- `crates/warden-configs/src/index/model.rs`: pb-159: Corrigir os três comentários e regenerar bindings.ts.
- `apps/desktop/src/lib/ipc/bindings.ts`: pb-159: Corrigir os três comentários e regenerar bindings.ts.
- `apps/desktop/src-tauri/src/commands/configs_search.rs`: só o comentário das linhas 314-315

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Laço de tentativas com teto. problems.rs não é de app-scripts-servidor-local, mas ids.rs e a tela de scripts são: não toque neles. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): commands/configs_search.rs:314-315: com a busca vazia e "Só o que mudou do padrão", o índice devolve uma chave de amostra por arquivo (index/store.rs:163-168), não "todas as chaves alteradas".

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): index.rs antes de testes-rust-firmes.

## Achados

### pb-155: Busca de configs fica com resultado antigo depois de uma falha passageira ao listar a pasta

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `crates/warden-configs/src/index/live.rs:279`

**Resumo.** Depois de uma falha passageira do disco, a busca de configs pode ficar com resultado antigo.

**O defeito.** Busca de configs fica com resultado antigo depois de uma falha passageira ao listar a pasta. Onde: crates/warden-configs/src/index/live.rs:279. Avisos do pacote: Laço de tentativas com teto. problems.rs não é de app-scripts-servidor-local, mas ids.rs e a tela de scripts são: não toque neles. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): commands/configs_search.rs:314-315: com a busca vazia e "Só o que mudou do padrão", o índice devolve uma chave de amostra por arquivo (index/store.rs:163-168), não "todas as chaves alteradas".

**Quando acontece.** O jogo cria e apaga pastas em config/ enquanto a lista é lida; uma subpasta some no meio e a listagem falha. Se for a primeira leitura, a tela fica em "lendo" até a pessoa buscar de novo; depois, mostra valores antigos.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: em sync, Err(_) =&gt; return (live.rs:279) descarta os caminhos avisados (forced), sem log nem nova tentativa. Só uma busca nova pede outra comparação (configs_search.rs:140).

**Plano de conserto.** No Err: registrar aviso no log, devolver os caminhos a pending.forced, marcar dirty e tentar de novo com espera curta crescente e teto (por exemplo 0,5 s até 5 s, 5 vezes). Parar se o índice for solto.

**Teste que deve falhar antes do conserto.** crates/warden-configs/tests/index.rs: lister que falha na segunda chamada e acerta depois; editar um arquivo uma vez e esperar o resultado novo. Hoje nunca chega; depois chega sozinho.

**Risco do conserto.** Laço de tentativas: o teto evita gastar disco para sempre.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-112 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:954,1006)

### pb-156: Um erro repetido a cada tick no client.log esconde os erros dos outros logs do KubeJS

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `crates/warden-scripts/src/problems.rs:315-362`

**Resumo.** Um erro que se repete muito num log esconde os erros dos outros logs dos scripts.

**O defeito.** Um erro repetido a cada tick no client.log esconde os erros dos outros logs do KubeJS. Onde: crates/warden-scripts/src/problems.rs:315-362. Avisos do pacote: Laço de tentativas com teto. problems.rs não é de app-scripts-servidor-local, mas ids.rs e a tela de scripts são: não toque neles. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): commands/configs_search.rs:314-315: com a busca vazia e "Só o que mudou do padrão", o índice devolve uma chave de amostra por arquivo (index/store.rs:163-168), não "todas as chaves alteradas".

**Quando acontece.** Um evento de tick do client_scripts falha 500 vezes ou mais. O erro de receita do server_scripts some do painel, e a pessoa acha que só há um problema.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: read_problems junta startup, server e client numa lista, e most_useful fica com os últimos MAX_PROBLEMS dela; os do client.log, lido por último, vencem o empate.

**Plano de conserto.** Desempatar pela distância até o fim do próprio log, e não pela posição na lista junta, para os três logs dividirem a cota. most_useful passa a receber os grupos por log. A ordem mostrada não muda.

**Teste que deve falhar antes do conserto.** Em problems.rs: client.log com 600 erros com arquivo e server.log com 1; o do servidor tem de estar no resultado. Hoje sai.

**Risco do conserto.** Baixo. ids.rs e a tela de scripts são de app-scripts-servidor-local; problems.rs não é.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-44 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2325,2332)

### pb-157: Servidor que cai com 'Exception in thread "main"' mostra um trecho que não explica a queda

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `crates/warden-server/src/markers.rs:112-150`

**Resumo.** Quando o servidor cai de certo jeito, o trecho mostrado não explica a queda.

**O defeito.** Servidor que cai com 'Exception in thread "main"' mostra um trecho que não explica a queda. Onde: crates/warden-server/src/markers.rs:112-150. Avisos do pacote: Laço de tentativas com teto. problems.rs não é de app-scripts-servidor-local, mas ids.rs e a tela de scripts são: não toque neles. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): commands/configs_search.rs:314-315: com a busca vazia e "Só o que mudou do padrão", o índice devolve uma chave de amostra por arquivo (index/store.rs:163-168), não "todas as chaves alteradas".

**Quando acontece.** O servidor registra um ERROR inofensivo (rede, receita) e depois cai com 'Exception in thread "main"'. As 12 linhas mostradas são as do erro inofensivo. O log completo continua no console.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: is_crash exige o nível de erro na linha, e essa linha da JVM não tem nível; o trecho começa então no primeiro erro das últimas 200 linhas.

**Plano de conserto.** is_crash passa a aceitar também a linha que começa com 'Exception in thread "', com ou sem nível. O resto da regra não muda.

**Teste que deve falhar antes do conserto.** Em markers.rs: ERROR inofensivo, mais de 12 linhas comuns, depois 'Exception in thread "main" …' e o stack: o trecho tem de conter a exceção. Hoje não contém.

**Risco do conserto.** Uma exceção numa thread secundária com que o servidor segue abrindo poderia abrir o trecho: limitar a "main" e "Server thread" se o log de exemplo mostrar isso.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-48 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2341)

### pb-158: Teste do índice de configs pode aceitar o resultado de uma tentativa atrasada

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `crates/warden-configs/tests/index.rs:364`

**Resumo.** Um teste automático da busca pode aceitar um resultado atrasado.

**O defeito.** Teste do índice de configs pode aceitar o resultado de uma tentativa atrasada. Onde: crates/warden-configs/tests/index.rs:364. Avisos do pacote: Laço de tentativas com teto. problems.rs não é de app-scripts-servidor-local, mas ids.rs e a tela de scripts são: não toque neles. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): commands/configs_search.rs:314-315: com a busca vazia e "Só o que mudou do padrão", o índice devolve uma chave de amostra por arquivo (index/store.rs:163-168), não "todas as chaves alteradas".

**Quando acontece.** Depois de uma trava da máquina, a segunda medida é satisfeita pelo trabalho atrasado da primeira: o teste passa sem medir o que diz.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: tests/index.rs:364 espera por "creeperzinho", que casa com o conteúdo antigo; 482 espera só status().available; 519 compara contagem de chamadas.

**Plano de conserto.** Em "arquivo de volta", esperar por creeperzinhoVolta{n}. Em "pasta de volta", gravar segundoTesteVolta{n} e esperar por ela. Em "comparação pedida", esperar a contagem parar antes de anotar o começo.

**Teste que deve falhar antes do conserto.** Teste com um lister que segura a tentativa 0: o settle não pode voltar antes de o conteúdo da tentativa 1 aparecer.

**Risco do conserto.** Nenhum no app.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-123 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:999)

### pb-159: Comentários ainda dizem que a instância só existe depois do primeiro teste

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `crates/warden-project/src/configs.rs:98; apps/desktop/src-tauri/src/commands/configs.rs:54; crates/warden-configs/src/index/model.rs:138`
- **Também em:** `apps/desktop/src-tauri/src/commands/configs.rs:54`, `crates/warden-configs/src/index/model.rs:138`

**Resumo.** Três comentários internos descrevem um comportamento que já mudou.

**O defeito.** Comentários ainda dizem que a instância só existe depois do primeiro teste. Onde: crates/warden-project/src/configs.rs:98; apps/desktop/src-tauri/src/commands/configs.rs:54; crates/warden-configs/src/index/model.rs:138. Avisos do pacote: Laço de tentativas com teto. problems.rs não é de app-scripts-servidor-local, mas ids.rs e a tela de scripts são: não toque neles. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): commands/configs_search.rs:314-315: com a busca vazia e "Só o que mudou do padrão", o índice devolve uma chave de amostra por arquivo (index/store.rs:163-168), não "todas as chaves alteradas".

**Quando acontece.** O comentário de test_available foi corrigido (03e2304a), mas a mesma frase falsa ficou em três lugares e nos bindings gerados.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Em parte: o ponto citado foi corrigido, os outros não. | Outra fonte (s2-119): Só comentários: apps/desktop/src-tauri/src/commands/configs.rs:54, commands/pack_meta.rs:111, crates/warden-project/src/configs.rs:98 e as cópias no bindings.ts.

**Plano de conserto.** Corrigir os três comentários e regenerar bindings.ts.

**Teste que deve falhar antes do conserto.** Sem teste (comentário); a conferência de bindings do check acusa se faltar regenerar.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-44 (&lt;registros da revisão&gt;/para-depois.md:162); s2-119 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:981,988)
