# ADR-0078: a rede nunca segura a trava do pack

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achado t-concorrencia-1); as três mudanças de comportamento do item 11 foram aprovadas pelo dono · **Complementa:** a [ADR-0019](0019-concorrencia-e-cancelamento.md)

## Contexto

Cada pack tem uma trava (`PackLocks`): várias leituras juntas, uma escrita por vez. O `RwLock` do Tokio é justo: uma escrita na fila barra as leituras novas. Vários comandos consultavam o Modrinth, a CurseForge ou o GitHub com a trava na mão. Com a internet lenta, bastava a pessoa mudar o lado de um mod durante a verificação automática de atualizações para a mudança e todas as telas do pack ficarem paradas até a rede responder: segundos numa rede normal, minutos numa ruim.

A ARCHITECTURE §15 já proibia isso, mas nada percebia quem desobedecia.

## Decisão

**Com a trava do pack na mão, de leitura ou de escrita, o Warden não usa a internet nem espera uma pessoa.**

Todos os comandos cumprem a regra. Os itens abaixo são a decisão inteira; a [ARCHITECTURE §15](../ARCHITECTURE.md#15-concorrência-travas-e-cancelamento) diz, assunto por assunto, como.

### 1. Três etapas

1. **Ler** o pack com a trava de leitura: só disco e git. A função devolve os dados já lidos, nunca um leitor que lê depois.
2. **Consultar** a rede sem trava nenhuma do pack.
3. **Gravar** com a trava de escrita, por uma função que **não recebe cliente de rede**: consultar sob a trava nem compila. O que vem da rede (`Ready*`) são dados próprios, sem o `.pw.toml` pronto; só em Adicionar ele vem pronto, porque o arquivo é novo e nada nele sai do pack. Em Trocar versão, o `ReadyChange` guarda o `Metafile` montado pela fonte, mas dele só valem o arquivo e a referência: nome, lado, fixado e opcional vêm do arquivo relido.

A guarda acaba no fim de um bloco, e não por `drop` no meio de um caminho com `?`. A pasta do pack é pedida de novo dentro de cada trava, porque pode mudar com o app aberto. A exceção é publicar, que resolve a pasta e o repositório uma vez só (sem isso, retirar o pack da lista durante o envio deixaria a versão no ar e sem registro).

### 2. Reler antes de gravar

A `PackTransaction` só guarda os bytes esperados quando a escrita é pedida; não vê o que mudou enquanto a rede respondia. Por isso a gravação relê o pack sob a escrita e compara **só o que a operação usou**: os itens escolhidos (caminho, fonte, projeto, versão, fixado), o Minecraft e os loaders. Mudança em outro mod ou numa config não é conflito. Nome, lado, fixado e opcional vêm do arquivo relido.

Se algo usado mudou, nada é gravado e o erro é `PACK_CHANGED_MEANWHILE`. A operação **nunca se refaz sozinha**: a pessoa confirmou um plano, não outro. A conferência barata antes da rede continua, com `PACK_CHANGED_EXTERNALLY`.

### 3. Ordem das travas

A publicação ganha uma trava própria por pack, sempre pega **antes** da trava do pack, nunca o contrário. Só `publish_run` e `publish_retry_release` a seguram durante a rede, de propósito: duas publicações do mesmo pack não correm juntas. A prévia de publicar a pega só para ler o estado local. O detector não vigia essa trava.

Publicar pega a trava do pack em quatro momentos curtos: a leitura da versão (com a árvore, os metadados e as mudanças das notas), a montagem da publicação e, com a escrita, o registro da publicação e o da Release. A montagem corre com a **leitura**, embora grave: só cria objetos soltos no git, e nenhuma referência muda até o registro.

Durante um envio, que pode levar até 15 minutos, esperam por ele só outra publicação do mesmo pack, "Tentar de novo" a Release, marcar ou desmarcar a versão final, mandar o pack para a Lixeira e a leitura do estado publicado na prévia. É a espera que o pack inteiro tinha antes. Só publicar aparece em Tarefas como aguardando: as outras não são operações.

A prévia não segura trava nenhuma na rede. Por isso, outra publicação pode chegar ao GitHub entre a leitura local e a consulta, e pareceria que o GitHub mudou por fora. Quando há divergência, a prévia relê o estado local (esperando a publicação em curso) e consulta mais uma vez; vale a segunda resposta. Antes dessa segunda consulta, e na mesma leitura, ela reconhece o envio anterior desta versão que chegou ao GitHub sem que a resposta voltasse: não é divergência, e publicar de novo só o registra.

### 4. O hash esperado

O hash que a transação confere (ARCHITECTURE §6.5) passa a ser o da **releitura sob a escrita**, e não o de quando o plano foi feito.

### 5. O detector

`warden_core::lock_watch` acusa quem espera a rede com a trava na mão. Só funciona com `debug_assertions` (desenvolvimento e testes); na versão final as funções não fazem nada.

- **Dono da trava:** a tarefa do Tokio (`tokio::task::try_id`) ou, fora de tarefas, a thread. A guarda largada por outra tarefa sai do registro de quem a pegou.
- **Reação:** uma linha de erro no log, com o código fixo `LOCK_HELD_WHILE_WAITING`, o pack, o acesso e a linha do comando que pegou a trava, e a lista de `violations_of`, para os testes. O detector nunca entra em pânico nem muda o resultado. Não registra URL, caminho do usuário nem segredo. Uma violação igual a outra aparece uma vez por execução do app.
- **Reentrada:** pedir a mesma trava com ela na mão é acusado antes da espera, que poderia não terminar.
- **Nos testes do app, a rede reprova:** `PackLocks::new` instala, só em `cfg(test)`, um repórter que entra em pânico quando alguém usa a rede (ou espera uma pessoa) com a trava na mão, em qualquer teste, seja qual for o assunto dele. O pânico dentro de uma tarefa filha pode se perder, então os casos da regra também conferem `violations_of`. A reentrada fica só no registro: há testes que seguram duas leituras de propósito. O teste que quebra a regra para provar o detector avisa antes, com `locks::tests::break_the_rule_on_purpose`.
- **Nos E2E, o log reprova:** no fim da rodada, o `wdio.conf.ts` procura `LOCK_HELD_WHILE_WAITING` em todos os logs do app antes de apagar a pasta de dados; achou, ou não há log, a rodada falha.

O aviso (`waiting`) quer dizer **"vou esperar a rede"** e sai:

| Lugar | Por quê |
|---|---|
| `warden-http`, em `send_raw` | todo pedido HTTP do Warden passa por ali |
| métodos com rede dos clientes do Modrinth, da CurseForge e do catálogo | **antes do cache**: ali é o cache que decide na hora se há rede, e com ele cheio o defeito passaria sem ser visto. Lista vazia e falta de chave não avisam |
| antes de criar as tarefas dos downloads da instância, dos arquivos do Java e das fontes da busca | a tarefa filha tem outro dono. Na instância, só com algo na lista de downloads: ali é a lista que diz se há rede, e copiar do cache com a trava na mão é permitido |
| `warden-packwiz-cli`, em `run`, nos comandos que recebem a chave da CurseForge | o sidecar usa a rede em outro processo |
| `ManualDownloadsHub::wait` | espera uma pessoa, o que é pior que a rede |

**O que o detector não vê:** uma tarefa nova que usa a rede sem avisar antes do `spawn`; HTTP fora da `warden-http` (motor do jogo, packwiz-installer); rede ou espera dentro de `spawn_blocking`, que tem outro dono (o `RangeReader`, que chama `Handle::block_on`, e o cofre do sistema); guarda movida para outra tarefa. A renovação dos projetos vencidos do Modrinth ([ADR-0130](0130-projetos-vencidos-do-modrinth.md)) é uma tarefa filha conhecida: corre sozinha e não deve ser acusada; quem a começa já avisou em `projects`.

O teste geral desta regra mede a trava, e não o detector: prende a rede de cada comando e exige que o pack continue livre. Ele pega esses casos onde houver um caso escrito. A tabela dele (`lock_rule_tests`) tem uma linha para cada comando, ferramenta da IA, tipo de proposta, modo do Testar e objetivo da busca do culpado, e não aceita pendência: sem linha, ou com um caso sem teste que rode, a suíte reprova. Onde o teste não alcança o comando ou a rede do motor do jogo, a linha diz o que foi lido no código.

### 6. Quem lê o pack sem trava

**Condição para estar na lista:** abre pela `std` ou pela libgit2 configurada (as duas com `FILE_SHARE_DELETE` no Windows), lê e **fecha**, sem manter arquivo aberto durante a rede; e o que leu não decide o que é gravado no pack nem no GitHub, nem um registro usado depois como prova (hash testado, base da captura, comparação com o jogador). O pior caso é uma tela ou um texto com dado de um instante antes.

| # | Leitor | O que lê e por que pode |
|---|---|---|
| 1 | `Registry::list` e `row` (`packs_list`, `pack_get`; `protected_paths` usa só os caminhos) | `pack.toml` e contagem do git, para Meus packs e o cabeçalho |
| 2 | `RegistryJavaPacks::packs`, na lista e na remoção de Javas | Minecraft e loader de cada pack; no pior caso sai um Java que o próximo teste baixa de novo |
| 3 | nota de saúde (`health.rs`: `compute`, `input`) | `.warden/project.toml` e hash do pack; a nota é refeita a cada `pack-changed` |
| 4 | `last_report` (`diagnostics/mod.rs`) | avisos ignorados e hash atual, para marcar o relatório como velho |
| 5 | a conferência do pack depois de `read_snapshot`: `read_pack_jars`, `CheckTarget::left_out_tools` (que chama `excluded_paths`), `PretestXray::in_game_dir`, `config_range_findings` e `read_ignored`; também nos ganchos do Testar | jars, configs, ferramentas que o teste deixa de fora e avisos ignorados. O relatório leva o hash lido **com** a trava: se o pack mudou, aparece como velho |
| 6 | `graph_parts_from` e `load_items` (`graph.rs`), também por `removal_queries` e pela ferramenta de grafo da IA | jars guardados no pack, para o grafo |
| 7 | `xray_mod_impl` e `pack_overlaps`, depois da guarda | jars guardados no pack, para o raio-x |
| 8 | `check_loader` e `check_loader_between` (`versions_change.rs`) | `pack.toml` e jars, para o aviso de compatibilidade |
| 9 | a prévia da busca do culpado (`bisect_plan`): `pack_facts`, `universe_of` e os jars de `graph_input` | `pack.toml`, `.warden/project.toml` e jars. Ao **iniciar** a busca, o `pack.toml`, o `project.toml` e a lista de itens saem da guarda da cópia (`copy_base`) |
| 10 | `scripts_problems`, `scripts_reload` e `scripts_reload_route` (`read_env`) | pack e jars, para saber se há KubeJS ou CraftTweaker |
| 11 | índice da busca de configs (`configs_search.rs`), numa thread própria | configs do pack; o índice se refaz a cada mudança |
| 12 | `pack_hygiene_scan` | a lista da higiene; `pack_hygiene_fix` confere de novo com a escrita |
| 13 | `server_plan`, com `client_only_items` | contagem de mods e itens só de cliente, para o diálogo |
| 14 | `pack_sides`, em `diagnose_crash` | o lado do mod apontado, texto de apoio de "Por que travou" |
| 15 | `default_name` em `prism_run`; `default_name` e `publication` em `server_pack_run`, antes do diálogo | só o nome sugerido do arquivo |
| 16 | *(vago)* | `pack_text` (`report/mod.rs`), do relatório de problema, saiu da lista: `problem_report_preview` pede a leitura e tira dela (`pack_meta`) também as versões que a redação do relatório usa |
| 17 | `get_impl` com `initial::snapshot` (`ai.rs`) | hash e itens, para avisar que o pack mudou desde a conversa. A redação das perguntas, no mesmo comando, é o 25 |
| 18 | `history` e `load_findings` (`ai_tools/read.rs`), `saved_trees` (`ai_tools/perf.rs`) | versões salvas do git e avisos ignorados, para o texto da IA; uma proposta passa pela gravação com trava |
| 19 | "Como o jogador recebe" (`as_player.rs`): `pack.toml` em `receive`, `read_pack_info` e `supply_blocked` | jogo a instalar, número de mods e hash de mods bloqueados, para uma instância descartável; a sessão não grava a árvore testada |
| 20 | pastas ainda não registradas: `pack_import_preview`, `pack_import`, `pack_relocate` e a importação | não há trava, porque a pasta ainda não é de um pack registrado; `pack_relocate` confere a pasta e, se faltar, grava nela o identificador antes de mudar o registro (ADR-0202) |
| 21 | argumentos do jogo e do servidor simulados (`test_session/fake.rs`, `FakeServer`) | arquivo de apoio dos testes; não existe na versão final |
| 22 | `labels_for`, em `config_form`, depois da guarda | jars de `mods/`, só para os rótulos do formulário; no pior caso falta um rótulo |
| 23 | `identify` e `still_holds` (`warden-project/src/open.rs`), durante `pack_import` | o `project.toml` e a existência do `pack.toml` na pasta de um pack **já registrado**, para saber se a pasta aberta é uma cópia ou o pack que mudou de lugar. Não vale o motivo do 20, e a condição não é cumprida por inteiro: o que leu decide o identificador gravado na pasta aberta e o registro local. Fica como exceção conhecida: a leitura é curta e, na dúvida, a pasta aberta é tratada como cópia, sem tirar o original da lista |
| 24 | a captura do fim do Testar (`after_exit`, em `test_hooks/capture.rs`), **só** depois de esperar a leitura por 3 s | `pack.toml` e índice, para saber a pasta do índice e as configs com `preserve`. Não cumpre a condição por inteiro: a captura fica gravada na instância. Fica como exceção conhecida porque a sessão só é gravada depois dela, e uma escrita longa a faria se perder ao fechar o Warden. No pior caso, os dois arquivos são de instantes diferentes, ou um deles está ilegível, e a captura roda sem a pasta do índice (`pack.toml` ilegível) e sem `preserve` (qualquer um dos dois). Uma config com `preserve` que só foi reformatada volta, então, na instância, ao texto do início do teste; e, com o índice em subpasta, o destino gravado para o `options.txt` que não veio do pack sai sem ela. Trazer para o pack relê o pack com a escrita, mas usa esse destino |
| 25 | `with_pack_versions` (`report/mod.rs`), a redação do que vai à IA: por `redactor_of`, em `PackTools::new` (a prévia e a execução da conversa), em `send_impl` e na proposta `EditConfig`; e em `get_impl` | versão do pack e do loader no `pack.toml`, para a redação saber que `26.2.0.88` é uma versão e não um endereço. Lê e fecha. Não decide o que é gravado no pack: a proposta usa a redação só para achar a config de um apelido, que traz o resumo do caminho de verdade e não serve para outra. O texto redigido fica na conversa, nos dados do Warden. No pior caso, com o `pack.toml` de um instante antes ou ilegível, uma versão vira `<ip>`; o endereço de alguém só ficaria à vista se começasse pelos dois primeiros números da versão do loader, ou fosse igual à do pack, como com a leitura em dia |

Não são leitores: `pack_root`, `file_inside`, `pack_reveal_folder` e o vigia de mudanças. Só conferem que o caminho existe ou recebem avisos do sistema.

**Não cumpriam a condição e passaram a pedir a trava:** `setup_impl` do `github_setup` (a descrição vai para o GitHub); a ponta da linha publicada, que a prévia de publicar lia depois da rede.

**Para refazer a lista:** em `apps/desktop/src-tauri/src`, fora dos testes, listar as funções que recebem ou calculam a pasta do pack e as que pedem a trava; procurar as leituras (`read_pack`, `read_meta`, `PackRepo::open`, `inventory`, `read_ignored`, `excluded_paths`, `read_jars`, `list_files`, `fs::read`…); subir até **todos** os chamadores, inclusive o que roda depois de a guarda acabar no mesmo comando; e descer nas funções das crates que recebem a pasta. Leitor novo entra com motivo ou passa a pedir a trava. Refeita em 26/12/2026, com todos os comandos já na regra, só por leitura do código; o 25 entrou depois, com a redação que conhece as versões do pack.

### 7. Esperas aceitas com a trava na mão

- **Disco e git**, inclusive a leitura demorada de muitos jars. A mais longa conhecida é a dos IDs dos scripts (`scripts_ids`), que indexa os jars do Minecraft e dos mods com a leitura na mão; o cache por jar encurta as seguintes.
- **`packwiz refresh`:** não usa rede (conferido no código do commit fixado). O `curseforge add` e as exportações do packwiz usam, e não podem.
- **A Lixeira do sistema**, com a trava de **escrita**, em quatro pontos: Remover (`remove_impl`), a limpeza da higiene (`pack_hygiene_fix`), apagar o pack (`pack_trash`) e tirar do pack uma config pessoal (`take_out_of_pack`, de `config_mark_personal` e `config_keep_personal_out`; desde 27/12/2026, achado pb-22), só quando o arquivo do pack é diferente da cópia guardada e nenhuma versão salva o tem como está, a mesma pergunta do Remover. É uma chamada ao sistema. No Windows ele pode perguntar algo à pessoa quando a Lixeira não aceita o item; é inferência a partir da [ADR-0081](0081-limpeza-usa-a-lixeira.md), ninguém viu acontecer. Fica registrado, sem mudança.

Quem apaga arquivos da instância (`instance_recreate`, `instance_delete_worlds`) confere que o jogo está fechado, pega a escrita e confere de novo. O teste e a busca pegam e soltam a leitura logo no começo, para esperar uma remoção já em curso.

### 8. Quem não pede a trava de publicação

`pack_relocate`, `pack_forget` e `github_setup`. São mudanças do registro local ou do repositório ligado, e a publicação já resolveu a pasta e o repositório no começo. `version_set_final` e `pack_trash` a pedem, antes da trava do pack.

### 9. Como um comando pega a trava

```rust
#[track_caller]
pub fn read(&self, pack: PackId) -> impl Future<Output = PackReadGuard>;
#[track_caller]
pub fn write(&self, pack: PackId) -> impl Future<Output = PackWriteGuard>;
#[track_caller]
pub fn read_for(&self, pack: PackId, operation: &OperationHandle) -> impl Future<Output = PackReadGuard>;
#[track_caller]
pub fn write_for(&self, pack: PackId, operation: &OperationHandle) -> impl Future<Output = PackWriteGuard>;
#[track_caller]
pub fn read_cancellable(&self, pack: PackId, operation: &OperationHandle) -> impl Future<Output = Result<PackReadGuard, AppError>>;
```

Não são `async fn` porque o `#[track_caller]`, que dá ao detector a linha do comando, não funciona nelas. O futuro empresta `&self` e `&OperationHandle` até o `.await` terminar; a guarda não empresta nada e pode ser guardada numa struct ou movida. Para quem chama, nada muda:

```rust
let base = { let _lock = state.locks.read_for(pack_id, &operation).await; /* ou read_cancellable(...).await? */ read_xxx(&pack_root(state, pack_id)?)? };
let ready = fetch_xxx(&base, &sources, operation.token()).await?; // sem trava
let _lock = state.locks.write_for(pack_id, &operation).await; // e então write_xxx, que relê o pack
```

Todo `?` fica dentro do bloco `async` que termina em `operation.finish`.

**Espera cancelável:** numa operação que pode ser cancelada, a etapa de leitura usa `read_cancellable` no lugar de `read_for`: `let _lock = state.locks.read_cancellable(pack_id, &operation).await?;`. Se a operação for cancelada na espera, o pedido sai da fila na hora e a função devolve `CANCELLED`. Com a trava livre ela é entregue sem olhar o cancelamento; conferi-lo entre as etapas continua com o comando. `read_for` e `write_for` **não** viram `Result`: toda operação que grava é criada sem cancelamento. `read_for` fica para a primeira etapa dessas operações (adicionar, mods iniciais, atualizar, trocar versão e publicar) e para a conferência do pack (`read_snapshot`), que no Testar já para com a etapa e não pode se perder na análise de um travamento.

### 10. Dependência e estado global

A `warden-core` passa a depender do `tokio` com a feature `rt`, já na árvore, só para saber o número da tarefa atual. O estado do detector é global e mutável, o que a QUALITY §11 proíbe fora da `warden-app`. É exceção deliberada, só em `warden_core::lock_watch` e só com `debug_assertions`: quem avisa (`send_raw`, os clientes) não conhece o estado do app, e passar o detector por todas as assinaturas mudaria as crates inteiras por uma ferramenta de desenvolvimento.

### 11. O que muda para o usuário

Aprovado pelo dono em 25/12/2026:

- a recusa nova: "O pack mudou enquanto o Warden preparava esta operação. Nada foi gravado. Confira o pack e tente de novo.";
- no Testar, o pack pode ser editado enquanto os mods baixam: o teste usa o estado mais novo e para com `TEST_PACK_KEEPS_CHANGING` depois de 3 buscas, se o pack não parar de mudar;
- no pacote para servidor sem internet, o erro de falta de conexão aparece depois da cópia do pack.

Consequências das mesmas etapas: no Testar, as remoções na instância só acontecem depois dos downloads; na busca do culpado com servidor local, os mods do servidor são baixados no começo; proposta da IA recusada não deixa ponto no Histórico; a prévia de publicar espera uma publicação em curso, como já fazia, e não atrasa nenhuma outra tarefa enquanto usa a internet.

### 12. O que continua sem garantia

- Escritas ainda esperam o `packwiz refresh` (até 120 s, e outra vez se a transação falha e desfaz).
- A lentidão da própria consulta não muda: com o cache vencido a lista pode demorar; ela só deixa de prender o pack.
- Fechar um diálogo não cancela o plano; Adicionar e o envio ao GitHub não podem ser cancelados.
- `ManualDownloadsHub` atende uma espera por pack de cada vez: com Testar e pacote de servidor ao mesmo tempo, os dois com mods bloqueados, o segundo só mostra a sua lista quando o primeiro termina.
- `github_status` abre o cofre do sistema com a trava na mão.
- Um equivalente que entra pelo Modrinth durante um pedido da CurseForge, com nome e slug diferentes, não é reconhecido; o plano seguinte o acha.
- "Como o jogador recebe" sem link publicado lê o `pack.toml` antes de exportar e compara com o pack do fim do teste.
- "Parar" na conversa da IA não interrompe uma ferramenta que já espera a trava: vale quando a gravação em curso termina. A espera é a do disco e do `packwiz refresh`.
- Uma config editada entre a última cópia e a base da captura entra na comparação com a versão nova.
- A busca do culpado retomada depois de o pack mudar usa a lista de itens salva.
- Nada no tipo da `PackTransaction` prova que a guarda está na mão.
- O prazo do leitor 24 vale só para a captura. Se o jogo trava, a análise do travamento (`crash::diagnose`) lê o pack antes dela, com a trava e sem prazo; no teste com perfil de desempenho, o resumo por mod (`Owners::read`) faz o mesmo. Nesses dois casos, uma escrita longa ainda prende o fim do teste, e a sessão se perde se o Warden for fechado.

### 13. Alternativas descartadas

- **Refazer tudo sob uma trava "inteligente":** o pack continua preso enquanto a rede demora.
- **Lint do clippy (`await-holding-invalid-type`):** exige trocar cerca de 55 chamadas e reprova testes que seguram a guarda de propósito.
- **`task_local!` para o dono da trava:** obriga a embrulhar cada comando; quem esquecer fica invisível.
- **Pânico dentro do detector:** derrubaria o app de desenvolvimento no meio do uso. O pânico fica só nos testes (item 5).
- **Avisar só no funil do HTTP:** com cache cheio ou tarefas filhas, a violação passaria.
- **Comparar o hash do índice ou o HEAD do git na gravação:** o hash recusa por mudança sem relação; o HEAD não vê edição ainda não salva.
- **Trocar o texto de `PACK_CHANGED_EXTERNALLY`:** a frase diz "mudou fora do Warden", e aqui quem mudou pode ter sido o próprio Warden.
- **Exigir a guarda no tipo da `PackTransaction`:** mudança grande em todos os escritores, sem relação com a rede.

## Consequências

- Todo `spawn` ou `JoinSet` novo que use a rede chama `warden_core::lock_watch::waiting` antes de criar a tarefa.
- `LOCK_HELD_WHILE_WAITING` no log de desenvolvimento é defeito, não ruído: nenhum comando deveria mais causá-lo.
- Comando novo entra na tabela de `lock_rule_tests` com a prova dele.
- Mexer no mesmo mod durante uma consulta pode recusar a gravação. Comparar só o que foi usado mantém isso raro.
