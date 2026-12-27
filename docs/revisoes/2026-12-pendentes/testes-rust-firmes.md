<!-- gerado por gera-pendentes.py -->

# Testes automáticos que podiam reprovar sem defeito, ou passar com defeito, ficam confiáveis

- **Pacote:** `testes-rust-firmes`
- **Gravidade mais alta:** baixa · **Achados:** 5 (gravidade: 5 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `instance-copia-e-cache` (já entrou), `teste-config-desmarcada-na-1-1-2` (já entrou), [`export-sem-carregar-tudo-na-memoria`](export-sem-carregar-tudo-na-memoria.md) (pendente), [`teste-minecraft-fora-da-tabela`](teste-minecraft-fora-da-tabela.md) (pendente), [`importar-cancelar-e-nomes`](importar-cancelar-e-nomes.md) (pendente), [`configs-busca-e-marcas`](configs-busca-e-marcas.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/lock_rule_tests/cases/change_version.rs`: pb-173: Acrescentar assert!(set.check.is_some()) ao caso.
- `crates/warden-project/tests/watch.rs`: pb-174: teste: Congelar o processo por 3 s durante a medida (como os testes do Control já fazem): hoje reprova, depois repete e passa. Um atraso real no…
- `crates/warden-instance/tests/conformance_semantica.rs`: pb-174: teste: Congelar o processo por 3 s durante a medida (como os testes do Control já fazem): hoje reprova, depois repete e passa. Um atraso real no…
- `crates/warden-project/tests/packs.rs`: pb-174: teste: Congelar o processo por 3 s durante a medida (como os testes do Control já fazem): hoje reprova, depois repete e passa. Um atraso real no…; pb-175: teste: Não há teste novo; a prova é a busca por fs::rename no arquivo e a CI do Windows.
- `crates/warden-import/tests/import.rs`: pb-174: teste: Congelar o processo por 3 s durante a medida (como os testes do Control já fazem): hoje reprova, depois repete e passa. Um atraso real no…
- `crates/warden-configs/tests/index.rs`: pb-174: teste: Congelar o processo por 3 s durante a medida (como os testes do Control já fazem): hoje reprova, depois repete e passa. Um atraso real no…
- `apps/desktop/src-tauri/src/commands/prism.rs`: pb-176: No começo de run_after_waiting, chamar o auxiliar packwiz(&amp;state) de lock_rule_tests/support.rs, que falha na hora e diz que o binário falta.
- `apps/desktop/src-tauri/src/lock_rule_tests/templates.rs`: pb-177: Manter um molde e trocar os usos em cases/server_pack.rs, cases/test_session.rs e cases/already_compliant.rs.
- `apps/desktop/src-tauri/src/lock_rule_tests/cases/server_pack.rs`: pb-177: Manter um molde e trocar os usos em cases/server_pack.rs, cases/test_session.rs e cases/already_compliant.rs.
- `apps/desktop/src-tauri/src/lock_rule_tests/cases/test_session.rs`: pb-177: Manter um molde e trocar os usos em cases/server_pack.rs, cases/test_session.rs e cases/already_compliant.rs.
- `apps/desktop/src-tauri/src/lock_rule_tests/cases/already_compliant.rs`: pb-177: Manter um molde e trocar os usos em cases/server_pack.rs, cases/test_session.rs e cases/already_compliant.rs.
- `crates/warden-configs/tests/stopwatch/mod.rs`: vira apoio comum (os outros testes o incluem por caminho), sem afrouxar

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Os limites de tempo são critérios da SPEC: não aumente nenhum. O controle do relógio (crates/warden-configs/tests/stopwatch/) descarta só a medida em que a própria máquina parou.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): conformance_semantica.rs depois de instance-copia-e-cache, teste-config-desmarcada-na-1-1-2; import.rs depois de importar-cancelar-e-nomes; index.rs depois de configs-busca-e-marcas; prism.rs depois de export-sem-carregar-tudo-na-memoria; test_session.rs depois de teste-minecraft-fora-da-tabela.

## Achados

### pb-173: O teste da troca de loader passa mesmo se a conferência não rodar

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/src-tauri/src/lock_rule_tests/cases/change_version.rs:165-178`

**Resumo.** O teste da troca de loader passa mesmo se a conferência não rodar.

**O defeito.** O teste da troca de loader passa mesmo se a conferência não rodar. Onde: apps/desktop/src-tauri/src/lock_rule_tests/cases/change_version.rs:165-178. Avisos do pacote: Os limites de tempo são critérios da SPEC: não aumente nenhum. O controle do relógio (crates/warden-configs/tests/stopwatch/) descarta só a medida em que a própria máquina parou.

**Quando acontece.** Se a conferência depois da troca passar a falhar, o caso continua verde e a regra da trava deixa de ser provada na parte mais longa do comando.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Acrescentar assert!(set.check.is_some()) ao caso.

**Teste que deve falhar antes do conserto.** Injetar uma falha na conferência: o caso tem de reprovar. Hoje passa.

**Risco do conserto.** Nenhum: só teste.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-42 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1782-1783)

### pb-174: Testes com limite de relógio podem reprovar numa máquina carregada, sem defeito

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** testes
- **Onde:** `crates/warden-project/tests/watch.rs:15`

**Resumo.** Testes com limite de relógio podem reprovar num computador ocupado, sem defeito.

**O defeito.** Testes com limite de relógio podem reprovar numa máquina carregada, sem defeito. Onde: crates/warden-project/tests/watch.rs:15. Avisos do pacote: Os limites de tempo são critérios da SPEC: não aumente nenhum. O controle do relógio (crates/warden-configs/tests/stopwatch/) descarta só a medida em que a própria máquina parou.

**Quando acontece.** A máquina da CI trava por 2 s durante um desses testes, e a execução inteira precisa ser repetida.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: warden-project/tests/watch.rs:15 (2 s, vários casos), warden-instance/tests/conformance_semantica.rs:969-972, warden-project/tests/packs.rs:660 (50 packs em 1 s) e warden-import/tests/import.rs:2131 (2 s, inclui descomprimir 64 MiB em build de teste). A CI está verde: é risco, não falha recorrente.

**Plano de conserto.** Os limites são critério (CA-T05-01, CA-T22-01): não aumentar. Levar o Control/measure de warden-configs/tests/stopwatch (descarta a medida quando a própria máquina parou e repete) para um apoio de teste comum e usá-lo nos quatro lugares. No zip bomb, trocar o relógio pela prova de que nada foi extraído (pasta staging vazia), que é o que o teste quer dizer.

**Teste que deve falhar antes do conserto.** Congelar o processo por 3 s durante a medida (como os testes do Control já fazem): hoje reprova, depois repete e passa. Um atraso real no código continua reprovando.

**Risco do conserto.** Um controle frouxo esconderia lentidão real: manter a regra de reprovar quando a máquina estava livre.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-126 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1005); s4-152 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2132)

