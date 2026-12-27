<!-- gerado por gera-pendentes.py -->

# Os testes automáticos da busca do culpado provam o que dizem

- **Pacote:** `culpado-testes-firmes`
- **Gravidade mais alta:** baixa · **Achados:** 3 (gravidade: 3 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `app-busca-cancelar-e-limpar` (já entrou), `bisect-continuar-a-busca` (já entrou), [`culpado-falhas-e-textos`](culpado-falhas-e-textos.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/bisect_session/tests.rs`: pb-142: teste: Trocar o ramo da linha 1822 por um que encerra a rodada: o teste tem de falhar sempre (repetir 20 vezes).; pb-143: Conferir também bisect_session/tests.rs:1514, que usa o mesmo valor com outra guarda.; pb-144: teste: O próprio teste, com atraso artificial de 1 s na segunda chamada: hoje reprova, depois passa; com o modelo apagado antes da segunda…
- `apps/desktop/src-tauri/src/bisect_session.rs`: pb-142: Esperar um sinal que só exista depois de a saída do servidor ser entregue, com um ajudante cfg(test), antes de responder.
- `apps/desktop/src-tauri/src/bisect_server/tests.rs`: pb-143: Conferir também bisect_session/tests.rs:1514, que usa o mesmo valor com outra guarda.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Só código de teste. Prove cada um por injeção (tire a linha que ele protege e veja reprovar), sem deixar a injeção no commit. Um deles é #[ignore] e precisa de Java e internet.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): bisect_session/tests.rs depois de app-busca-cancelar-e-limpar, bisect-continuar-a-busca, culpado-falhas-e-textos; bisect_session.rs depois de app-busca-cancelar-e-limpar, bisect-continuar-a-busca.

## Achados

### pb-142: Teste do servidor na busca do culpado pode passar sem provar o que diz

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** testes
- **Onde:** `apps/desktop/src-tauri/src/bisect_session/tests.rs:1020-1025; apps/desktop/src-tauri/src/bisect_session.rs:1822`
- **Também em:** `apps/desktop/src-tauri/src/bisect_session.rs:1822`

**Resumo.** Um teste da busca com servidor pode passar sem provar nada.

**O defeito.** Teste do servidor na busca do culpado pode passar sem provar o que diz. Onde: apps/desktop/src-tauri/src/bisect_session/tests.rs:1020-1025; apps/desktop/src-tauri/src/bisect_session.rs:1822. Avisos do pacote: Só código de teste. Prove cada um por injeção (tire a linha que ele protege e veja reprovar), sem deixar a injeção no commit. Um deles é #[ignore] e precisa de Java e internet.

**Quando acontece.** Alguém remove o tratamento do servidor que fecha normalmente e o teste continua verde conforme o tempo da máquina.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: antes de responder, o teste só espera a porta ficar livre, e a saída do servidor chega depois disso.

**Plano de conserto.** Esperar um sinal que só exista depois de a saída do servidor ser entregue, com um ajudante cfg(test), antes de responder.

**Teste que deve falhar antes do conserto.** Trocar o ramo da linha 1822 por um que encerra a rodada: o teste tem de falhar sempre (repetir 20 vezes).

**Risco do conserto.** Os pacotes app-busca-cancelar-e-limpar e bisect-continuar-a-busca mexem nos mesmos arquivos: fazer depois deles.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-14 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:24 (acab-busca-responder-depois-de-fechar))

### pb-143: Teste "cancelar antes da primeira rodada": a guarda de 60 s é igual ao tempo em que o servidor simulado fica pronto sozinho

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/src-tauri/src/bisect_server/tests.rs:532-552; apps/desktop/src-tauri/src/bisect_session/tests.rs:588 e 632`
- **Também em:** `apps/desktop/src-tauri/src/bisect_session/tests.rs:588 e 632`

**Resumo.** Um teste usa o mesmo tempo para a espera e para o limite, e pode se enganar.

**O defeito.** Teste "cancelar antes da primeira rodada": a guarda de 60 s é igual ao tempo em que o servidor simulado fica pronto sozinho. Onde: apps/desktop/src-tauri/src/bisect_server/tests.rs:532-552; apps/desktop/src-tauri/src/bisect_session/tests.rs:588 e 632. Avisos do pacote: Só código de teste. Prove cada um por injeção (tire a linha que ele protege e veja reprovar), sem deixar a injeção no commit. Um deles é #[ignore] e precisa de Java e internet.

**Quando acontece.** Se o cancelamento deixar de interromper a espera do servidor, o servidor fica pronto quase junto com o fim da guarda, e o defeito pode passar.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: "lento 60000" e timeout de 60 s nos dois testes. O teste irmão de server_mode_tests.rs:355 já usa 600000. | Outra fonte (s2-88): Vale: bisect_server/tests.rs:535 usa "lento 60000" e a guarda é de 60 s (linha 548).

**Plano de conserto.** Trocar "lento 60000" por "lento 600000" nos dois testes (e o comentário "demora 60 s"). Conferir também bisect_session/tests.rs:1514, que usa o mesmo valor com outra guarda. Os prazos não mudam.

**Teste que deve falhar antes do conserto.** Prova por injeção: tirando a olhada no cancelamento de wait_ready, os testes precisam reprovar com folga. Não há falha no código de agora.

**Risco do conserto.** Se o processo simulado não for encerrado, ele vive mais tempo; os testes já conferem que o servidor fechou.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-7 (para-depois.md:214 (1)); s2-88 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:881)

### pb-144: Teste do mundo com servidor real exige menos de 1 s de relógio para provar que o modelo foi reaproveitado

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/src-tauri/src/bisect_session/tests.rs:1168-1174`

**Resumo.** Um teste com servidor de verdade depende de o computador ser rápido.

**O defeito.** Teste do mundo com servidor real exige menos de 1 s de relógio para provar que o modelo foi reaproveitado. Onde: apps/desktop/src-tauri/src/bisect_session/tests.rs:1168-1174. Avisos do pacote: Só código de teste. Prove cada um por injeção (tire a linha que ele protege e veja reprovar), sem deixar a injeção no commit. Um deles é #[ignore] e precisa de Java e internet.

**Quando acontece.** Rodar o teste sob demanda numa máquina carregada: a segunda chamada reaproveita o modelo e mesmo assim reprova por tempo.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: assert!(clock.elapsed() &lt; 1 s). O teste é #[ignore = "servidor"] (linha 1119), então só roda à mão: não derruba a CI comum. | Outra fonte (s2-89): Vale: bisect_session/tests.rs:1174. É um teste de máquina real; não vi falha registrada.

**Plano de conserto.** Trocar o relógio por prova direta: guardar a data de modificação do mundo.json (world::MARKER_FILE) e do level.dat antes da segunda chamada e exigir que não mudem, e que a pasta bisect-world-server não reapareça.

**Teste que deve falhar antes do conserto.** O próprio teste, com atraso artificial de 1 s na segunda chamada: hoje reprova, depois passa; com o modelo apagado antes da segunda chamada, a conferência nova reprova.

**Risco do conserto.** Nenhum no app. Precisa de Java e internet para rodar.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-8 (para-depois.md:214 (2)); s2-89 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:883)
