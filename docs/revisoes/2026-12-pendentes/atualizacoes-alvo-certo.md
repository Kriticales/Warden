<!-- gerado por gera-pendentes.py -->

# Trocar o Minecraft ou o loader do pack descarta as atualizações da versão antiga

- **Pacote:** `atualizacoes-alvo-certo`
- **Gravidade mais alta:** média · **Achados:** 5 (gravidade: 1 média, 4 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `mods-imagem-no-grafo-e-nas-atualizacoes` (já entrou), [`mods-imagem-da-curseforge-na-lista`](mods-imagem-da-curseforge-na-lista.md) (pendente), `configs-pessoal-so-no-que-da-para-desfazer` (já entrou)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/updates.rs`: pb-50: Em updates.rs: updates_report e o ramo "não venceu" de check_at passam a ler PackTarget (só disco, fora da thread da janela) e chamar…; pb-52: teste: updates.rs, falha_de_rede_e_resposta_de_cada_estado: KeyInvalid passa a (false, false).; pb-53: ReviewDialog.tsx: paused inclui apply.isError, para manter na tela o que já foi lido. updates.rs, report_for: usar PACK_CHANGED_EXTERNALLY ("O pack…
- `crates/warden-project/src/updates.rs`: pb-50: Em updates.rs: updates_report e o ramo "não venceu" de check_at passam a ler PackTarget (só disco, fora da thread da janela) e chamar…; pb-51: teste: Ao lado de modrinth_versao_aceita_pelo_pack_... em updates.rs: o cenário acima; hoje dá Em dia, depois oferece a mais nova.
- `apps/desktop/src/features/updates/Updates.test.tsx`: pb-50: teste: updates.rs: relatório feito para 1.20.1, pack.toml passa a 1.21.1; updates_report deve devolver None e updates_plan recusar. Hoje os dois…; pb-53: teste: Updates.test.tsx: updatesApply falha; contar as chamadas de updatesPlan (hoje 2, depois 1) e exigir um só painel de erro.; pb-54: teste: Updates.test.tsx: relatório com checkedAt de ontem; hoje a dica só tem a hora, depois diz ontem.
- `apps/desktop/src/features/updates/ReviewDialog.tsx`: pb-53: ReviewDialog.tsx: paused inclui apply.isError, para manter na tela o que já foi lido. updates.rs, report_for: usar PACK_CHANGED_EXTERNALLY ("O pack…
- `apps/desktop/src/features/updates/CheckButton.tsx`: pb-54: Usar dayRelation: hoje, só a hora; ontem, "ontem, 14:01"; outro dia, data e hora. Seguir o molde de tarefas.quando (tarefas.ts) e pôr as frases em…
- `apps/desktop/src/i18n/pt-BR/atualizacoes.ts`: pb-54: Seguir o molde de tarefas.quando (tarefas.ts) e pôr as frases em i18n/pt-BR/atualizacoes.ts.
- `apps/desktop/src-tauri/src/lock_rule_tests/rules/no_network.rs`: a linha de updates_report (perto da 920), se ele passar a pegar a trava de leitura

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

O relatório continua só na memória. updates_report passa a ler o pack.toml: use a trava de LEITURA como as outras leituras curtas, sem rede, fora da thread da janela. Se a assinatura do comando mudar, regenere o bindings.ts e confira a tabela de lock_rule_tests/rules. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/updates.rs:220: o comentário de updates_check não conta a espera de 5 minutos.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): Updates.test.tsx depois de mods-imagem-no-grafo-e-nas-atualizacoes; ReviewDialog.tsx depois de mods-imagem-no-grafo-e-nas-atualizacoes; no_network.rs depois de mods-imagem-da-curseforge-na-lista, configs-pessoal-so-no-que-da-para-desfazer.

## Achados

### pb-50: Depois de trocar o Minecraft ou o loader, a lista e a revisão continuam oferecendo atualizações da versão antiga

- **Gravidade:** média · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src-tauri/src/commands/updates.rs:217`

**Resumo.** Depois de trocar a versão do Minecraft ou o loader, a lista continua oferecendo atualizações que servem só para a versão antiga.

**O defeito.** Depois de trocar o Minecraft ou o loader, a lista e a revisão continuam oferecendo atualizações da versão antiga. Onde: apps/desktop/src-tauri/src/commands/updates.rs:217. Avisos do pacote: O relatório continua só na memória. updates_report passa a ler o pack.toml: use a trava de LEITURA como as outras leituras curtas, sem rede, fora da thread da janela. Se a assinatura do comando mudar, regenere o bindings.ts e confira a tabela de lock_rule_tests/rules. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/updates.rs:220: o comentário de updates_check não conta a espera de 5 minutos.

**Quando acontece.** A pessoa troca o pack de 1.20.1 para 1.21.1. Um mod que ficou sem versão nova continua marcado "Atualização disponível" para a 1.20.1 até a próxima verificação (horas). Ela abre a revisão, vê versões erradas, confirma e recebe uma recusa.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li updates_report (updates.rs:211) e check_at (:245): devolvem o relatório guardado sem olhar o alvo do pack. | LEVANTAMENTO: Vale: updates_report devolve o relatório guardado sem olhar o alvo (updates.rs:217); read_plan (warden-project/updates.rs:996) não compara o alvo, e a verificação automática só olha o tempo (updates.rs:251). Só o Aplicar recusa. Nada fora de updates.rs descarta o relatório. Por leitura.

**Plano de conserto.** Em updates.rs: updates_report e o ramo "não venceu" de check_at passam a ler PackTarget (só disco, fora da thread da janela) e chamar discard_outdated antes de responder; sem relatório, a verificação automática consulta. plan_impl e changelog_impl comparam o alvo guardado (report_for já o devolve) e recusam com PACK_CHANGED_EXTERNALLY. Usa a trava de leitura como hoje, por pouco tempo e sem rede.

**Teste que deve falhar antes do conserto.** updates.rs: relatório feito para 1.20.1, pack.toml passa a 1.21.1; updates_report deve devolver None e updates_plan recusar. Hoje os dois respondem com o antigo.

**Risco do conserto.** updates_report vira async com leitura de disco: regenerar bindings só se a assinatura mudar; pôr a linha na tabela da regra da trava, se passar a pegar a trava.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-54 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:753)

