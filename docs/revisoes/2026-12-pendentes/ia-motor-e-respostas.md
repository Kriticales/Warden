<!-- gerado por gera-pendentes.py -->

# O Sensor Sculk não descarta resposta boa nem aceita resposta cortada

- **Pacote:** `ia-motor-e-respostas`
- **Gravidade mais alta:** baixa · **Achados:** 4 (gravidade: 4 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `ia-ids-sem-nomes` (já entrou), `ia-conversa-antiga-com-nome-trocado` (já entrou), `ia-endereco-depois-do-forge` (já entrou), [`ia-conversa-ocupada`](ia-conversa-ocupada.md) (pendente), [`ia-leitura-completa`](ia-leitura-completa.md) (pendente)
- **Vem antes de:** [`ia-modelo-aposentado`](ia-modelo-aposentado.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-ai/src/engine.rs`: pb-78: Em engine.rs, no ramo da responder, considerar também se algum passo devolvido por close() é de propose_* e saiu com ok = true.; pb-79: Em engine.rs, tratar content_filter e model_context_window_exceeded como o Length: recusar no modo Final ou quando há chamadas.; pb-80: known_mods passa a devolver Result. Na falha, a proposta responde que não foi possível ler a lista de mods do pack.
- `crates/warden-ai/tests/laco.rs`: pb-78: teste: tests/laco.rs: cartão pendente no turno 0; no turno 1 o provedor simulado repete a proposta com a responder sem achados.
- `crates/warden-ai/tests/laco_openai.rs`: pb-79: teste: tests/laco_openai.rs e tests/laco_anthropic.rs: resposta com o motivo de parada e responder parcial válida.
- `crates/warden-ai/tests/laco_anthropic.rs`: pb-79: teste: tests/laco_openai.rs e tests/laco_anthropic.rs: resposta com o motivo de parada e responder parcial válida.
- `apps/desktop/src-tauri/src/ai_tools/mod.rs`: pb-80: known_mods passa a devolver Result. Na falha, a proposta responde que não foi possível ler a lista de mods do pack.
- `apps/desktop/src-tauri/src/ai_tools/standalone.rs`: pb-80: known_mods passa a devolver Result. Na falha, a proposta responde que não foi possível ler a lista de mods do pack.
- `crates/warden-ai/src/tools.rs`: pb-80: known_mods passa a devolver Result. Na falha, a proposta responde que não foi possível ler a lista de mods do pack.
- `crates/warden-ai/src/proposals/mod.rs`: pb-80: known_mods passa a devolver Result. Na falha, a proposta responde que não foi possível ler a lista de mods do pack.
- `crates/warden-ai/tests/rede_gemini.rs`: pb-81: teste: Extrair a classificação numa função e testá-la sem rede: hoje Error::Http com Refused reprova.
- `crates/warden-ai/src/evidence.rs`: chamada da função que muda
- `crates/warden-ai/src/proposals/tests.rs`: simulados
- `crates/warden-ai/tests/propostas.rs`: simulados
- `crates/warden-ai/tests/support/mod.rs`: simulados
- `apps/desktop/src-tauri/src/commands/ai.rs`: só a chamada de known_mods
- `apps/desktop/src-tauri/src/ai_tools/tests.rs`: caso do índice ilegível
- `apps/desktop/src-tauri/src/ai_tools/standalone/tests.rs`: simulados

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Muda uma trait da warden-ai e os simulados dela. Não aceite resposta malformada para ganhar tolerância. DE CARONA (só comentário, no mesmo commit do achado mais próximo): crates/warden-ai/tests/rede_gemini.rs:207 diz "teto da conversa" e é o da pergunta.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): laco.rs antes de ia-modelo-aposentado; laco_openai.rs antes de ia-modelo-aposentado; laco_anthropic.rs antes de ia-modelo-aposentado; ai_tools/mod.rs depois de ia-ids-sem-nomes, ia-endereco-depois-do-forge, ia-leitura-completa; standalone.rs depois de ia-ids-sem-nomes, ia-endereco-depois-do-forge, ia-leitura-completa; support/mod.rs antes de ia-modelo-aposentado; ai.rs depois de ia-conversa-antiga-com-nome-trocado, ia-endereco-depois-do-forge, ia-conversa-ocupada, ia-leitura-completa; ai_tools/tests.rs depois de ia-ids-sem-nomes, ia-endereco-depois-do-forge, ia-leitura-completa.

## Achados

### pb-78: Sculk descarta como vazia uma resposta que repete uma proposta ainda pendente e pode terminar em erro

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ia
- **Onde:** `crates/warden-ai/src/engine.rs:491`

**Resumo.** O Sensor Sculk pode jogar fora uma resposta válida que repete uma proposta ainda não decidida e terminar em erro.

**O defeito.** Sculk descarta como vazia uma resposta que repete uma proposta ainda pendente e pode terminar em erro. Onde: crates/warden-ai/src/engine.rs:491. Avisos do pacote: Muda uma trait da warden-ai e os simulados dela. Não aceite resposta malformada para ganhar tolerância. DE CARONA (só comentário, no mesmo commit do achado mais próximo): crates/warden-ai/tests/rede_gemini.rs:207 diz "teto da conversa" e é o da pergunta.

**Quando acontece.** Com um cartão de proposta pendente de uma pergunta anterior, a pessoa pergunta de novo e o modelo repete a mesma proposta junto da responder sem achados. O registro devolve o cartão antigo com sucesso, a resposta é tida como vazia, o laço repete e a pergunta pode acabar em "resposta final vazia".

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale, por leitura: engine.rs:491 usa proposals::made_in_last_turn (proposals/mod.rs:630), que só olha o turno em que o cartão nasceu.

**Plano de conserto.** Em engine.rs, no ramo da responder, considerar também se algum passo devolvido por close() é de propose_* e saiu com ok = true. Se todas as propostas do lote forem recusadas, manter o descarte (o motivo da recusa voltar ao modelo é outra mudança e fica de fora).

**Teste que deve falhar antes do conserto.** tests/laco.rs: cartão pendente no turno 0; no turno 1 o provedor simulado repete a proposta com a responder sem achados. Hoje dá BadResponse; depois a resposta é aceita na primeira vez.

**Risco do conserto.** Baixo: só aceita resposta em que uma proposta foi confirmada.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-9 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:578)

### pb-79: Resposta cortada por filtro (OpenAI) ou por conversa grande demais (Claude) pode ser aceita como completa

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ia
- **Onde:** `crates/warden-ai/src/engine.rs:793`

**Resumo.** Uma resposta cortada pelo provedor pode ser mostrada como se estivesse completa.

**O defeito.** Resposta cortada por filtro (OpenAI) ou por conversa grande demais (Claude) pode ser aceita como completa. Onde: crates/warden-ai/src/engine.rs:793. Avisos do pacote: Muda uma trait da warden-ai e os simulados dela. Não aceite resposta malformada para ganhar tolerância. DE CARONA (só comentário, no mesmo commit do achado mais próximo): crates/warden-ai/tests/rede_gemini.rs:207 diz "teto da conversa" e é o da pergunta.

**Quando acontece.** Numa conversa longa com o Claude o contexto acaba no meio da responder; a chamada parcial ainda é um objeto válido e a tela mostra um resumo sem o resto dos achados, como se fosse a resposta inteira.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: unusable (engine.rs:793) só reconhece refusal e schema_enforcement_failed entre os outros motivos; openai/translate.rs:211 e anthropic/translate.rs:271 entregam content_filter e model_context_window_exceeded como Other. Que esses nomes chegam assim é da documentação das APIs, não foi visto numa resposta real.

**Plano de conserto.** Em engine.rs, tratar content_filter e model_context_window_exceeded como o Length: recusar no modo Final ou quando há chamadas. Atualizar o comentário da função.

**Teste que deve falhar antes do conserto.** tests/laco_openai.rs e tests/laco_anthropic.rs: resposta com o motivo de parada e responder parcial válida. Hoje é aceita; depois conta como malformada e há nova tentativa.

**Risco do conserto.** No contexto esgotado a nova tentativa também falha, e a pessoa vê o erro em vez de uma resposta cortada.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-10 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:580,588)

### pb-80: Com o índice ilegível, a IA ouve que o mod não existe no pack

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** ia
- **Onde:** `apps/desktop/src-tauri/src/ai_tools/mod.rs:163-171; crates/warden-ai/src/tools.rs:190; crates/warden-ai/src/proposals/mod.rs:372-382,559`
- **Também em:** `crates/warden-ai/src/tools.rs:190`, `crates/warden-ai/src/proposals/mod.rs:372-382,559`

**Resumo.** Se a lista de mods não puder ser lida, a IA ouve que o mod não existe no pack.

**O defeito.** Com o índice ilegível, a IA ouve que o mod não existe no pack. Onde: apps/desktop/src-tauri/src/ai_tools/mod.rs:163-171; crates/warden-ai/src/tools.rs:190; crates/warden-ai/src/proposals/mod.rs:372-382,559. Avisos do pacote: Muda uma trait da warden-ai e os simulados dela. Não aceite resposta malformada para ganhar tolerância. DE CARONA (só comentário, no mesmo commit do achado mais próximo): crates/warden-ai/tests/rede_gemini.rs:207 diz "teto da conversa" e é o da pergunta.

**Quando acontece.** O index.toml está estragado. A IA propõe mexer num mod que existe e recebe "o mod não está no pack"; ela então diz isso à pessoa, que fica com a causa errada.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** known_mods passa a devolver Result. Na falha, a proposta responde que não foi possível ler a lista de mods do pack.

**Teste que deve falhar antes do conserto.** Pack com índice inválido e uma proposta sobre um mod presente: a resposta cita a leitura da lista. Hoje diz que o mod não está no pack.

**Risco do conserto.** Muda uma trait da warden-ai e seus simulados. ia-ids-sem-nomes mexe nos mesmos arquivos e não cobre este defeito: fazer depois dele.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-36 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1756)

### pb-81: Teste de rede do Gemini reprova quando a internet cai

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ia
- **Onde:** `crates/warden-ai/tests/rede_gemini.rs:297-321`

**Resumo.** Um teste automático com internet real reprova só porque a conexão caiu.

**O defeito.** Teste de rede do Gemini reprova quando a internet cai. Onde: crates/warden-ai/tests/rede_gemini.rs:297-321. Avisos do pacote: Muda uma trait da warden-ai e os simulados dela. Não aceite resposta malformada para ganhar tolerância. DE CARONA (só comentário, no mesmo commit do achado mais próximo): crates/warden-ai/tests/rede_gemini.rs:207 diz "teto da conversa" e é o da pergunta.

**Quando acontece.** A conexão cai durante os Testes longos: o teste reprova sem defeito no Warden.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: Error::Http não está entre os erros aceitos como "não atendeu" e cai no assert de tempo-limite.

**Plano de conserto.** Aceitar Error::Http como inconclusivo só quando o último pedido medido foi Refused por falta de conexão. Os outros erros continuam reprovando.

**Teste que deve falhar antes do conserto.** Extrair a classificação numa função e testá-la sem rede: hoje Error::Http com Refused reprova.

**Risco do conserto.** Não aceitar erro de resposta malformada.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-26 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:243 (acab-ia-troca-de-modelo-prova))