### pb-175: Três testes renomeiam pastas sem nova tentativa e podem falhar no Windows

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `crates/warden-project/tests/packs.rs:359, 400 e 666`

**Resumo.** Três testes podem falhar no Windows por causa do antivírus.

**O defeito.** Três testes renomeiam pastas sem nova tentativa e podem falhar no Windows. Onde: crates/warden-project/tests/packs.rs:359, 400 e 666. Avisos do pacote: Os limites de tempo são critérios da SPEC: não aumente nenhum. O controle do relógio (crates/warden-configs/tests/stopwatch/) descarta só a medida em que a própria máquina parou.

**Quando acontece.** O antivírus segura a pasta por um instante e o teste reprova sem defeito.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: três fs::rename diretos.

**Plano de conserto.** Trocar por warden_core::rename_with_retry.

**Teste que deve falhar antes do conserto.** Não há teste novo; a prova é a busca por fs::rename no arquivo e a CI do Windows.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-34 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:366,370 (acab-pequenos-da-revisao-final))

### pb-176: Testes de espera da exportação acusam "não saiu da fila da trava" quando só falta o binário do packwiz

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/src-tauri/src/commands/prism.rs:242-277`

**Resumo.** Um teste acusa a causa errada quando falta um arquivo da ferramenta packwiz.

**O defeito.** Testes de espera da exportação acusam "não saiu da fila da trava" quando só falta o binário do packwiz. Onde: apps/desktop/src-tauri/src/commands/prism.rs:242-277. Avisos do pacote: Os limites de tempo são critérios da SPEC: não aumente nenhum. O controle do relógio (crates/warden-configs/tests/stopwatch/) descarta só a medida em que a própria máquina parou.

**Quando acontece.** Num worktree novo, sem cargo xtask setup, os testes esperam 10 s e falham com a causa errada; quem conserta procura um defeito na trava. A CI não é afetada.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: run_after_waiting não confere o sidecar; é usado em prism.rs, export_formats.rs e server_pack.rs (6 testes). Por leitura: nada executado.

**Plano de conserto.** No começo de run_after_waiting, chamar o auxiliar packwiz(&amp;state) de lock_rule_tests/support.rs, que falha na hora e diz que o binário falta.

**Teste que deve falhar antes do conserto.** Rodar um dos testes sem o binário em binaries/: hoje a mensagem é a da fila, depois de 10 s; depois, a do binário, na hora.

**Risco do conserto.** Mínimo; só código de teste.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s3-59 (pendentes/sobras-2612.md:1306-1307)

### pb-177: rc3-8: molde de teste da trava duplicado

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/src-tauri/src/lock_rule_tests/templates.rs:86 e :127`

**Resumo.** Um molde de teste está escrito duas vezes.

**O defeito.** rc3-8: molde de teste da trava duplicado. Onde: apps/desktop/src-tauri/src/lock_rule_tests/templates.rs:86 e :127. Avisos do pacote: Os limites de tempo são critérios da SPEC: não aumente nenhum. O controle do relógio (crates/warden-configs/tests/stopwatch/) descarta só a medida em que a própria máquina parou.

**Quando acontece.** Não há efeito para a pessoa; dois moldes iguais podem divergir.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. Só código de teste. | Outra fonte (registro-48): Lido: waits_without_lock só difere de waits_unlocked (86) por não receber o portão; dois usos, em cases/server_pack.rs:289 e 315. | Outra fonte (soltos-7): Lido: as duas funções continuam, com o mesmo corpo; usos em cases/test_session.rs:177 e 238, cases/already_compliant.rs:632 (waits_unlocked) e cases/server_pack.rs:289 e 315 (waits_without_lock). Mesmo item: pb-177, pb-177.

**Plano de conserto.** Manter um molde e trocar os usos em cases/server_pack.rs, cases/test_session.rs e cases/already_compliant.rs.

**Teste que deve falhar antes do conserto.** Não se aplica (só organização): os casos existentes devem continuar passando.

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-9 (&lt;registros da revisão&gt;/para-depois.md:20); registro-48 (docs/revisoes/2026-12-revisao-completa.md:248); soltos-7 (lista.py: rc3-8)
