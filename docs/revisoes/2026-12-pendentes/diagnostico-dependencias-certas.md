<!-- gerado por gera-pendentes.py -->

# A verificação para de acusar falta de mod que já está no pack

- **Pacote:** `diagnostico-dependencias-certas`
- **Gravidade mais alta:** média · **Achados:** 6 (gravidade: 3 médias, 3 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) (pendente), `diag-aviso-ignorado-que-vira-erro` (já entrou), [`diag-fabric-api-com-o-connector`](diag-fabric-api-com-o-connector.md) (pendente), [`diag-dependencia-num-cartao-so`](diag-dependencia-num-cartao-so.md) (pendente)
- **Vem antes de:** [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md), [`diagnostico-mod-em-zip`](diagnostico-mod-em-zip.md), [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md), [`rust-formatacao`](rust-formatacao.md), [`travou-causa-certa`](travou-causa-certa.md)

## O que o conserto pode alterar

- `crates/warden-diagnostics/src/pretest/rules.rs`: pb-12: Em pack Forge ou NeoForge, ignorar a relação da LOJA com a Fabric API quando as etiquetas do item incluem o loader do pack; quem decide é o jar, na…; pb-13: juntar só quando o item e o mod_id da correção são iguais, com a união que já existe; pb-14: 1) connector_key passa a levar cloth_config2 a cloth_config e player_animator a playeranimator; pré-teste e grafo já usam essa função. 2) Em…; pb-15: is_project passa a olhar também item.projects; no grafo, by_project também usa projects.; pb-16: ampliar a função do botão que o pa-22 deixou, com a lista fechada dos módulos da Fabric API
- `crates/warden-diagnostics/src/pretest/tests/connector.rs`: pb-12: teste: Em pretest/tests/connector.rs, item com [fabric, neoforge] em pack NeoForge e Fabric API obrigatória: hoje E_MISSING_DEP, deve não ter.; pb-14: teste: pretest/tests/connector.rs: mod Fabric que pede cloth-config2 &gt;=99 e um jar NeoForge com id cloth_config: nenhum E_MISSING_DEP nem…; pb-15: teste: pretest/tests/connector.rs: item sem api e com projects do Connector; hoje dá E_LOADER.
- `crates/warden-diagnostics/src/graph/mod.rs`: pb-14: 1) connector_key passa a levar cloth_config2 a cloth_config e player_animator a playeranimator; pré-teste e grafo já usam essa função. 2) Em…; pb-15: is_project passa a olhar também item.projects; no grafo, by_project também usa projects.
- `crates/warden-diagnostics/src/graph/tests.rs`: pb-14: teste: pretest/tests/connector.rs: mod Fabric que pede cloth-config2 &gt;=99 e um jar NeoForge com id cloth_config: nenhum E_MISSING_DEP nem…
- `apps/desktop/src-tauri/src/commands/diagnostics/mod.rs`: pb-17: Em dependency_names, guardar o nome também pelo slug do projeto.
- `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`: pb-17: teste: Em diagnostics/tests.rs, projeto com id P e slug forgified-fabric-api: a frase deve trazer o nome do projeto; hoje traz o slug.
- `crates/warden-diagnostics/src/pretest/tests/dependencias.rs`: casos novos, no fim

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Comece por pretest/rules.rs. Antes de escrever a lista de apelidos do Connector (Cloth Config, Player Animator), confirme-os no código do Sinytra Connector e cite o arquivo no comentário; se não der para confirmar, deixe esse achado de fora e relate. O teste relacao_da_loja_com_a_fabric_api_fora_do_connector_nao_muda (pretest/tests/connector.rs:427) fixa hoje o resultado errado e muda de propósito. A falta com dois identificadores diferentes NÃO é deste pacote: é do pa-21 (diag-dependencia-num-cartao-so, onda3), que entra antes e deixa o identificador da LOJA. Reaproveite a união dele (pb-13), a função do botão que o pa-22 deixou (pb-16) e o slug em dependency_names (pb-17). pb-17: FICA DE FORA: a falta vinda só do jar ou da CurseForge. modrinth_dependency_ids (report.rs, perto da linha 333) só pergunta os nomes de achados com evidência do Modrinth, e report.rs não é deste pacote. Nesses casos o apelido técnico pode continuar na frase. Não mexa em report.rs; diga essa sobra no relatório.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): rules.rs depois de diag-fabric-api-com-o-connector, diag-dependencia-num-cartao-so e antes de diagnostico-mod-em-zip, diagnostico-desligado-ou-sem-loja; diagnostics/mod.rs depois de curseforge-chave-e-cliente, diag-aviso-ignorado-que-vira-erro, diag-dependencia-num-cartao-so e antes de diagnostico-relatorio-por-modo; diagnostics/tests.rs depois de curseforge-chave-e-cliente, diag-aviso-ignorado-que-vira-erro, diag-fabric-api-com-o-connector, diag-dependencia-num-cartao-so e antes de diagnostico-mod-em-zip, diagnostico-desligado-ou-sem-loja, travou-causa-certa, diagnostico-relatorio-por-modo; dependencias.rs antes de diagnostico-desligado-ou-sem-loja.

