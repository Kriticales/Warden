<!-- gerado por gera-pendentes.py -->

# Fechar o Warden espera a pergunta sobre configs não salvas antes de cancelar tarefas

- **Pacote:** `fechar-espera-a-janela`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** [`app-fechar-espera-criar-pack`](app-fechar-espera-criar-pack.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/quit.rs`: pb-166: teste: quit.rs, relógio do Tokio pausado: hold() aos 500 ms -&gt; a tarefa não foi cancelada e a janela não fecha.
- `docs/decisions/0122-fechar-espera-a-gravacao.md`: pb-166: só o trecho deste assunto (Com configs não salvas, uma resposta lenta da janela pode cancelar tarefas…)

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Não muda a trava. A onda3 (app-fechar-espera-criar-pack) mexe antes em quit.rs e na ADR-0122: parta do que ela deixou.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): quit.rs depois de app-fechar-espera-criar-pack.

## Achados

### pb-166: Com configs não salvas, uma resposta lenta da janela pode cancelar tarefas antes da pergunta

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** dados
- **Onde:** `apps/desktop/src-tauri/src/commands/quit.rs:27 e 216-223; apps/desktop/src/features/test/QuitWithGameDialog.tsx:31-38`
- **Também em:** `apps/desktop/src/features/test/QuitWithGameDialog.tsx:31-38`

**Resumo.** Ao fechar o app com configs não salvas, uma janela lenta pode fazer o Warden cancelar tarefas antes de perguntar a você.

**O defeito.** Com configs não salvas, uma resposta lenta da janela pode cancelar tarefas antes da pergunta. Onde: apps/desktop/src-tauri/src/commands/quit.rs:27 e 216-223; apps/desktop/src/features/test/QuitWithGameDialog.tsx:31-38. Avisos do pacote: Não muda a trava. A onda3 (app-fechar-espera-criar-pack) mexe antes em quit.rs e na ADR-0122: parta do que ela deixou.

**Quando acontece.** Config não salva e um download em curso; a pessoa clica no X com a máquina lenta e a janela leva mais de 100 ms para responder. O download é cancelado, embora ela escolha continuar no app.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Dúvida que a fonte deixou aberta; conferida por leitura: a espera dá um único POLL de 100 ms para o quit_hold chegar e depois chama cancel_stoppable. A ADR-0122 (linha 16) promete que o quit_hold vem "antes de qualquer tarefa ser cancelada". Não executado; raro.

**Plano de conserto.** Em wait_for_work, separar a primeira espera: até 1 s pelo quit_hold (constante própria) antes do primeiro cancel_stoppable; se nesse tempo não sobrar trabalho, seguir. As voltas seguintes continuam em 100 ms. Atualizar a ADR-0122.

**Teste que deve falhar antes do conserto.** quit.rs, relógio do Tokio pausado: hold() aos 500 ms -&gt; a tarefa não foi cancelada e a janela não fecha. Hoje reprova.

**Risco do conserto.** Baixo: fechar com uma tarefa cancelável demora até 1 s a mais. Não muda a trava.

**De onde veio.** levantamento dos pendentes de 26/12/2026: soltos-23 (acabamento/revisao-de-liberacao-113-resultado.json: cobertura (rust-comandos-do-pack, dúvida 3))
