<!-- gerado por gera-pendentes.py -->

# Testar em outro modo e cancelar não troca a verificação completa por uma rápida

- **Pacote:** `diagnostico-relatorio-por-modo`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** grande
- **Muda contrato** (comando, tipo do IPC ou formato em disco): sim. Regenerar o `bindings.ts`.
- **Depende de:** [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) (pendente), `ia-ids-sem-nomes` (já entrou), `diag-aviso-ignorado-que-vira-erro` (já entrou), [`diag-fabric-api-com-o-connector`](diag-fabric-api-com-o-connector.md) (pendente), [`diag-dependencia-num-cartao-so`](diag-dependencia-num-cartao-so.md) (pendente), [`diagnostico-dependencias-certas`](diagnostico-dependencias-certas.md) (pendente), [`diagnostico-mod-em-zip`](diagnostico-mod-em-zip.md) (pendente), [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md) (pendente), [`travou-causa-certa`](travou-causa-certa.md) (pendente), [`ia-conversa-ocupada`](ia-conversa-ocupada.md) (pendente), [`ia-leitura-completa`](ia-leitura-completa.md) (pendente)
- **Vem antes de:** [`docs-arquitetura`](docs-arquitetura.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/diagnostics/report.rs`: pb-136: Guardar um relatório por modo: &lt;pack&gt;.json continua o do modo normal (compatível) e &lt;pack&gt;.&lt;modo&gt;.json os outros. store_report e valid_complete usam…
- `apps/desktop/src-tauri/src/commands/diagnostics/mod.rs`: pb-136: Guardar um relatório por modo: &lt;pack&gt;.json continua o do modo normal (compatível) e &lt;pack&gt;.&lt;modo&gt;.json os outros. store_report e valid_complete usam…; pb-137: Em check_snapshot, somar à condição: || setup_changed(state, pack_id, &amp;setup), a mesma função de last_report. É o que ProblemsPage.tsx:35 olha para…
- `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`: pb-136: teste: tests.rs: completa normal com achado de jar, depois rápida AsPlayer no mesmo pack: last_report ainda traz o achado e pass Complete.; pb-137: teste: Ao lado de pack_mudado_durante_a_verificacao_devolve_relatorio_velho: ler os ajustes, trocar o Java do perfil, chamar check_snapshot e…
- `apps/desktop/src-tauri/src/commands/health.rs`: pb-136: Uma função só escolhe o que Problemas, a nota (commands/health.rs:195) e o Sculk (ai_tools/read.rs:551) mostram: entre os que valem para o pack de…
- `apps/desktop/src-tauri/src/ai_tools/read.rs`: pb-136: Uma função só escolhe o que Problemas, a nota (commands/health.rs:195) e o Sculk (ai_tools/read.rs:551) mostram: entre os que valem para o pack de…
- `docs/ARCHITECTURE.md`: pb-136: só o trecho deste assunto (Testar noutro modo e cancelar troca a verificação completa do teste normal por…)
- `docs/decisions/0014-diagnostico-e-ia.md`: pb-136: uma nota datada com a regra nova

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

FORMATO EM DISCO: o arquivo &lt;pack&gt;.json continua o do modo normal; os outros modos ganham arquivo próprio. Versão antiga do app tem de continuar abrindo. O contrato marcado é SÓ o formato em disco: nenhum comando nem tipo do IPC muda, e o bindings.ts tem de sair idêntico (se mudar, algo passou do escopo). A regra nova (um relatório por modo; o completo mais novo que ainda vale é o que aparece) entra numa nota datada da ADR-0014, no mesmo commit. O achado é baixo: se o conserto crescer, pare e proponha o menor, que é não deixar a verificação rápida de outro modo gravar por cima de uma completa que ainda vale para o pack.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): report.rs depois de diag-aviso-ignorado-que-vira-erro, diag-dependencia-num-cartao-so; diagnostics/mod.rs depois de curseforge-chave-e-cliente, diag-aviso-ignorado-que-vira-erro, diag-dependencia-num-cartao-so, diagnostico-dependencias-certas; diagnostics/tests.rs depois de curseforge-chave-e-cliente, diag-aviso-ignorado-que-vira-erro, diag-fabric-api-com-o-connector, diag-dependencia-num-cartao-so, diagnostico-dependencias-certas, diagnostico-mod-em-zip, diagnostico-desligado-ou-sem-loja, travou-causa-certa; health.rs depois de diag-aviso-ignorado-que-vira-erro; read.rs depois de ia-ids-sem-nomes, ia-conversa-ocupada, ia-leitura-completa.

## Achados

### pb-136: Testar noutro modo e cancelar troca a verificação completa do teste normal por uma rápida

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/commands/diagnostics/report.rs:509-511; apps/desktop/src-tauri/src/commands/diagnostics/mod.rs:320-362`
- **Também em:** `apps/desktop/src-tauri/src/commands/diagnostics/mod.rs:320-362`

**Resumo.** Se você começa um teste em outro modo e cancela, Problemas perde a verificação completa e fica com uma rápida, que vê menos.

**O defeito.** Testar noutro modo e cancelar troca a verificação completa do teste normal por uma rápida. Onde: apps/desktop/src-tauri/src/commands/diagnostics/report.rs:509-511; apps/desktop/src-tauri/src/commands/diagnostics/mod.rs:320-362. Avisos do pacote: FORMATO EM DISCO: o arquivo &lt;pack&gt;.json continua o do modo normal; os outros modos ganham arquivo próprio. Versão antiga do app tem de continuar abrindo. O contrato marcado é SÓ o formato em disco: nenhum comando nem tipo do IPC muda, e o bindings.ts tem de sair idêntico (se mudar, algo passou do escopo). A regra nova (um relatório por modo; o completo mais novo que ainda vale é o que aparece) entra numa nota datada da ADR-0014, no mesmo commit. O achado é baixo: se o conserto crescer, pare e proponha o menor, que é não deixar a verificação rápida de outro modo gravar por cima de uma completa que ainda vale para o pack.

**Quando acontece.** Verificar agora (completa) acha um conflito dentro dos jars. Depois, Testar como o jogador recebe e cancelar: Problemas e a nota passam a mostrar só a rápida, e o conflito some até a próxima verificação completa.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: um arquivo só por pack, e valid_complete exige os mesmos ajustes, que incluem o modo. Vale para qualquer troca de modo (como o jogador recebe, desempenho, servidor), não só o citado. | Outra fonte (registro-24): Lido: report_file é &lt;pack&gt;.json; valid_complete (mod.rs:350) só aproveita a completa se os ajustes, com o modo, forem iguais; senão store_report grava a rápida por cima. | Outra fonte (s1-12): Sim: há um relatório só por pack. É o mesmo defeito de pb-136 e pb-136: contar uma vez.

**Plano de conserto.** Guardar um relatório por modo: &lt;pack&gt;.json continua o do modo normal (compatível) e &lt;pack&gt;.&lt;modo&gt;.json os outros. store_report e valid_complete usam o arquivo do modo conferido. Uma função só escolhe o que Problemas, a nota (commands/health.rs:195) e o Sculk (ai_tools/read.rs:551) mostram: entre os que valem para o pack de agora, o completo mais novo; sem completo, o mais novo. Assim um rápido de outro modo nunca esconde um completo. Os arquivos ficam na mesma pasta. ARCHITECTURE:692 muda; o contrato do IPC não. No mesmo commit, uma nota datada na ADR-0014 (diagnóstico) com a regra nova: um relatório por modo e qual deles as telas mostram.

**Teste que deve falhar antes do conserto.** tests.rs: completa normal com achado de jar, depois rápida AsPlayer no mesmo pack: last_report ainda traz o achado e pass Complete. Hoje traz a rápida.

**Risco do conserto.** Um completo de outro modo pode aparecer em Problemas (já acontece hoje). Conferir que mudança no pack ainda deixa todos velhos.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-30 (para-depois.md:256); registro-24 (docs/revisoes/2026-12-revisao-completa.md:215); s1-12 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:497 (acab-verificacao-do-teste-certo)); s3-13 (pendentes/sobras-2612.md:1116-1117, 1120, 1127 e 1131)

