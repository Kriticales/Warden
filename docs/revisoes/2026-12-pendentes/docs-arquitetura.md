<!-- gerado por gera-pendentes.py -->

# A descrição da arquitetura diz o que o código faz

- **Pacote:** `docs-arquitetura`
- **Gravidade mais alta:** baixa · **Achados:** 7 (gravidade: 7 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `app-abre-e-limpa-sobras` (já entrou), [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) (pendente), `app-scripts-servidor-local` (já entrou), `ia-ids-sem-nomes` (já entrou), `bisect-continuar-a-busca` (já entrou), [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md) (pendente), [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md) (pendente), [`teste-minecraft-fora-da-tabela`](teste-minecraft-fora-da-tabela.md) (pendente), [`processos-sem-chaves`](processos-sem-chaves.md) (pendente), `arquivos-copia-que-nao-voltou` (já entrou), `servidor-mundo-e-mods-manuais` (já entrou)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `docs/ARCHITECTURE.md`: pb-180: só o trecho deste assunto (ARCHITECTURE: a tabela de comandos cita dois comandos de configs que não…); pb-181: teste: Sem teste automático (documento): git grep "import_plan\|import_run" docs/ARCHITECTURE.md deve vir vazio.; pb-182: só o trecho deste assunto (ARCHITECTURE §3: dependências da warden-server (e da warden-export) erradas na…); pb-183: só o trecho deste assunto (A arquitetura cita a dependência futures, e a usada é futures-util); pb-184: só o trecho deste assunto (A arquitetura diz que a validação do servidor não volta ao pack, e ela volta); pb-185: só o trecho deste assunto (QUALITY §11 e a tabela de crates não citam o detector da trava); pb-186: só o trecho deste assunto (Documentos e um comentário dizem que as diferenças usam o @codemirror/merge…)
- `docs/QUALITY.md`: pb-185: só o trecho deste assunto (QUALITY §11 e a tabela de crates não citam o detector da trava)
- `docs/design/HANDOFF.md`: pb-186: só o trecho deste assunto (Documentos e um comentário dizem que as diferenças usam o @codemirror/merge…)
- `docs/decisions/0020-bibliotecas-frontend.md`: pb-186: só o trecho deste assunto (Documentos e um comentário dizem que as diferenças usam o @codemirror/merge…)
- `apps/desktop/src/components/common/DiffView.tsx`: pb-186: DiffView.tsx: tirar a frase do comentário.
- `design/system/tokens.json`: só a descrição de content-wide (linha 195)

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Perto do fim: outros pacotes mexem em trechos da ARCHITECTURE.md; parta do tronco mais novo. Só documento e um comentário. Não reescreva decisão de ADR: acrescente nota datada. Rode cargo xtask check-docs. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): design/system/tokens.json:195: a descrição de content-wide cita Meus packs e Adicionar, que hoje ocupam a largura toda (HANDOFF, D38). Só a descrição: tokens.css e tailwind-theme.css não podem mudar.

## Achados

### pb-180: ARCHITECTURE: a tabela de comandos cita dois comandos de configs que não existem e omite oito

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/ARCHITECTURE.md:177`

**Resumo.** A tabela de comandos da arquitetura cita comandos que não existem e omite outros.

**O defeito.** ARCHITECTURE: a tabela de comandos cita dois comandos de configs que não existem e omite oito. Onde: docs/ARCHITECTURE.md:177. Avisos do pacote: Perto do fim: outros pacotes mexem em trechos da ARCHITECTURE.md; parta do tronco mais novo. Só documento e um comentário. Não reescreva decisão de ADR: acrescente nota datada. Rode cargo xtask check-docs. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): design/system/tokens.json:195: a descrição de content-wide cita Meus packs e Adicionar, que hoje ocupam a largura toda (HANDOFF, D38). Só a descrição: tokens.css e tailwind-theme.css não podem mudar.

**Quando acontece.** Só documentação: quem consulta o contrato procura comandos que não existem.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Comparei por script os nomes da tabela do §4.1 com lib/ipc/bindings.ts. Na linha configs, config_structured_read e config_structured_apply não existem (são config_form e config_form_apply); faltam config_compare, config_bring, config_revert, config_mark_personal, config_unmark_personal, config_keep_personal_out, config_preserve e config_copy_to_defaultconfigs. A mesma conta achou nomes inexistentes nas linhas inventory, search/add, capture, xray, profiles, server, discover, import (item pb-181), scripts, versioning e github.

**Plano de conserto.** Corrigir a linha configs com os nomes reais. Aproveitar para corrigir os nomes inexistentes das outras linhas fora das marcadas (1.2), a partir de lib/ipc/bindings.ts: capture_changes, xray_overlaps, test_profiles_list, test_profile_save, server_start, server_command, server_stop, eula_status, eula_accept, eula_revoke, initial_mods_plan, scripts_snippets, scripts_errors, versions_status, version_suggest, version_mark_final, version_unmark_final, history_list, history_diff, history_restore, safety_point_restore, publish_prism_instance, item_set_pin, item_change_version_plan, pack_change_loader_version_plan, project_changelog, add_from_link_plan, add_local_files_plan. Antes de trocar, conferir se o nome não é citado como algo planejado.

**Teste que deve falhar antes do conserto.** Conferência por script: todo comando citado na tabela, fora das linhas (1.2), existe em bindings.ts. Hoje falha.

**Risco do conserto.** Nenhum no app. Vários pacotes pendentes têm docs/ARCHITECTURE.md na posse: fazer junto dos outros consertos de documento.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-5 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2722)

### pb-181: A arquitetura cita comandos de importação que não existem

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/ARCHITECTURE.md:192`