## Achados

### pb-12: Arquivo marcado para Fabric e para o loader do pack ainda pede a Fabric API original e barra o teste

- **Gravidade:** média · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `crates/warden-diagnostics/src/pretest/rules.rs:291-312`

**Resumo.** Um arquivo que serve tanto para Fabric quanto para o loader do seu pack faz o Warden exigir a Fabric API e impedir o teste, sem necessidade.

**O defeito.** Arquivo marcado para Fabric e para o loader do pack ainda pede a Fabric API original e barra o teste. Onde: crates/warden-diagnostics/src/pretest/rules.rs:291-312. Avisos do pacote: Comece por pretest/rules.rs. Antes de escrever a lista de apelidos do Connector (Cloth Config, Player Animator), confirme-os no código do Sinytra Connector e cite o arquivo no comentário; se não der para confirmar, deixe esse achado de fora e relate. O teste relacao_da_loja_com_a_fabric_api_fora_do_connector_nao_muda (pretest/tests/connector.rs:427) fixa hoje o resultado errado e muda de propósito. A falta com dois identificadores diferentes NÃO é deste pacote: é do pa-21 (diag-dependencia-num-cartao-so, onda3), que entra antes e deixa o identificador da LOJA. Reaproveite a união dele (pb-13), a função do botão que o pa-22 deixou (pb-16) e o slug em dependency_names (pb-17).

**Quando acontece.** Pack NeoForge com um mod cujo arquivo serve a Fabric e NeoForge e marca a Fabric API como obrigatória na loja: o Warden acusa a falta e barra o Testar, embora no NeoForge o mod não a use.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li rules.rs:293: through_connector exige !api.loaders.contains(loader do pack); com as duas etiquetas, a relação com a Fabric API original vale e falta. | LEVANTAMENTO: Sim. through_connector exige que o arquivo não tenha o loader do pack. | Outra fonte (s5-24): Sim: through_connector exige que as etiquetas não tenham o loader do pack. O teste relacao_da_loja_com_a_fabric_api_fora_do_connector_nao_muda (pretest/tests/connector.rs:427) fixa hoje esse resultado.

**Plano de conserto.** Em pack Forge ou NeoForge, ignorar a relação da LOJA com a Fabric API quando as etiquetas do item incluem o loader do pack; quem decide é o jar, na passagem completa.

**Teste que deve falhar antes do conserto.** Em pretest/tests/connector.rs, item com [fabric, neoforge] em pack NeoForge e Fabric API obrigatória: hoje E_MISSING_DEP, deve não ter.

**Risco do conserto.** Baixo: se o jar pedir de verdade, a passagem completa acusa.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-16 (&lt;registros da revisão&gt;/para-depois.md:28); s5-24 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2239)