### pb-137: Trocar o Java ou os opcionais durante a verificação não marca a resposta como velha na hora

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/commands/diagnostics/mod.rs:299-312`

**Resumo.** Trocar o Java durante a verificação não marca o resultado como velho na hora.

**O defeito.** Trocar o Java ou os opcionais durante a verificação não marca a resposta como velha na hora. Onde: apps/desktop/src-tauri/src/commands/diagnostics/mod.rs:299-312. Avisos do pacote: FORMATO EM DISCO: o arquivo &lt;pack&gt;.json continua o do modo normal; os outros modos ganham arquivo próprio. Versão antiga do app tem de continuar abrindo. O contrato marcado é SÓ o formato em disco: nenhum comando nem tipo do IPC muda, e o bindings.ts tem de sair idêntico (se mudar, algo passou do escopo). A regra nova (um relatório por modo; o completo mais novo que ainda vale é o que aparece) entra numa nota datada da ADR-0014, no mesmo commit. O achado é baixo: se o conserto crescer, pare e proponha o menor, que é não deixar a verificação rápida de outro modo gravar por cima de uma completa que ainda vale para o pack.

**Quando acontece.** Com a verificação completa rodando, trocar o Java do perfil: a resposta aparece como atual e Problemas não confere de novo até a pessoa sair e voltar.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: check_snapshot calcula stale só pelo resumo do pack. last_report (linhas 393-407) já compara os ajustes com setup_changed. A leitura seguinte corrige. | Outra fonte (registro-25): Lido: em check_snapshot, stale só compara o resumo do pack; setup_changed (410) é usado só em last_report.

**Plano de conserto.** Em check_snapshot, somar à condição: || setup_changed(state, pack_id, &amp;setup), a mesma função de last_report. É o que ProblemsPage.tsx:35 olha para verificar de novo.

**Teste que deve falhar antes do conserto.** Ao lado de pack_mudado_durante_a_verificacao_devolve_relatorio_velho: ler os ajustes, trocar o Java do perfil, chamar check_snapshot e exigir stale. Hoje sai falso.

**Risco do conserto.** Verificação de um teste com perfil que não é o ativo sairia como velha, igual ao que last_report já faz; conferir que isso não põe a tela em repetição (ela confere o próximo teste, com o perfil ativo).

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-32 (para-depois.md:258); registro-25 (docs/revisoes/2026-12-revisao-completa.md:216); s3-17 (pendentes/sobras-2612.md:1128)