**Resumo.** A arquitetura cita comandos de importação que não existem.

**O defeito.** A arquitetura cita comandos de importação que não existem. Onde: docs/ARCHITECTURE.md:192. Avisos do pacote: Perto do fim: outros pacotes mexem em trechos da ARCHITECTURE.md; parta do tronco mais novo. Só documento e um comentário. Não reescreva decisão de ADR: acrescente nota datada. Rode cargo xtask check-docs. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): design/system/tokens.json:195: a descrição de content-wide cita Meus packs e Adicionar, que hoje ocupam a largura toda (HANDOFF, D38). Só a descrição: tokens.css e tailwind-theme.css não podem mudar.

**Quando acontece.** Quem lê a §4.1 procura import_plan e import_run, que não existem.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18). | Outra fonte (registro-44): Lido: commands/import.rs tem import_detect, import_choose_file, import_analyze, import_apply, import_discard, import_review e import_review_done.

**Plano de conserto.** Trocar pelos comandos reais: import_detect, import_choose_file, import_analyze, import_apply, import_discard, import_review e import_review_done. Fazer depois de app-abre-e-limpa-sobras, que também edita o arquivo.

**Teste que deve falhar antes do conserto.** Sem teste automático (documento): git grep "import_plan\|import_run" docs/ARCHITECTURE.md deve vir vazio.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-6 (&lt;registros da revisão&gt;/para-depois.md:122); registro-44 (docs/revisoes/2026-12-revisao-completa.md:242); s3-102 (pendentes/sobras-2612.md:1482)

### pb-182: ARCHITECTURE §3: dependências da warden-server (e da warden-export) erradas na tabela

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/ARCHITECTURE.md:130 e 137`

**Resumo.** A tabela de partes do programa mostra ligações erradas entre elas.

**O defeito.** ARCHITECTURE §3: dependências da warden-server (e da warden-export) erradas na tabela. Onde: docs/ARCHITECTURE.md:130 e 137. Avisos do pacote: Perto do fim: outros pacotes mexem em trechos da ARCHITECTURE.md; parta do tronco mais novo. Só documento e um comentário. Não reescreva decisão de ADR: acrescente nota datada. Rode cargo xtask check-docs. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): design/system/tokens.json:195: a descrição de content-wide cita Meus packs e Adicionar, que hoje ocupam a largura toda (HANDOFF, D38). Só a descrição: tokens.css e tailwind-theme.css não podem mudar.

**Quando acontece.** Documento que afirma o que o código não faz.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. A linha 130 diz "core, http, java, catalog, instance"; o Cargo.toml tem core, http, java, catalog, launcher e packwiz. A linha 137 (warden-export) lista 4 e o Cargo.toml tem 9 (faltam curseforge, http, instance, modrinth e versioning).

**Plano de conserto.** Corrigir as duas linhas e passar as outras da tabela pelos Cargo.toml.

**Teste que deve falhar antes do conserto.** Não há teste: é documento. Conferir com um script que compare a tabela com os Cargo.toml.

**Risco do conserto.** Nenhum; ARCHITECTURE.md é mexido por vários pacotes (conflito de texto).

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-57 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2366)

### pb-183: A arquitetura cita a dependência futures, e a usada é futures-util

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/ARCHITECTURE.md:1188`

**Resumo.** A arquitetura cita uma biblioteca com o nome errado.

**O defeito.** A arquitetura cita a dependência futures, e a usada é futures-util. Onde: docs/ARCHITECTURE.md:1188. Avisos do pacote: Perto do fim: outros pacotes mexem em trechos da ARCHITECTURE.md; parta do tronco mais novo. Só documento e um comentário. Não reescreva decisão de ADR: acrescente nota datada. Rode cargo xtask check-docs. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): design/system/tokens.json:195: a descrição de content-wide cita Meus packs e Adicionar, que hoje ocupam a largura toda (HANDOFF, D38). Só a descrição: tokens.css e tailwind-theme.css não podem mudar.

**Quando acontece.** Quem confere licenças ou dependências procura a errada.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Trocar o nome na linha.

**Teste que deve falhar antes do conserto.** Só documento.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-126 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2054-2055)