### pb-13: A mesma dependência pedida duas vezes com o mesmo identificador vira dois cartões iguais

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `crates/warden-diagnostics/src/pretest/rules.rs:810-841`

**Resumo.** A mesma dependência que falta pode aparecer em dois cartões iguais, quando dois mods do mesmo arquivo pedem a mesma coisa ou quando a loja e o arquivo pedem a Forgified Fabric API.

**O defeito.** A mesma dependência pedida duas vezes com o mesmo identificador vira dois cartões iguais. Onde: crates/warden-diagnostics/src/pretest/rules.rs:810-841. Avisos do pacote: Comece por pretest/rules.rs. Antes de escrever a lista de apelidos do Connector (Cloth Config, Player Animator), confirme-os no código do Sinytra Connector e cite o arquivo no comentário; se não der para confirmar, deixe esse achado de fora e relate. O teste relacao_da_loja_com_a_fabric_api_fora_do_connector_nao_muda (pretest/tests/connector.rs:427) fixa hoje o resultado errado e muda de propósito. A falta com dois identificadores diferentes NÃO é deste pacote: é do pa-21 (diag-dependencia-num-cartao-so, onda3), que entra antes e deixa o identificador da LOJA. Reaproveite a união dele (pb-13), a função do botão que o pa-22 deixou (pb-16) e o slug em dependency_names (pb-17).

**Quando acontece.** Com o Connector, a loja e o jar de um mod Fabric pedem a Forgified Fabric API; ou um jar com dois mods pede duas vezes a mesma dependência. Problemas mostra dois cartões com o mesmo id (a lista do React exige id único). A nota desconta uma vez só.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. A junção de repetidos deixa E_MISSING_DEP de fora. | Outra fonte (pdC-34): Lido: repeated_problem deixa E_MISSING_DEP de fora e separa W_SIDE pelo lado. Os casos: dois mods do mesmo jar pedem a mesma dependência; a Forgified pedida pela loja e pelo jar (as duas correções usam o mesmo slug); a loja e o jar discordam do lado. A nota conta uma vez (health.rs:597-600), mas a lista usa entry.id como chave do React (FindingsBlock.tsx:147), que tem de ser única. | Outra fonte (registro-27): Lido: repeated_problem deixa E_MISSING_DEP de fora, e no W_SIDE separa por lado sugerido; finding_id não inclui o lado. Os três casos do registro continuam: dois mods do mesmo jar pedindo a mesma dependência, loja e jar pedindo a Forgified, e os dois discordando do lado. | Outra fonte (s5-23): Sim, por leitura: a junção de repetidos deixa E_MISSING_DEP de fora. A tela usa o identificador como chave (FindingsBlock.tsx:147).

**Plano de conserto.** Só os casos em que o item e o mod_id da correção são IGUAIS: a Forgified pedida pela loja e pelo jar, e dois mods do mesmo jar pedindo a mesma dependência. Juntar somando as evidências, com a função de união (united) que já existe e que o pa-21 usa; o id fica o mesmo, e o Ignorar segue valendo na passagem rápida e na completa. A falta com identificadores diferentes (id do projeto na loja, id do mod no jar) é do pa-21 (pacote diag-dependencia-num-cartao-so, onda3), que entra ANTES: lá o identificador que fica é o da LOJA. Não crie uma segunda regra de união. Se o pa-21 já juntar algum destes casos, prove com o teste e não mexa.

**Teste que deve falhar antes do conserto.** Dois casos: (1) pack com o Connector, mod Fabric que pede a Fabric API na loja e no jar; (2) um jar com dois mods que pedem a mesma dependência ausente. Em cada um hoje saem 2 achados E_MISSING_DEP com o mesmo id; deve sair 1 com as duas evidências. ignorados_na_completa_nao_barram_a_rapida continua verde.