### pb-51: Mod aparece "Em dia" quando há versão mais nova para outra versão do Minecraft que o pack aceita

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** mods
- **Onde:** `crates/warden-project/src/updates.rs:522-586,699`

**Resumo.** Um mod pode aparecer "Em dia" embora exista versão mais nova para outra versão do Minecraft que o pack também aceita.

**O defeito.** Mod aparece "Em dia" quando há versão mais nova para outra versão do Minecraft que o pack aceita. Onde: crates/warden-project/src/updates.rs:522-586,699. Avisos do pacote: O relatório continua só na memória. updates_report passa a ler o pack.toml: use a trava de LEITURA como as outras leituras curtas, sem rede, fora da thread da janela. Se a assinatura do comando mudar, regenere o bindings.ts e confira a tabela de lock_rule_tests/rules. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/updates.rs:220: o comentário de updates_check não conta a espera de 5 minutos.

**Quando acontece.** Pack 1.20.1 que também aceita 1.20. O mod instalado foi feito para 1.20, existe um mais novo para 1.20, e para 1.20.1 só há versões mais antigas. A busca para no primeiro filtro com resultado e mostra Em dia.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Se a melhor versão da principal não for mais nova que a instalada, continuar pelas outras versões aceitas, na ordem do pack, em Modrinth e CurseForge. A ordem dos loaders da ADR-0061 não muda.

**Teste que deve falhar antes do conserto.** Ao lado de modrinth_versao_aceita_pelo_pack_... em updates.rs: o cenário acima; hoje dá Em dia, depois oferece a mais nova.

**Risco do conserto.** Pode oferecer versão da secundária em mais casos; nunca uma mais antiga que a instalada.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-16 (&lt;registros da revisão&gt;/para-depois.md:137); s4-104 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1988)