### pb-184: A arquitetura diz que a validação do servidor não volta ao pack, e ela volta

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/ARCHITECTURE.md:989,1110; apps/desktop/src-tauri/src/commands/server_pack.rs`
- **Também em:** `apps/desktop/src-tauri/src/commands/server_pack.rs`

**Resumo.** A arquitetura diz que a verificação do servidor não volta a ler o pack, e ela volta.

**O defeito.** A arquitetura diz que a validação do servidor não volta ao pack, e ela volta. Onde: docs/ARCHITECTURE.md:989,1110; apps/desktop/src-tauri/src/commands/server_pack.rs. Avisos do pacote: Perto do fim: outros pacotes mexem em trechos da ARCHITECTURE.md; parta do tronco mais novo. Só documento e um comentário. Não reescreva decisão de ADR: acrescente nota datada. Rode cargo xtask check-docs. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): design/system/tokens.json:195: a descrição de content-wide cita Meus packs e Adicionar, que hoje ocupam a largura toda (HANDOFF, D38). Só a descrição: tokens.css e tailwind-theme.css não podem mudar.

**Quando acontece.** Quando o servidor cai na validação, o diagnóstico lê o lado dos mods no pack atual. Quem confiar no documento pode soltar ou apagar a pasta cedo demais.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Ressalvar nas duas frases: só o diagnóstico de um travamento lê o pack atual (ADR-0078, item 6, nº 14).

**Teste que deve falhar antes do conserto.** Só documento; conferir a frase contra check_inside.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-70 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1877-1878)

### pb-185: QUALITY §11 e a tabela de crates não citam o detector da trava

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/QUALITY.md:330; docs/ARCHITECTURE.md:113`
- **Também em:** `docs/ARCHITECTURE.md:113`

**Resumo.** Dois documentos não citam a ferramenta que vigia a trava do pack.

**O defeito.** QUALITY §11 e a tabela de crates não citam o detector da trava. Onde: docs/QUALITY.md:330; docs/ARCHITECTURE.md:113. Avisos do pacote: Perto do fim: outros pacotes mexem em trechos da ARCHITECTURE.md; parta do tronco mais novo. Só documento e um comentário. Não reescreva decisão de ADR: acrescente nota datada. Rode cargo xtask check-docs. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): design/system/tokens.json:195: a descrição de content-wide cita Meus packs e Adicionar, que hoje ocupam a largura toda (HANDOFF, D38). Só a descrição: tokens.css e tailwind-theme.css não podem mudar.

**Quando acontece.** Documento que afirma o que o código não faz: quem revisar pela QUALITY vai tratar o detector como violação.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: a QUALITY proíbe estado global fora da warden-app sem exceção, e warden_core::lock_watch tem estado global (exceção aprovada na ADR-0078). A linha da warden-core não cita o módulo; só a ARCHITECTURE.md:1098 cita.

**Plano de conserto.** Na QUALITY §11: "(exceção: o detector de trava da ADR-0078, warden_core::lock_watch)". Na linha 113 da ARCHITECTURE, citar o detector.

**Teste que deve falhar antes do conserto.** Não há: é documento.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-97 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2558)

### pb-186: Documentos e um comentário dizem que as diferenças usam o @codemirror/merge, que não existe no projeto

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/ARCHITECTURE.md:1170 e 1222; docs/design/HANDOFF.md:101; docs/decisions/0020-bibliotecas-frontend.md:18; apps/desktop/src/components/common/DiffView.tsx:4`
- **Também em:** `docs/design/HANDOFF.md:101`, `docs/decisions/0020-bibliotecas-frontend.md:18`, `apps/desktop/src/components/common/DiffView.tsx:4`

**Resumo.** Documentos dizem que o Warden usa uma biblioteca de comparação que não existe nele.

**O defeito.** Documentos e um comentário dizem que as diferenças usam o @codemirror/merge, que não existe no projeto. Onde: docs/ARCHITECTURE.md:1170 e 1222; docs/design/HANDOFF.md:101; docs/decisions/0020-bibliotecas-frontend.md:18; apps/desktop/src/components/common/DiffView.tsx:4. Avisos do pacote: Perto do fim: outros pacotes mexem em trechos da ARCHITECTURE.md; parta do tronco mais novo. Só documento e um comentário. Não reescreva decisão de ADR: acrescente nota datada. Rode cargo xtask check-docs. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): design/system/tokens.json:195: a descrição de content-wide cita Meus packs e Adicionar, que hoje ocupam a largura toda (HANDOFF, D38). Só a descrição: tokens.css e tailwind-theme.css não podem mudar.

**Quando acontece.** Só documentação e um comentário que afirmam o que o código não faz.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Procurei em todo o repositório: as cinco citações continuam, e o package.json não tem o pacote. A diferença é própria (lib/diff.ts e DiffView).

**Plano de conserto.** ARCHITECTURE (duas linhas) e HANDOFF: dizer que a diferença é o DiffView sobre lib/diff.ts. ADR-0020: não reescrever a decisão; acrescentar uma nota datada de que o @codemirror/merge não foi adotado. DiffView.tsx: tirar a frase do comentário.

**Teste que deve falhar antes do conserto.** Busca por @codemirror/merge fora de docs/research: só a nota da ADR pode restar.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-14 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2767,2771)
