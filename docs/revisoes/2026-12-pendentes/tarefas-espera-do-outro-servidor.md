<!-- gerado por gera-pendentes.py -->

# Tarefas diz que está esperando o servidor de outro pack fechar

- **Pacote:** `tarefas-espera-do-outro-servidor`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** `app-scripts-servidor-local` (já entrou)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/server_session.rs`: só ServerSessions::begin e o teste dele
- `apps/desktop/src/app/tasks/TasksDrawer.tsx`: o texto da espera
- `apps/desktop/src/app/tasks/TasksDrawer.test.tsx`: casos novos, no fim
- `apps/desktop/src/i18n/pt-BR/servidor.ts`: o nome da etapa nova

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

O tipo da operação não serve para distinguir (test.start também espera a trava do pack): use a etapa, como diz o registro. Depois da espera, a etapa seguinte do teste substitui essa sozinha: confira que a frase não fica presa. A espera em si (quem espera quem) não muda.

## Achados

### pa-38: Tarefas diz "Aguardando outra operação neste pack" quando o servidor local espera o de outro pack

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mensagem-enganosa
- **Onde:** `apps/desktop/src/app/tasks/TasksDrawer.tsx:40`
- **Também em:** `apps/desktop/src-tauri/src/server_session.rs:322`, `apps/desktop/src/i18n/pt-BR/tarefas.ts:29`

**Resumo.** Quando um teste com servidor espera o servidor de outro pack fechar, a gaveta Tarefas diz que há outra operação "neste pack". Passa a dizer o que está esperando de verdade.

**O defeito.** Tarefas diz "Aguardando outra operação neste pack" quando o servidor local espera o de outro pack

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

ServerSessions::begin usa set_waiting_for_lock, e a gaveta tem um texto só (i18n/pt-BR/tarefas.ts:29).

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: o tipo da operação (`test.start`) também espera a trava do pack, então o tipo NÃO distingue. Use uma etapa: em ServerSessions::begin, operation.stage("esperar-servidor", &lt;chave&gt;) antes de set_waiting_for_lock(true) (o método é `stage`, do ProgressSink; `set_stage` não existe). Na gaveta, com waitingForLock e essa etapa, mostre o texto dela.

**Quando acontece.** Servidor do pack A aberto, a pessoa testa o pack B com servidor: procura no B uma operação que não existe.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** CORRIGIDO PELO PLANEJADOR: o tipo da operação não distingue; usar a etapa (ver a descrição).

TasksDrawer.tsx: quando a operação que espera é a do servidor local, mostrar "Aguardando o outro servidor local fechar". Conferir pelo tipo da operação; se o mesmo tipo também esperar a trava do pack, usar uma etapa (set_stage) posta em begin antes da espera. Sem estado novo no contrato.

**Teste que deve falhar antes do conserto.** Teste da gaveta: operação do servidor em waitingForLock mostra a frase nova; exportação continua com a antiga.

**Risco do conserto.** Nenhum.

**De onde veio.** docs/versoes/1.1.3.md:231 (item notas-58 de pendentes/a/levantamento)