### pb-52: Chave da CurseForge recusada faz sumir as atualizações do Modrinth quando o Modrinth está fora do ar

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src-tauri/src/commands/updates.rs:198`

**Resumo.** Se a chave da CurseForge é recusada e o Modrinth está fora do ar, as atualizações que já tinham sido achadas somem da lista.

**O defeito.** Chave da CurseForge recusada faz sumir as atualizações do Modrinth quando o Modrinth está fora do ar. Onde: apps/desktop/src-tauri/src/commands/updates.rs:198. Avisos do pacote: O relatório continua só na memória. updates_report passa a ler o pack.toml: use a trava de LEITURA como as outras leituras curtas, sem rede, fora da thread da janela. Se a assinatura do comando mudar, regenere o bindings.ts e confira a tabela de lock_rule_tests/rules. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/updates.rs:220: o comentário de updates_check não conta a espera de 5 minutos.

**Quando acontece.** Pack com 100 mods do Modrinth e 1 da CurseForge com chave recusada. Na verificação automática o Modrinth responde 503: o relatório bom é trocado por um em que nada foi verificado, e as atualizações somem da lista por 5 minutos ou mais.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: updates.rs:198 conta UpdateReason::KeyInvalid como resposta.

**Plano de conserto.** Tirar KeyInvalid de has_answers e acertar o comentário dela. Aproveitar para completar o comentário de updates_check (s2-48).

**Teste que deve falhar antes do conserto.** updates.rs, falha_de_rede_e_resposta_de_cada_estado: KeyInvalid passa a (false, false). Mais um caso: relatório com respostas, nova verificação automática só com Service e KeyInvalid; o anterior fica.

**Risco do conserto.** Baixo: a chave recusada continua aparecendo quando alguma fonte responde ou na verificação manual.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-47 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:732)

### pb-53: Depois de uma atualização recusada, a revisão mostra um segundo erro sem sentido e um "Tentar de novo" que não resolve

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src/features/updates/ReviewDialog.tsx:94`

**Resumo.** Depois de uma atualização recusada, a tela mostra um segundo erro sem sentido e um "Tentar de novo" que não resolve.

**O defeito.** Depois de uma atualização recusada, a revisão mostra um segundo erro sem sentido e um "Tentar de novo" que não resolve. Onde: apps/desktop/src/features/updates/ReviewDialog.tsx:94. Avisos do pacote: O relatório continua só na memória. updates_report passa a ler o pack.toml: use a trava de LEITURA como as outras leituras curtas, sem rede, fora da thread da janela. Se a assinatura do comando mudar, regenere o bindings.ts e confira a tabela de lock_rule_tests/rules. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/updates.rs:220: o comentário de updates_check não conta a espera de 5 minutos.

**Quando acontece.** O Minecraft do pack muda por fora com a revisão aberta e a pessoa clica em Atualizar. Aparece a recusa certa e, junto, uma frase sobre dados informados, com um botão que falha sempre.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale, por leitura (não vi rodando): em ReviewDialog.tsx:94 paused é só isPending ou isSuccess; com erro a revisão volta a pedir updates_plan, o relatório já foi descartado (updates.rs:432) e report_for devolve INVALID_INPUT, "Confira os dados informados para o pack.".

**Plano de conserto.** ReviewDialog.tsx: paused inclui apply.isError, para manter na tela o que já foi lido. updates.rs, report_for: usar PACK_CHANGED_EXTERNALLY ("O pack mudou fora do Warden. Atualize e tente de novo.") ou uma frase nova "Verifique as atualizações de novo", em vez de INVALID_INPUT.

**Teste que deve falhar antes do conserto.** Updates.test.tsx: updatesApply falha; contar as chamadas de updatesPlan (hoje 2, depois 1) e exigir um só painel de erro.

**Risco do conserto.** Baixo: depois do erro, repetir usa o plano já lido, e o backend confere de novo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-51 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:747,756)

### pb-54: "Última verificação: 14:01" não diz que foi ontem

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src/features/updates/CheckButton.tsx:20`

**Resumo.** "Última verificação: 14:01" não diz que foi ontem.

**O defeito.** "Última verificação: 14:01" não diz que foi ontem. Onde: apps/desktop/src/features/updates/CheckButton.tsx:20. Avisos do pacote: O relatório continua só na memória. updates_report passa a ler o pack.toml: use a trava de LEITURA como as outras leituras curtas, sem rede, fora da thread da janela. Se a assinatura do comando mudar, regenere o bindings.ts e confira a tabela de lock_rule_tests/rules. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/updates.rs:220: o comentário de updates_check não conta a espera de 5 minutos.

**Quando acontece.** O Warden fica aberto de um dia para o outro sem internet. A dica mostra "Última verificação: 14:01", e a pessoa acha que é de hoje.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: CheckButton.tsx:20 usa formatTime (só a hora). lib/format.ts:57 já tem dayRelation.

**Plano de conserto.** Usar dayRelation: hoje, só a hora; ontem, "ontem, 14:01"; outro dia, data e hora. Seguir o molde de tarefas.quando (tarefas.ts) e pôr as frases em i18n/pt-BR/atualizacoes.ts.

**Teste que deve falhar antes do conserto.** Updates.test.tsx: relatório com checkedAt de ontem; hoje a dica só tem a hora, depois diz ontem.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-49 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:736)