**Risco do conserto.** Médio na regra: não juntar faltas com ids diferentes (é do pa-21, que entra antes).

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-15 (&lt;registros da revisão&gt;/para-depois.md:28); pdC-34 (para-depois.md:260); registro-27 (docs/revisoes/2026-12-revisao-completa.md:218); s3-19 (pendentes/sobras-2612.md:1130); s5-23 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2238)

### pb-14: Com o Connector, mod Fabric que pede Cloth Config ou Player Animator é acusado de dependência que falta

- **Gravidade:** média · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `crates/warden-diagnostics/src/graph/mod.rs:74-80; crates/warden-diagnostics/src/pretest/rules.rs:985-1030`
- **Também em:** `crates/warden-diagnostics/src/pretest/rules.rs:985-1030`

**Resumo.** Em pack com o Sinytra Connector, mod Fabric que pede Cloth Config ou Player Animator é acusado de falta mesmo com esses mods no pack.

**O defeito.** Com o Connector, mod Fabric que pede Cloth Config ou Player Animator é acusado de dependência que falta. Onde: crates/warden-diagnostics/src/graph/mod.rs:74-80; crates/warden-diagnostics/src/pretest/rules.rs:985-1030. Avisos do pacote: Comece por pretest/rules.rs. Antes de escrever a lista de apelidos do Connector (Cloth Config, Player Animator), confirme-os no código do Sinytra Connector e cite o arquivo no comentário; se não der para confirmar, deixe esse achado de fora e relate. O teste relacao_da_loja_com_a_fabric_api_fora_do_connector_nao_muda (pretest/tests/connector.rs:427) fixa hoje o resultado errado e muda de propósito. A falta com dois identificadores diferentes NÃO é deste pacote: é do pa-21 (diag-dependencia-num-cartao-so, onda3), que entra antes e deixa o identificador da LOJA. Reaproveite a união dele (pb-13), a função do botão que o pa-22 deixou (pb-16) e o slug em dependency_names (pb-17).

**Quando acontece.** Pack NeoForge com o Connector, o Cloth Config nativo (id cloth_config) e um mod Fabric que pede cloth-config2: Problemas mostra dependência que falta, como erro, e o Testar é barrado por algo que funciona.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li connector_key (graph/mod.rs:74): só "fabric" é tratado. Que o Connector tem os outros apelidos NÃO foi conferido na origem: o plano manda confirmar antes. | LEVANTAMENTO: Lido: connector_key só trata "fabric". Que o Connector traz os apelidos cloth_config = cloth-config2 e playeranimator = player-animator é o que o agente do pacote registrou depois de ler o código do Connector; não reconferi na origem.

**Plano de conserto.** 1) connector_key passa a levar cloth_config2 a cloth_config e player_animator a playeranimator; pré-teste e grafo já usam essa função. 2) Em inspect_mod, para pedido que passa pelo Connector e usa um desses apelidos, não conferir faixa de versão nem recusa (breaks), porque o Connector as ignora nesses ids. 3) Antes de tudo, confirmar os apelidos no código do Connector e citar o arquivo no comentário.

**Teste que deve falhar antes do conserto.** pretest/tests/connector.rs: mod Fabric que pede cloth-config2 &gt;=99 e um jar NeoForge com id cloth_config: nenhum E_MISSING_DEP nem E_DEP_VERSION; hoje sai E_MISSING_DEP. Sem o Connector, o erro continua. Um caso igual no grafo.

**Risco do conserto.** Baixo: só vale para mod Fabric com o Connector no pack. A lista é curada e pode crescer.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s3-35 (pendentes/sobras-2612.md:1198-1199 e 1206)

### pb-15: Connector, Fabric API e grafo não reconhecem o mod quando ele vem da outra loja

- **Gravidade:** média · **Esforço:** M · **Categoria:** diagnostico
- **Onde:** `crates/warden-diagnostics/src/pretest/rules.rs:1197 (usos em 1170, 1216, 1235); crates/warden-diagnostics/src/graph/mod.rs:138-158`
- **Também em:** `crates/warden-diagnostics/src/graph/mod.rs:138-158`

