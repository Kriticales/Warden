<!-- gerado por gera-pendentes.py -->

# Conversa com um modelo de IA que saiu do ar diz o que fazer

- **Pacote:** `ia-modelo-aposentado`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** médio
- **Muda contrato** (comando, tipo do IPC ou formato em disco): sim. Regenerar o `bindings.ts`.
- **Depende de:** [`ia-motor-e-respostas`](ia-motor-e-respostas.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-ai/src/error.rs`: pb-82: Nos três provedores, reconhecer a recusa de modelo inexistente ou sem acesso (404 no endereço de geração, mais o motivo que o corpo traz) numa…
- `crates/warden-ai/src/providers/chat.rs`: pb-82: Nos três provedores, reconhecer a recusa de modelo inexistente ou sem acesso (404 no endereço de geração, mais o motivo que o corpo traz) numa…
- `crates/warden-ai/src/providers/gemini/mod.rs`: pb-82: Nos três provedores, reconhecer a recusa de modelo inexistente ou sem acesso (404 no endereço de geração, mais o motivo que o corpo traz) numa…
- `crates/warden-ai/src/providers/openai/mod.rs`: pb-82: Nos três provedores, reconhecer a recusa de modelo inexistente ou sem acesso (404 no endereço de geração, mais o motivo que o corpo traz) numa…
- `crates/warden-ai/src/providers/anthropic/mod.rs`: pb-82: Nos três provedores, reconhecer a recusa de modelo inexistente ou sem acesso (404 no endereço de geração, mais o motivo que o corpo traz) numa…
- `apps/desktop/src/i18n/errors/ai.ts`: pb-82: só as frases deste achado
- `apps/desktop/src/lib/ipc/bindings.ts`: pb-82: Regenerar bindings.ts.
- `crates/warden-ai/tests/laco.rs`: caso do Gemini
- `crates/warden-ai/tests/laco_openai.rs`: caso da OpenAI
- `crates/warden-ai/tests/laco_anthropic.rs`: caso do Claude
- `crates/warden-ai/tests/support/mod.rs`: resposta simulada de modelo que não existe

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

MUDA CONTRATO (código de erro novo): regenere o bindings.ts. Não troque o modelo sozinho (ADR-0064). Confira na documentação de cada provedor o corpo da recusa; se não der para confirmar um deles, trate só o 404 da chamada de geração.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): laco.rs depois de ia-motor-e-respostas; laco_openai.rs depois de ia-motor-e-respostas; laco_anthropic.rs depois de ia-motor-e-respostas; support/mod.rs depois de ia-motor-e-respostas.

## Achados

### pb-82: Conversa com um modelo que o provedor aposentou só diz "Tente de novo", sem saída

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** ia
- **Onde:** `crates/warden-ai/src/providers/gemini/mod.rs:39 (e openai/mod.rs:40, anthropic/mod.rs:43); apps/desktop/src/i18n/errors/ai.ts:40`
- **Também em:** `apps/desktop/src/i18n/errors/ai.ts:40`

**Resumo.** Se o modelo de uma conversa antiga foi aposentado pelo provedor, o Warden só diz "Tente de novo", o que nunca vai funcionar.

**O defeito.** Conversa com um modelo que o provedor aposentou só diz "Tente de novo", sem saída. Onde: crates/warden-ai/src/providers/gemini/mod.rs:39 (e openai/mod.rs:40, anthropic/mod.rs:43); apps/desktop/src/i18n/errors/ai.ts:40. Avisos do pacote: MUDA CONTRATO (código de erro novo): regenere o bindings.ts. Não troque o modelo sozinho (ADR-0064). Confira na documentação de cada provedor o corpo da recusa; se não der para confirmar um deles, trate só o 404 da chamada de geração.

**Quando acontece.** Conversa guardada há meses; o provedor desliga aquele modelo. A pessoa pergunta de novo, tenta várias vezes e relata um defeito que não existe. Uma conversa nova funcionaria.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Por leitura: resolve_turn_model (commands/ai.rs:1140) não troca o modelo já gravado; a recusa vira REJECTED, "recusou o pedido (código 404). Tente de novo; se continuar, copie os detalhes técnicos e registre o problema". Não reproduzido com modelo aposentado de verdade: que a resposta seja 404 é inferência.

**Plano de conserto.** Nos três provedores, reconhecer a recusa de modelo inexistente ou sem acesso (404 no endereço de geração, mais o motivo que o corpo traz) numa variante própria, com código novo do domínio ai. Frase: o modelo desta conversa não está mais disponível para a sua chave; comece uma conversa nova. Não repetir o pedido. Não trocar o modelo sozinho: seria mudança de comportamento da ADR-0064. Regenerar bindings.ts.

**Teste que deve falhar antes do conserto.** Em cada provedor, servidor simulado com 404 de modelo: o código é o novo, sem repetição; hoje é REJECTED.

**Risco do conserto.** Não confundir com 404 de outra causa: só na chamada de geração. Conferir na documentação de cada provedor o corpo da recusa.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-87 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3122)
