<!-- gerado por gera-pendentes.py -->

# O Sensor Sculk consegue atualizar mod muito desatualizado da CurseForge, e a prévia reconhece mod vindo da outra loja

- **Pacote:** `trocar-versao-e-previa`
- **Gravidade mais alta:** média · **Achados:** 2 (gravidade: 1 média, 1 baixa)
- **Trabalho de conferir o conserto:** grande
- **Muda contrato** (comando, tipo do IPC ou formato em disco): sim. Regenerar o `bindings.ts`.
- **Depende de:** `ia-ids-sem-nomes` (já entrou), [`ia-conversa-ocupada`](ia-conversa-ocupada.md) (pendente), [`remover-e-lixeira`](remover-e-lixeira.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-project/src/change_version.rs`: pb-83: teste: E, em warden-project/tests/change_version.rs, current_found verdadeiro nesse caso e falso quando a fonte não conhece a instalada.
- `crates/warden-project/tests/change_version.rs`: pb-83: teste: E, em warden-project/tests/change_version.rs, current_found verdadeiro nesse caso e falso quando a fonte não conhece a instalada.
- `apps/desktop/src-tauri/src/ai_tools/proposals.rs`: pb-83: 1) ChangeVersionOptions ganha current_found: bool, preenchido com installed_ref.is_some(). 2) newest_allowed usa esse campo no lugar da dedução. 3)…
- `apps/desktop/src-tauri/src/ai_tools/proposals/tests.rs`: pb-83: teste: ai_tools/proposals/tests.rs: instalada compatível, achada só pelo ID e fora da lista: Atualizar propõe a mais nova; hoje dá erro.
- `apps/desktop/src/lib/ipc/bindings.ts`: pb-83: 4) Regenerar bindings.ts e completar as fixtures da interface.
- `crates/warden-project/src/deps.rs`: pb-84: Tornar find_equivalents pública na warden-project e chamá-la em dependencies_impl depois de soltar a trava de leitura, antes de version_dependencies.…
- `crates/warden-project/src/lib.rs`: pb-84: Tornar find_equivalents pública na warden-project e chamá-la em dependencies_impl depois de soltar a trava de leitura, antes de version_dependencies.…
- `apps/desktop/src-tauri/src/commands/discover.rs`: pb-84: Tornar find_equivalents pública na warden-project e chamá-la em dependencies_impl depois de soltar a trava de leitura, antes de version_dependencies.…
- `apps/desktop/src/features/pack-editor/change-version/ChangeVersion.test.tsx`: dados simulados com o campo novo
- `apps/desktop/src/features/diagnostics/Diagnostics.test.tsx`: dados simulados com o campo novo
- `apps/desktop/src-tauri/src/lock_rule_tests/cases/list_and_details.rs`: caso da prévia, se a tabela pedir
- `apps/desktop/src-tauri/src/commands/versions_change.rs`: só o comentário e a versão do teste (linhas 764 e 784)

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

MUDA CONTRATO (um campo a mais em ChangeVersionOptions): regenere o bindings.ts e complete os dados simulados da interface. A consulta nova à rede vem DEPOIS de soltar a trava de leitura (ADR-0078); a trava não muda. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): commands/versions_change.rs:764 e 784: o comentário e o teste citam o Forge 47.2.15. O levantamento diz que ela não foi publicada: confirme na lista de versões do Forge (maven-metadata) e, se for assim, use 47.2.14; se não der para confirmar, deixe como está.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): proposals.rs depois de ia-ids-sem-nomes, ia-conversa-ocupada; proposals/tests.rs depois de ia-ids-sem-nomes; src/lib.rs depois de remover-e-lixeira.

## Achados

### pb-83: O Sculk recusa atualizar um mod da CurseForge muito desatualizado, dizendo que não achou a versão instalada

- **Gravidade:** média · **Esforço:** M · **Categoria:** mods
- **Onde:** `apps/desktop/src-tauri/src/ai_tools/proposals.rs:404-415; crates/warden-project/src/change_version.rs:326-345; crates/warden-project/src/add/curseforge.rs:326`
- **Também em:** `crates/warden-project/src/change_version.rs:326-345`, `crates/warden-project/src/add/curseforge.rs:326`

**Resumo.** O Sensor Sculk recusa atualizar um mod da CurseForge muito antigo, dizendo que não achou a versão instalada.

**O defeito.** O Sculk recusa atualizar um mod da CurseForge muito desatualizado, dizendo que não achou a versão instalada. Onde: apps/desktop/src-tauri/src/ai_tools/proposals.rs:404-415; crates/warden-project/src/change_version.rs:326-345; crates/warden-project/src/add/curseforge.rs:326. Avisos do pacote: MUDA CONTRATO (um campo a mais em ChangeVersionOptions): regenere o bindings.ts e complete os dados simulados da interface. A consulta nova à rede vem DEPOIS de soltar a trava de leitura (ADR-0078); a trava não muda. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): commands/versions_change.rs:764 e 784: o comentário e o teste citam o Forge 47.2.15. O levantamento diz que ela não foi publicada: confirme na lista de versões do Forge (maven-metadata) e, se for assim, use 47.2.14; se não der para confirmar, deixe como está.

**Quando acontece.** Um mod da CurseForge com 50 ou mais arquivos mais novos para o mesmo Minecraft e loader: a pessoa pede ao Sculk para atualizar e a proposta é recusada com "a versão instalada não foi achada na fonte", o que é falso. Acontece justo com os mods mais atrasados.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li newest_allowed (proposals.rs:397: deduz da lista) e options_of (change_version.rs:326-345: acha a instalada pelo id, mas o fato não sai no resultado). | LEVANTAMENTO: Lido: a CurseForge devolve só a primeira página de arquivos; options_of acha a instalada pelo ID, mas esse fato não sai em ChangeVersionOptions, e newest_allowed o deduz das marcas da lista. Não executado.

**Plano de conserto.** 1) ChangeVersionOptions ganha current_found: bool, preenchido com installed_ref.is_some(). 2) newest_allowed usa esse campo no lugar da dedução. 3) Conferir que choice() marca certo quando a instalada está fora da lista: se todas são mais novas, nenhuma é older, e a primeira permitida é a certa. 4) Regenerar bindings.ts e completar as fixtures da interface.

**Teste que deve falhar antes do conserto.** ai_tools/proposals/tests.rs: instalada compatível, achada só pelo ID e fora da lista: Atualizar propõe a mais nova; hoje dá erro. E, em warden-project/tests/change_version.rs, current_found verdadeiro nesse caso e falso quando a fonte não conhece a instalada.

**Risco do conserto.** Muda o contrato com a interface (um campo a mais). Sem a instalada na fonte, a recusa tem de continuar.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s3-83 (pendentes/sobras-2612.md:1392-1393)

### pb-84: Pré-visualização diz "Será adicionada" para uma dependência que o pack já tem pela outra loja com outro nome

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src-tauri/src/commands/discover.rs:147-168; crates/warden-discovery/src/preview.rs:159-178`
- **Também em:** `crates/warden-discovery/src/preview.rs:159-178`

**Resumo.** Antes de adicionar um mod, a prévia diz "Será adicionada" para uma dependência que o pack já tem pela outra loja.

**O defeito.** Pré-visualização diz "Será adicionada" para uma dependência que o pack já tem pela outra loja com outro nome. Onde: apps/desktop/src-tauri/src/commands/discover.rs:147-168; crates/warden-discovery/src/preview.rs:159-178. Avisos do pacote: MUDA CONTRATO (um campo a mais em ChangeVersionOptions): regenere o bindings.ts e complete os dados simulados da interface. A consulta nova à rede vem DEPOIS de soltar a trava de leitura (ADR-0078); a trava não muda. DE CARONA (só comentário ou texto de apoio, no mesmo commit do achado mais próximo): commands/versions_change.rs:764 e 784: o comentário e o teste citam o Forge 47.2.15. O levantamento diz que ela não foi publicada: confirme na lista de versões do Forge (maven-metadata) e, se for assim, use 47.2.14; se não der para confirmar, deixe como está.

**Quando acontece.** Pack com uma biblioteca vinda da CurseForge, com nome e slug diferentes no Modrinth. Pré-visualizar no Modrinth um mod que depende dela: "Será adicionada". Ao adicionar, o Warden reconhece que já está no pack.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: dependencies_impl usa PackState::read(...).items sem os equivalentes achados pelo hash. O diálogo de adicionar os acha com deps::find_equivalents (crates/warden-project/src/add/plan.rs:304).

**Plano de conserto.** Tornar find_equivalents pública na warden-project e chamá-la em dependencies_impl depois de soltar a trava de leitura, antes de version_dependencies. PackItems::equivalent (dedup.rs) já usa essas chaves. Falha de rede: segue como hoje (find_equivalents já só registra).

**Teste que deve falhar antes do conserto.** Teste em commands com Modrinth simulado: item da CurseForge com SHA-1 que o Modrinth liga ao projeto pedido, nomes diferentes: tem de sair "Já no pack". Hoje sai "Será adicionada".

**Risco do conserto.** Uma consulta a mais por abertura (hashes em lote, com cache). A trava não muda: a rede vem depois de soltá-la (ADR-0078).

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-24 (para-depois.md:246 (primeira parte)); s4-46 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1798)