**Resumo.** O Warden não reconhece o Sinytra Connector, a Fabric API e algumas dependências quando a loja do mod não respondeu e só há o vínculo com a outra loja.

**O defeito.** Connector, Fabric API e grafo não reconhecem o mod quando ele vem da outra loja. Onde: crates/warden-diagnostics/src/pretest/rules.rs:1197 (usos em 1170, 1216, 1235); crates/warden-diagnostics/src/graph/mod.rs:138-158. Avisos do pacote: Comece por pretest/rules.rs. Antes de escrever a lista de apelidos do Connector (Cloth Config, Player Animator), confirme-os no código do Sinytra Connector e cite o arquivo no comentário; se não der para confirmar, deixe esse achado de fora e relate. O teste relacao_da_loja_com_a_fabric_api_fora_do_connector_nao_muda (pretest/tests/connector.rs:427) fixa hoje o resultado errado e muda de propósito. A falta com dois identificadores diferentes NÃO é deste pacote: é do pa-21 (diag-dependencia-num-cartao-so, onda3), que entra antes e deixa o identificador da LOJA. Reaproveite a união dele (pb-13), a função do botão que o pa-22 deixou (pb-16) e o slug em dependency_names (pb-17).

**Quando acontece.** Pack com o Sinytra Connector vindo da CurseForge e a CurseForge sem resposta: o mod já ligado ao projeto do Modrinth não é reconhecido como Connector e os mods Fabric dão erro de loader.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li is_project (rules.rs:1197: só item.api) e from_pack_items (graph/mod.rs:138: by_project só com item.api); listed() já usa item.projects. | LEVANTAMENTO: Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** is_project passa a olhar também item.projects; no grafo, by_project também usa projects.

**Teste que deve falhar antes do conserto.** pretest/tests/connector.rs: item sem api e com projects do Connector; hoje dá E_LOADER.

**Risco do conserto.** A Fabric API original pode ser reconhecida em mais casos: conferir a gravidade nos testes de connector.rs.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-59 (&lt;registros da revisão&gt;/para-depois.md:181); s3-27 (pendentes/sobras-2612.md:1164)

### pb-16: "Adicionar dependência" procura um módulo da Fabric API que não existe na loja

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `crates/warden-diagnostics/src/pretest/rules.rs:995-1005; crates/warden-diagnostics/src/graph/mod.rs:74-80`
- **Também em:** `crates/warden-diagnostics/src/graph/mod.rs:74-80`

**Resumo.** O botão "Adicionar dependência" pode procurar uma peça interna da Fabric API que não existe como mod na loja.

**O defeito.** "Adicionar dependência" procura um módulo da Fabric API que não existe na loja. Onde: crates/warden-diagnostics/src/pretest/rules.rs:995-1005; crates/warden-diagnostics/src/graph/mod.rs:74-80. Avisos do pacote: Comece por pretest/rules.rs. Antes de escrever a lista de apelidos do Connector (Cloth Config, Player Animator), confirme-os no código do Sinytra Connector e cite o arquivo no comentário; se não der para confirmar, deixe esse achado de fora e relate. O teste relacao_da_loja_com_a_fabric_api_fora_do_connector_nao_muda (pretest/tests/connector.rs:427) fixa hoje o resultado errado e muda de propósito. A falta com dois identificadores diferentes NÃO é deste pacote: é do pa-21 (diag-dependencia-num-cartao-so, onda3), que entra antes e deixa o identificador da LOJA. Reaproveite a união dele (pb-13), a função do botão que o pa-22 deixou (pb-16) e o slug em dependency_names (pb-17).

**Quando acontece.** Pack NeoForge com o Connector e um mod Fabric que pede só fabric-api-base: o botão procura esse nome no Modrinth e provavelmente não acha nada.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: só fabric e fabric_api levam à Forgified.

