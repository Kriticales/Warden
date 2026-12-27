<!-- gerado por gera-pendentes.py -->

# Descartar diz quais arquivos não voltaram porque outro programa os segurava

- **Pacote:** `captura-descartar-diz-o-que-ficou`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** médio
- **Muda contrato** (comando, tipo do IPC ou formato em disco): sim. Regenerar o `bindings.ts`.
- **Depende de:** `captura-arquivo-preso-nao-perde-a-lista` (já entrou)
- **Vem antes de:** [`captura-diz-a-verdade`](captura-diz-a-verdade.md), [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-instance/src/capture.rs`: restore_instance, discard e finish_apply (o que devolvem)
- `crates/warden-instance/tests/capture.rs`: casos novos, no fim
- `apps/desktop/src-tauri/src/commands/capture.rs`: capture_discard e discard_impl; testes no fim
- `apps/desktop/src/features/capture/api.ts`: o tipo novo
- `apps/desktop/src/features/capture/components/CaptureReview.tsx`: o aviso
- `apps/desktop/src/features/capture/CapturePendingView.tsx`: o aviso
- `apps/desktop/src/features/capture/Capture.test.tsx`: casos novos, no fim
- `apps/desktop/src/i18n/pt-BR/captura.ts`: a frase nova
- `apps/desktop/src/lib/ipc/bindings.ts`: regenerado

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Muda o que capture_discard devolve. Um arquivo que ficou não é erro: a captura fica resolvida como hoje. Confira se capture_apply ("Trazer") também usa a informação e, se usar, mostre a mesma frase. A trava do pack não muda.

## Achados

### pa-27: Descartar tudo com arquivo preso não diz que ele ficou

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** mensagem-enganosa
- **Onde:** `crates/warden-instance/src/capture.rs:822`
- **Também em:** `apps/desktop/src-tauri/src/commands/capture.rs:308`, `apps/desktop/src/features/capture/api.ts`, `apps/desktop/src/features/capture/components/CaptureReview.tsx`, `apps/desktop/src/features/capture/CapturePendingView.tsx`, `apps/desktop/src/i18n/pt-BR/captura.ts`, `apps/desktop/src/lib/ipc/bindings.ts`

**Resumo.** Em "Descartar", se um arquivo está preso por outro programa, a tela diz que tudo voltou ao do pack, e não voltou. Passa a dizer qual ficou.

**O defeito.** Descartar tudo com arquivo preso não diz que ele ficou

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

restore_instance só registra no log; discard_impl devolve só a quantidade, e a tela diz "no próximo teste, a instância de teste volta a ter as configs do pack" (i18n/pt-BR/captura.ts:20).

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: restore_instance só registra no log; capture_discard devolve um número.

**Quando acontece.** Config aberta num editor que a trava: a pessoa lê que voltou ao do pack, mas o teste seguinte para e pergunta.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** restore_instance devolve também os que ficaram; discard e finish_apply repassam; capture_discard responde { restored, kept: [caminhos] }; a tela troca o aviso por um que cita os que ficaram e diz que o próximo teste pergunta antes de trocá-los.

**Teste que deve falhar antes do conserto.** Windows (share_mode) no Rust e, para rodar no Linux, um caminho que não se apaga (pasta sem permissão): kept deve trazê-lo. Teste de tela: resposta com kept mostra o nome do arquivo.

**Risco do conserto.** Muda contrato do IPC. Sem mudança na trava.

**De onde veio.** docs/versoes/1.1.3.md:190 (item notas-12 de pendentes/a/levantamento)