**Plano de conserto.** Ampliar a função compartilhada que o pa-22 (pacote diag-fabric-api-com-o-connector, onda3) deixou para escolher a correção com o Connector, usada pelo pré-teste e pelo pós-travamento: ela passa a mandar também os módulos conhecidos da Fabric API para a Forgified. Não crie outra função. Lista fechada tirada dos ids embutidos na Fabric API. Não mudar connector_key, que o grafo usa.

**Teste que deve falhar antes do conserto.** Em rules, mod Fabric que depende de fabric-api-base com o Connector: a correção deve ser forgified-fabric-api. Sem o Connector, continua igual.

**Risco do conserto.** Mod de terceiros com nome parecido: por isso lista fechada, não prefixo. O pa-22 entra antes.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-18 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:104 (acab-connector-fabric-api-original))

### pb-17: Falta vinda da loja mostra forgified-fabric-api em vez do nome

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/commands/diagnostics/mod.rs:372-390; apps/desktop/src-tauri/src/commands/diagnostics/report.rs:333-355`
- **Também em:** `apps/desktop/src-tauri/src/commands/diagnostics/report.rs:333-355`

**Resumo.** Uma falta aparece com o apelido técnico do site ("forgified-fabric-api") em vez do nome do mod.

**O defeito.** Falta vinda da loja mostra forgified-fabric-api em vez do nome. Onde: apps/desktop/src-tauri/src/commands/diagnostics/mod.rs:372-390; apps/desktop/src-tauri/src/commands/diagnostics/report.rs:333-355. Avisos do pacote: Comece por pretest/rules.rs. Antes de escrever a lista de apelidos do Connector (Cloth Config, Player Animator), confirme-os no código do Sinytra Connector e cite o arquivo no comentário; se não der para confirmar, deixe esse achado de fora e relate. O teste relacao_da_loja_com_a_fabric_api_fora_do_connector_nao_muda (pretest/tests/connector.rs:427) fixa hoje o resultado errado e muda de propósito. A falta com dois identificadores diferentes NÃO é deste pacote: é do pa-21 (diag-dependencia-num-cartao-so, onda3), que entra antes e deixa o identificador da LOJA. Reaproveite a união dele (pb-13), a função do botão que o pa-22 deixou (pb-16) e o slug em dependency_names (pb-17).

**Quando acontece.** Pack com Connector sem a Forgified: a frase diz que falta "forgified-fabric-api".

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. O slug é consultado (modrinth_dependency_ids o deixa passar), mas a resposta é guardada só por project.id. | Outra fonte (registro-23): Lido: dependency_names guarda (project.id, title); a correção leva o slug forgified-fabric-api. Além disso, modrinth_dependency_ids (report.rs:333) só pergunta ids de achados com evidência do Modrinth: quando a falta vem do jar ou da CurseForge, o slug nem é consultado. | Outra fonte (s5-21): Sim: dependency_names guarda só (project.id, title), e a correção leva o slug. modrinth_dependency_ids (report.rs:333) só pergunta por achados com evidência do Modrinth.

**Plano de conserto.** Em dependency_names, guardar o nome também pelo slug do projeto. O pa-21 (onda3), que entra antes, já faz dependency_names devolver o slug: confira primeiro se a frase já sai certa e, nesse caso, deixe só o teste. FICA DE FORA: a falta vinda só do jar ou da CurseForge. modrinth_dependency_ids (report.rs, perto da linha 333) só pergunta os nomes de achados com evidência do Modrinth, e report.rs não é deste pacote. Nesses casos o apelido técnico pode continuar na frase.

**Teste que deve falhar antes do conserto.** Em diagnostics/tests.rs, projeto com id P e slug forgified-fabric-api: a frase deve trazer o nome do projeto; hoje traz o slug.

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-13 (&lt;registros da revisão&gt;/para-depois.md:26); registro-23 (docs/revisoes/2026-12-revisao-completa.md:214); s1-19 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:111 (acab-connector-fabric-api-original)); s5-21 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2232)
