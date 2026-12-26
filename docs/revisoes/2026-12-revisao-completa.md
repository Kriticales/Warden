# Revisão completa de dezembro de 2026

Registro para quem vai continuar o projeto. O que mais interessa está na §4 (o que ficou de fora), na §5 (sobras do que entrou) e na §6 (testes instáveis).

Os registros de trabalho (achados completos, relatório de cada pacote, capturas) ficaram só na VPS do dono. Por isso cada item daqui traz o que é preciso para começar sem eles: o defeito, onde fica, o conserto pensado e as armadilhas. Os ids como `export-5` são os dos achados da revisão.

Os itens das §§4 e 5 foram conferidos **lendo** o código em `fdc48d59`, o commit que fechou o conjunto da 1.1.3. O último conserto (`configs-pessoal-desfazer-sem-perder`) entrou depois desse commit, e os itens da §5 que ele tocou foram acertados. Nada foi reproduzido rodando o app nesta conferência. As medidas marcadas como estimativa nunca foram medidas.

Caminhos abreviados: `src-tauri/`, `commands/`, `test_hooks/` e `lock_rule_tests/` ficam em `apps/desktop/src-tauri/src/`; `e2e/`, em `apps/desktop/`; `lib/` e `features/`, em `apps/desktop/src/`; os arquivos de texto da interface (`saude.ts` e outros), em `apps/desktop/src/i18n/pt-BR/`.

## 1. O pedido e o método

Em 24/12/2026 o dono pediu uma revisão de todo o código, para melhorar o desempenho e diminuir os bugs. Ela partiu do commit `8cfec213` (a 1.1.1 mais a ADR-0077 e o README novo).

1. **Leitura** de todo o código por área (crates, comandos do app, telas, testes, CI), com revisores independentes e um verificador que tentava derrubar cada achado.
2. **Pacotes:** os achados confirmados foram agrupados por arquivo e assunto.
3. **Conserto:** cada pacote teve a sua branch (`fix/rev12-p-<pacote>`), teste que falha antes, revisão adversarial por outro agente e CI. Só depois entrou num tronco (`fix/rev12-revisao-completa`), um pacote por vez.
4. **CI completa** (Linux e Windows) do tronco nos pontos de entrega.
5. **Antes de cada versão**, uma revisão do conjunto por área e as notas conferidas duas vezes contra o código.

## 2. Os números

| O quê | Quantos |
|---|---|
| Problemas distintos da primeira leitura | 321: 2 críticos, 34 altos, 141 médios e 144 leves |
| Registros que vieram depois | 117: 76 das revisões do conjunto antes da 1.1.2, 10 de outras duas revisões do conjunto, 11 do desenho novo das telas, 8 de defeitos mostrados pela CI, 9 dos pedidos do dono de 26/12, 2 da revisão do conjunto antes da 1.1.3 e 1 da revisão só da diferença |
| Pacotes criados | 196: 181 da revisão, 4 de defeitos que a CI mostrou, 8 de pedidos do dono, 2 da revisão do conjunto antes da 1.1.3 e 1 da revisão só da diferença |
| Pacotes que entraram | 183: 110 na 1.1.2 e 73 na 1.1.3 |
| Pacotes que ficaram de fora | 13: 3 com o conserto pronto e 10 que nem começaram (§4) |

Os 2 críticos e os 34 altos da primeira leitura entraram. Os 8 pedidos que o dono fez em 26/12 também entraram.

A revisão do conjunto antes da 1.1.3 foi só por leitura, em oito áreas, sobre os 61 pacotes que já tinham entrado. Não achou impedimento, e os dois defeitos que achou foram consertados. A CI completa do conjunto fechado (`fdc48d59`) passou inteira, no Linux e no Windows.

Os 11 pacotes que entraram depois da revisão do conjunto passaram por uma revisão só da diferença, com 11 agentes, também só por leitura. Ela achou três defeitos:

- **Antigo, com perda de arquivo, consertado:** marcar uma config do pack como pessoal e desfazer, sem um teste no meio, fazia o teste seguinte apagar o último exemplar dela, sem avisar. Já era assim na 1.1.2. O conserto (`configs-pessoal-desfazer-sem-perder`, §3) foi o último pacote da 1.1.3 e entrou depois de uma revisão adversarial e da CI completa, no Linux e no Windows, na própria branch.
- **Antigo, sem perda, não consertado:** um arquivo do pack que não é config some da lista de Configs ao ser marcado como pessoal (§5, "Dados e gravação").
- **Novo na 1.1.3, leve, não consertado:** uma dependência só que falta pode sair em dois cartões e descontar em dobro na nota de saúde (§5, "Diagnóstico").

## 3. O que entrou

As notas dizem, em linguagem de quem usa, o que mudou: [1.1.2](../versoes/1.1.2.md) e [1.1.3](../versoes/1.1.3.md). Por assunto:

- **Perda de dados:** Limpar, Remover, trazer configs, recriar a instância e o texto não salvo de Configs. Eram daqui os dois críticos: o Limpar que apagava sem volta e o "Trazer configs" que podia gravar o contrário do que a tela dizia. Fechar o Warden espera a gravação em curso.
- **A trava do pack:** nenhuma operação a segura enquanto usa a rede ([ADR-0078](../decisions/0078-a-rede-nunca-segura-a-trava-do-pack.md)). A tabela em `apps/desktop/src-tauri/src/lock_rule_tests/` tem uma linha por comando, ferramenta da IA, tipo de proposta, modo do Testar e objetivo da busca do culpado, e não aceita mais pendência. Cerca de 40 provas dela são por leitura do código, não por teste, com o motivo na linha.
- **Diagnóstico:** menos alarmes falsos, tolerância de versão dos loaders, Sinytra Connector, "Por que travou" e a limpeza de dados pessoais antes da IA. Uma verificação rápida não apaga mais o que a completa achou, e cada dependência que falta se ignora separadamente. Por isso o identificador de dois avisos mudou (dependência que falta e mod recomendado ausente): os que já estavam ignorados voltam a aparecer uma vez.
- **Testar, servidor local e launcher:** prazos na instalação, arquivos pela metade, processos órfãos, Crash Assistant e atualização do Java.
- **Sensor Sculk:** limite de tokens por pergunta, troca de modelo quando o mais forte não atende e propostas com o canal certo.
- **Packs, mods e exportação:** importação, atualizações, versões, publicação e pacote para servidor. **Localizar…** aceita também a pasta movida que não tinha o identificador do Warden.
- **Configs:** a busca e o filtro "Mudou do padrão" não cancelam mais um ao outro, e gravar uma config no pack deixou de provocar uma releitura extra do pack inteiro. Marcar uma config do pack como pessoal e desfazer antes do teste seguinte não faz mais esse teste apagá-la (`configs-pessoal-desfazer-sem-perder`): em `commands/configs_places.rs`, `take_out_of_pack` tira do manifesto da instância o que sai do pack, e o devolve se a retirada falhar; `unmark_personal` também tira o que o pack já não entrega, para quem marcou na 1.1.2 e ainda não testou.
- **Telas:** o desenho novo em Meus packs, Mods, Remover, Adicionar, Configs, Testar, Sensor Sculk e Configurações (1.1.2) e em Exportar (1.1.3). O protótipo que o dono mandou serviu de inspiração e não está no repositório. **Problemas e Histórico continuam com o desenho anterior.**
- **Pedidos do dono de 26/12:** entre eles, o menu do pack sempre aberto com a Loja de mods, o Ignorar no cartão Saúde (que agora mostra 5 motivos por categoria e **Mostrar mais**), a imagem dos mods na lista, as barras de rolagem e o menu da árvore de Configs, com **Trazer para o pack** e **Tirar do pack…** por arquivo e por pasta.

**Decisões do dono** (SPEC §10): D41 (ignorar pelo cartão Saúde), D42 (menu sempre aberto e Loja de mods) e D43 (pôr e tirar configs do pack direto na árvore).

**ADRs novas:** cada frente recebeu uma faixa de números, por isso há lacunas.

| Assunto | ADRs |
|---|---|
| Trava, dados e fechamento | [0078](../decisions/0078-a-rede-nunca-segura-a-trava-do-pack.md), [0081](../decisions/0081-limpeza-usa-a-lixeira.md), [0120](../decisions/0120-o-que-recriar-a-instancia-guarda.md), [0122](../decisions/0122-fechar-espera-a-gravacao.md), [0150](../decisions/0150-aviso-durante-a-primeira-leitura.md), [0171](../decisions/0171-configs-pessoais-antes-do-primeiro-teste.md), [0202](../decisions/0202-localizar-pasta-sem-identificador.md) |
| Diagnóstico e saúde | [0084](../decisions/0084-tolerancia-de-versao-do-loader.md), [0091](../decisions/0091-ignorar-pelo-cartao-da-saude.md) |
| Sensor Sculk | [0090](../decisions/0090-modelo-forte-que-nao-atende.md), [0100](../decisions/0100-teto-de-tokens-por-pergunta.md) |
| Launcher, Java e rede | [0110](../decisions/0110-instalacao-do-motor-com-prazo.md), [0121](../decisions/0121-java-se-atualiza-em-segundo-plano.md), [0130](../decisions/0130-projetos-vencidos-do-modrinth.md), [0140](../decisions/0140-download-do-motor-com-nome-provisorio.md), [0151](../decisions/0151-janela-do-crash-assistant-no-teste.md) |
| Telas | [0160](../decisions/0160-menu-e-cabecalho-enxutos.md), [0170](../decisions/0170-meus-packs-na-largura-toda.md), [0172](../decisions/0172-tirar-do-pack-pela-arvore-das-configs.md), [0180](../decisions/0180-tela-do-sensor-sculk-com-menu-aberto.md), [0200](../decisions/0200-tela-de-mods-numa-linha-e-compacta.md), [0201](../decisions/0201-menu-do-pack-sempre-aberto-e-loja-de-mods.md) |

As ADRs 0036, 0060, 0064 e 0067 foram atualizadas.

## 4. O que ficou de fora

Um item por pacote, 13 ao todo. Nenhum é crítico nem alto.

- **Os três primeiros (4.1 a 4.3) estão prontos e revisados**, cada um numa branch no GitHub. São o caminho mais curto para mais consertos. O conjunto fechou em 26/12 antes de eles entrarem.
- **Os outros dez (4.4 a 4.13) nem começaram:** não há código a aproveitar. Vão do assunto mais visível para quem usa ao mais interno.

Para juntar um dos três: rebase sobre a `main`, CI e integração, um por vez. Pelo `git merge-tree`, nenhum dos três dá conflito de texto com o commit que fechou a 1.1.3 nem com os outros dois. Depois que a `main` andar, os dois primeiros podem conflitar em `docs/DESEMPENHO.md`, onde os dois acrescentam medidas: fique com os dois acréscimos. Na 4.1 e na 4.2, use só a branch `-r3`; as sem sufixo e as `-r2` são versões anteriores.

### 4.1 `instance-copia-e-cache`: a primeira cópia do pack para o teste (médio, PRONTO)

**Branch `fix/rev12-p-instance-copia-e-cache-r3`, commit `981b61d5`** (7 commits). A revisão adversarial aprovou duas vezes, e a CI do Linux passou neste commit (o Windows não rodou). Só falta juntar: rebase sobre a `main`, a CI de novo e a integração.

- **`instance-9` (médio):** com a instância vazia, `Run::copy` (`crates/warden-instance/src/materialize.rs`) copia um arquivo por vez, e `copy_hashing` (`downloads.rs`) calcula cinco hashes de cada um. O primeiro teste de um pack grande demora mais que o necessário.
  - Na branch: só os hashes usados e até quatro cópias ao mesmo tempo. Medido no Linux com 300 jars e 500 configs: de 18,0 s para 2,6 s, numa máquina compartilhada (vale a ordem de grandeza). No Windows nada foi medido.
- **`instance-7` (leve):** um arquivo estragado no cache de downloads, com o mesmo tamanho, faz todo teste falhar até **Limpar cache**. Na branch, ele sai do cache e a tentativa seguinte baixa de novo; a primeira ainda falha.
- **`instance-8` (leve):** a trava de download é de cada `DownloadCache` (`in_flight`). Gerar o pacote para servidor durante os downloads do Testar pode misturar os dois no mesmo `.part`. Na branch, a trava é do processo inteiro, uma exceção à QUALITY §11 registrada no comentário.

### 4.2 `export-copia-e-indice`: exportar packs de fora e gastar menos memória (médio, PRONTO)

**Branch `fix/rev12-p-export-copia-e-indice-r3`, commit `656d7da7`** (6 commits). A revisão adversarial aprovou duas vezes, e a CI do Linux passou neste commit (o Windows não rodou). Só falta juntar: rebase sobre a `main`, a CI de novo e a integração.

Onde: `crates/warden-export/src/native.rs`, salvo indicação.

- **`export-2` (médio):** um pack com `no-internal-hashes = true` nunca exporta nem publica: o segundo `refresh` de `prepare_stage` roda sem `--build` e apaga os hashes que o primeiro preencheu. Os packs criados no Warden não usam essa opção. Na branch, os dois usam `--build`, e o aviso de "versão não testada" (`src-tauri/commands/publish.rs`) compara com a versão salva.
- **`export-6` (médio):** um arquivo do índice apagado pelo Explorador faz Exportar mostrar só um erro genérico (`SourceReader::read`). Na branch, sai "índice desatualizado", com o arquivo nos detalhes técnicos.
- **`f-versoes-exportar-5` e `export-8` (leves):** a exportação guarda o conteúdo do pack duas vezes na memória, e a prévia lê tudo só para saber os tamanhos. Medido na branch, com 33,6 MB de configs: pico de 67,2 para 33,7 MB ao exportar e de 34,5 para 0,9 MB na prévia.
- **O que continua aberto depois dela:** as análises de cada formato, do Prism e do pacote para servidor ainda leem o pack inteiro (`read_source`); e, com `no-internal-hashes`, editar uma config depois do teste pode não trazer o aviso "não testada".

### 4.3 `ia-ids-sem-nomes`: nome do jogador nos ids enviados à IA (leve, PRONTO)

**Branch `fix/rev12-p-ia-ids-sem-nomes`, commit `c082aa04`** (1 commit). A revisão adversarial aprovou. A CI reprovou duas vezes, só no teste instável do painel de detalhes (§6), porque a branch parte de um commit anterior ao conserto dele: com o rebase, isso some. Uma correção interrompida ficou em três arquivos soltos na VPS, fora do GitHub; não conte com ela.

- **`app-ia-11` (leve):** o texto de cada item vai à IA redigido, mas o id não. Um jar local ou uma config com o nome do jogador ou do usuário do Windows no nome do arquivo leva esse nome no id. Não há chave nem token envolvido.
  - Onde: `src-tauri/ai_tools/` (`read.rs`, `mod.rs` e `standalone.rs`).
  - Na branch: o id leva um apelido (o nome redigido e um resumo curto), aceito de volta nas ferramentas e nas propostas; os outros ids não mudam.
  - Continua aberto depois dela: conversas já salvas guardam os ids antigos e os reenviam, e os ids `issue:` e `version:` seguem sem redação.

### 4.4 `app-abre-e-limpa-sobras`: o app não abre e não diz por quê (médio)

- **`app-nucleo-1` (médio):** com o `packs.json` ilegível, ou com um temporário de configuração preso por outro programa, o Warden não abre e não explica, nem no arquivo de registros.
  - Onde: `AppState::open` (`src-tauri/state.rs`) propaga o erro de `remove_temp_files` e de `Registry::open` (`crates/warden-project/src/registry.rs`); o `setup` de `src-tauri/lib.rs` entrega o `logging` por valor, e o registro se fecha junto.
  - Conserto: a limpeza vira aviso no log; JSON inválido é renomeado (nunca sobrescrito) e a lista abre vazia, com aviso fixo em Meus packs; se a cópia falhar, o erro continua. Molde: `SettingsStore`, em `settings.rs`. O erro que sobrar pede mensagem nativa e registro.
- **`app-nucleo-5` (leve):** a limpeza de `cache/staging` ao abrir, prometida na documentação, não existe. Sobras de exportação e de download por link ficam até o "Limpar cache".
  - Conserto: em `AppState::open`, renomear a pasta e apagá-la numa thread. Não toque em `cache/tmp`.

### 4.5 `app-scripts-servidor-local`: "Recarregar no jogo" ignora o servidor local (médio)

- **`server-scripts-3` (médio):** com o servidor local aberto, o CA-T26-04 não funciona. O Warden só mostra um comando para copiar, e o script salvo nem chega à pasta do servidor.
  - Onde, em `src-tauri/commands/scripts.rs`: `server_console` devolve sempre `None`; `scripts_copy_to_instance` copia só para a instância do cliente; `scripts_problems` lê só os logs dela; `game_running` conta "Só o servidor" como jogo aberto.
  - Conserto: um adaptador de `ServerConsole` sobre `ServerSessions::send_command`, e copiar e ler também na pasta do servidor. Script de cliente não vai para lá.
- **`f-configs-11` (leve):** cada comando de scripts relê os metadados do pack, e `ids_impl` chama `pack_jars` duas vezes (uma dentro de `read_env`).

### 4.6 `bisect-continuar-a-busca`: a busca do culpado pausada (médio)

- **`mixin-bisect-4`, `app-sessao-culpado-servidor-3` (médio):** se o pack mudar durante a pausa, "Continuar" mistura o pack novo com a lista e os resultados do antigo, sem avisar, e pode acusar o mod errado.
  - Onde: `BisectState` (`crates/warden-bisect/src/state.rs`) não guarda do pack mais que Minecraft e loader; `Runner::run` (`src-tauri/bisect_session.rs`) não compara.
  - Conserto: uma impressão digital da base copiada (caminho e hash de cada item), opcional no formato, e um código de erro próprio. No "Continuar sem", tolere só a retirada dos itens já excluídos.
- **`mixin-bisect-7`, `t-arquivos-windows-3` (médio):** `write` (`state.rs`) e `InferredStore::save` (`crates/warden-diagnostics/src/graph/inferred.rs`) gravam sem `warden_core::atomic_write`. Um antivírus que segure o arquivo para a busca.
- **`app-sessao-culpado-servidor-2` (médio):** um `bisect.json` ilegível impede até começar outra busca, porque `Runner::run` o carrega antes de olhar o modo.
- **`mixin-bisect-3` (leve):** depois de "Continuar sem X", `Universe::closure` (`crates/warden-bisect/src/universe.rs`) pode religar X como fornecedor de uma biblioteca e acusar um inocente. Conserto: um `Universe::exclude` que tire o item dos grupos e refaça unidades e ordem; `add_requirement` não pode religá-lo.

Faça depois da 4.7: os dois mexem em `Runner::run`.

### 4.7 `app-busca-cancelar-e-limpar`: cancelar e limpar a busca do culpado (leve)

Onde: `src-tauri/bisect_session.rs`, salvo indicação.

- **`app-sessao-culpado-servidor-4`, `t-concorrencia-6`:** cancelar durante o preparo (`copy_base`, `graph_input`, `BisectGame::prepare`) sai de `Runner::run` pelo `?`. Uma busca retomada volta a "pausada"; numa busca nova, a cópia do pack fica no disco. Conserto: tratar o cancelamento em `run`, por fora do `Runner`. Cuidado: antes da primeira gravação, o `bisect.json` ainda é o da busca **anterior**; não o marque como cancelado.
- **`app-sessao-culpado-servidor-9`:** `Dirs::remove_all` para na primeira pasta que falha, e `finish` e `cancel` devolvem esse erro mesmo com o culpado achado e salvo.
- **`t-arquivos-windows-4`:** `remember_inferred` usa `unwrap_or_default` na leitura; uma falha de disco apaga as dependências aprendidas antes.
- **`app-sessao-culpado-servidor-10`:** os logs de buscas antigas em `state/bisect-logs/` só saem ao recriar a instância. Não apague `bisect-results/`, que Travamentos usa.
- **`app-sessao-culpado-servidor-7`:** `bisect_round_log` e `bisect_get` (`src-tauri/commands/bisect.rs`) são síncronos e leem o disco na thread da janela.

### 4.8 `curseforge-chave-e-cliente`: chave recusada e cache da CurseForge (médio)

- **`app-pack-5` (médio):** depois de uma recusa numa busca, a chave fica fora das buscas até fechar o app, mesmo que **Testar** diga que ela funciona. Onde: o estático `rejected` de `src-tauri/commands/add_curseforge.rs`; `secrets_set`, `secrets_remove` e `secrets_test` (`commands/secrets.rs`) não o limpam.
- **`modrinth-curseforge-3` (médio) e `t-rede-5` (leve):** `inventory::curseforge` cria cliente sem cache a cada uso, e cada verificação do pack baixa de novo as mesmas informações (com 200 mods, estimativa de 1 a 5 s). `add_curseforge::client` tem cache comum, mas também abre conexão nova a cada comando. Conserto: um cliente e um cache no `AppState` (não em estático, por causa dos testes), limpos ao trocar a chave. O cache é só em memória, por causa dos termos da loja. Deixe sem ele as atualizações, a publicação, as exportações e a importação.
- **`app-pack-10` (leve):** trocar a chave durante o teste pode gravar na nova o resultado da antiga (`KeyChecks`, em `src-tauri/key_checks.rs`). Conserto: um contador por chave sob o mesmo `Mutex`.
- **Casa com este pacote:** na lista de Mods, os itens da CurseForge continuam com o desenho gerado, porque `crates/warden-project/src/inventory.rs` só preenche `icon_url` a partir do Modrinth. Busque os logos depois de a lista aparecer, em lote, num comando separado com linha na tabela da ADR-0078.

### 4.9 `export-zip-e-prism`: pacote para servidor e instância do Prism (médio)

- **`export-5` (médio):** `write_new` (`crates/warden-export/src/prism/mod.rs`, usada também pelo pacote para servidor) transforma qualquer falha de `persist_noclobber` em "o destino já existe" e joga fora o pacote pronto. Um antivírus basta. Conserto: repetir com `warden_core::retry_on_sharing_error` e usar `DestinationNotEmpty` só para `AlreadyExists`.
- **`export-4` (médio):** `build_zip` (`server_pack/mod.rs` e `prism/mod.rs`) comprime de novo o que já é comprimido e não olha o cancelamento; no pacote para servidor, os jars e o zip inteiros ficam na memória (`collect_jars`). Etapa 1: usar `compression_for`, de `native.rs`, e conferir o cancelamento por entrada. Etapa 2: guardar caminhos e gravar em fluxo num temporário. Cuidado: a pasta temporária da materialização precisa viver até o zip fechar.
- **`export-7` (médio):** `build_entries` (`prism/mod.rs`) baixa os jars que faltam um por vez. Conserto: até 6 ao mesmo tempo, mantendo a ordem.

Faça depois da 4.2: os dois mexem em `native.rs`.

### 4.10 `packs-janela-nao-trava`: trabalho pesado na thread da janela (médio)

- **`app-pack-6` (médio):** `pack_hygiene_scan` e `pack_import_preview` (`src-tauri/commands/packs.rs`) e `import_detect` (`commands/import.rs`) são síncronos. Abrir um pack grande com o disco frio pode engasgar a janela.
- **`f-configs-6` (leve):** o mesmo em `config_restore_default` (`configs_defaults.rs`) e `config_form_apply` (`configs_form.rs`).
- **`f-inicio-meus-packs-3` (leve):** `protected_paths` (`storage.rs`) chama `packs.list()`, que calcula o git de todos os packs, só para saber as pastas. Use `records()`.
- **`app-configs-versoes-6` (leve):** `same_project` (`publish.rs`) procura equivalentes no Modrinth um mod por vez e refaz tudo a cada abertura do diálogo. Conserto: guardar por sessão, inclusive o "não achou", e nunca um erro de rede.

### 4.11 `raio-x-e-relatar-sem-espera` (leve)

- **`app-diag-5`:** `problem_report_preview` (`src-tauri/commands/report/mod.rs`) pede a trava de leitura, e o botão do relato espera uma gravação demorada. Ao tirar a trava, mude a linha dele em `lock_rule_tests/rules/already_compliant.rs` e ponha `pack_text` de volta na lista de leitores sem trava da ADR-0078 (o item 16, hoje vago).
- **`app-diag-8`:** `last_crash_citations` (`commands/xray/mod.rs`) lê até 32 MB por arquivo, fora do `spawn_blocking`, a cada mod aberto depois de um travamento. Ela também procura os crash reports sempre na instância do pack, mesmo quando o teste foi "como o jogador recebe". Nenhum trecho pode sair sem passar pelo redator.

### 4.12 `xtask-ci-e-instalador`: ferramentas do projeto (médio)

- **`xtask-ci-1` (médio):** `GhCli::run_list` (`xtask/src/preview.rs`) não filtra o workflow. Depois de uma semana sem push na `main`, as outras execuções ocupam as 10 vagas conferidas e o duplo clique da versão de teste não acha o instalador, que ainda existe. Conserto: `--workflow ci.yml` e o mesmo filtro em `choose_from_ci`. A frase de erro ainda diz que o instalador sai "à noite".
- **`xtask-ci-2` (leve):** `fast_steps` (`xtask/src/check.rs`) passa `--lib` mesmo quando só o `xtask` mudou, e ele não tem biblioteca: o `check --fast` falha à toa.
- **`xtask-ci-3` (leve):** no `ci.yml`, o grupo de concorrência da `main` é a própria branch. Com três pushes seguidos, a CI do segundo é cancelada na fila, e aquele commit fica sem instalador. Conserto: pôr o SHA no grupo quando a referência é a `main`.

### 4.13 `ci-publicar-em-repositorio-privado` (leve, de fora de propósito)

- **`xtask-ci-4`:** só importa se o repositório voltar a ser privado. O `git ls-remote` sem credencial de `release.yml` e `pre-versao.yml`, e o de `conferir_tag_livre` (`xtask/src/tasks/pre_versao.rs`), deve falhar, e a publicação para antes de criar qualquer coisa. Conserto: consultar a tag pela API, num passo separado da compilação, comparando o nome exato.

### 4.14 Achados sem pacote

- **`export-9` (leve):** a leitura, a cópia e o zip das exportações rodam direto nas threads do Tokio (`prepare_stage`, em `crates/warden-export/src/native.rs`, e as etapas do Prism e do pacote para servidor). Ficou para depois da regra da trava, que já entrou. Cuidado: um bloco `spawn_blocking` continua rodando se o comando for cancelado.
- **`ui-versoes-export-6` (leve):** se a internet cai logo depois de o GitHub aceitar o envio, reabrir **Publicar** mostra "mudou por fora" e só oferece substituir. `prepare` reconhece o envio (`unrecorded_publication`); a prévia, por `RemoteRead::status` (`crates/warden-versioning/src/publish/run.rs`), não.
- **`core-secrets-discovery-3` (leve):** `ensure_no_escape_through_links` (`crates/warden-core/src/path.rs`) resolve a raiz de novo a cada arquivo. **Recusado:** é uma barreira de segurança e o ganho é incerto. Só reabra com medição no Windows.

## 5. Sobras dos pacotes que entraram

Nenhuma tem pacote. A gravidade é a do registro, ou a do orquestrador quando não houve registro.

### Privacidade e segredos

- **Chaves no ambiente dos programas filhos (médio, só em desenvolvimento e testes):** `cargo xtask dev` põe as chaves do `.env` no ambiente, e o jogo, os mods, o servidor e os instaladores as herdam. `build_process` (`crates/warden-launcher/src/process/mod.rs`), `crates/warden-server/src/install.rs`, `crates/warden-instance/src/player_install.rs`, `src-tauri/commands/server_pack.rs` e o motor em `third_party/portablemc` só retiram variáveis do Java. No app instalado as chaves ficam no cofre. Modelo a seguir: o `env_clear` de `crates/warden-packwiz-cli/src/runner.rs`.
- **Redação** (`crates/warden-diagnostics/src/redact.rs`): "Forge 203.0.113.7" em texto livre passa como versão e vai à IA; `\\?\UNC\servidor\pasta` não é escondido.
- `redact_questions` (`src-tauri/commands/ai.rs`) reescreve perguntas já enviadas quando, por exemplo, o nome de jogador muda. Isso pode invalidar o raciocínio guardado do Claude e dar erro 400.

### Dados e gravação

- **Conteúdo que não voltou pode ser apagado:** quando a volta de um arquivo grande falha, ele fica num `.warden-delete-*.warden-tmp` (`transaction.rs`, em `crates/warden-project/src/`), nome que `remove_temp_files` apaga ao gravar uma config na mesma pasta (`configs.rs`) ou ao reimportar (`open.rs`).
- **Fechar durante a criação ou a abertura de um pack:** `pack_create` e `pack_import` (`commands/packs.rs`) gravam sem operação e sem trava, então o fechamento não os espera. Na criação, nenhum pack existente é atingido. Já o `pack_import` pode gravar na pasta de um pack que já existe (`.warden/project.toml`, os arquivos de controle e o histórico inicial).
- **Marcar como pessoal** num arquivo do pack que não é config (`servers.dat`, `icon.png`, a pasta `openloader`) o faz sumir da lista de Configs quando a instância também o tem, sem como desfazer pela tela: a lista da instância não mostra esses arquivos, e `add_stored_only` (`commands/configs_places.rs`) pula o que existe no disco. O arquivo não se perde: fica na instância e na cópia guardada. Confirmado por leitura pela revisão só da diferença, não executado. Conserto mais simples: não oferecer **Marcar como pessoal**, no menu (`TreeMenu.tsx`) e em Detalhes (`DetailsPanel.tsx`), quando o arquivo está no pack e não pode sair dele (`removable` falso). Para atender também quem já marcou, `add_stored_only` pode mostrar toda pessoal com cópia guardada que não esteja na lista. Só isso não basta: depois de **Deixar de ser pessoal** a cópia guardada é apagada e o arquivo some de novo, porque a lista da instância não o mostra.
- **Quem marcou uma config do pack como pessoal e desmarcou ainda na 1.1.2, sem testar depois,** continua com o caminho no manifesto da instância, e o primeiro teste na 1.1.3 ainda apaga o arquivo do teste local (se ele mudou desde o último teste, o Warden pergunta antes). O conserto só esquece o caminho (`forget_in_manifest`, em `commands/configs_places.rs`) ao marcar (`take_out_of_pack`) e ao desmarcar (`unmark_personal`, que só age no que ainda é pessoal), e aqui as duas ações já passaram. Quem apaga é `check_removals` (`crates/warden-instance/src/materialize.rs`): remove o que está no manifesto e não está mais no pack. A cópia guardada já foi apagada, e esse estado é igual ao de um arquivo tirado do pack de outro jeito, então o app não tem como reconhecê-lo sozinho. As notas da 1.1.3 avisam quem usa: antes de testar, **Trazer para o pack** ou guardar uma cópia em outra pasta. Só lido, não executado.
- **Localizar… e Abrir pack** (ADR-0202; `crates/warden-project/src/open.rs`): **Abrir pack** numa pasta movida e sem identificador ainda cria outro registro; um pack sem identificador e renomeado fora do Warden não é reconhecido em **Localizar…**; e outro pack com o mesmo nome e sem identificador, escolhido à mão, é aceito (risco aceito).
- `clear_read_only` (`crates/warden-project/src/hygiene.rs`) é tudo ou nada: um arquivo ilegível impede mandar a pasta para a Lixeira no Windows.
- `read_now` (`crates/warden-instance/src/capture.rs`): um arquivo preso interrompe a captura inteira do fim do teste.
- `run_impl` e `standalone_run_impl` (`commands/ai.rs`) leem a conversa antes de marcá-la como ocupada: apagar nesse instante pode ser desfeito.
- `save_core` (`commands/versioning.rs`) guarda a pasta do pack antes da consulta ao Modrinth. A ADR-0078 manda pedi-la de novo a cada trava.
- Pack com o índice numa subpasta: Adicionar arquivo (`crates/warden-project/src/add/local.rs`) grava em `mods/` da raiz, fora do índice.
- **`rc3-9` (médio na origem):** o diagnóstico e o perfil do fim do teste (`read_snapshot`, chamado em `test_hooks/`) esperam a trava sem prazo. Pesa menos agora, porque publicar a solta durante a rede.

### Diagnóstico

- **`rc3-7`:** depois de um travamento, com o Connector, "Adicionar dependência" ainda leva à Fabric API original (`forge.mandatory_dependency_missing`, em `crates/warden-diagnostics/data/log-patterns.toml`).
- O aviso e o erro da Fabric API original têm o mesmo id (`E_LOADER` e o caminho): ignorar um ignora o outro.
- Na falta da Forgified, o cartão mostra o slug, porque `dependency_names` (`commands/diagnostics/mod.rs`) guarda os nomes só pelo id do projeto.
- Há um só relatório por pack (`report_file`, em `commands/diagnostics/report.rs`): **Testar como o jogador recebe** e cancelar troca a verificação completa do teste normal pela rápida do outro modo. O conserto pede um relatório por modo.
- Trocar o Java ou os opcionais durante uma verificação não a refaz na hora; só a leitura seguinte percebe.
- O aviso de mod recomendado ausente sai como "X pode dar problema com ?", sem dizer qual falta. O parâmetro `recommended_mod`, novo em `pretest/rules.rs`, já permite uma frase própria.
- Ainda saem dois cartões com o mesmo identificador quando dois mods do mesmo jar pedem a mesma dependência, quando a loja e o jar pedem a Forgified e quando os dois discordam do lado (cliente ou servidor). Como o identificador é um só, contam uma vez na nota, e um **Ignorar** vale para os dois.
- **Uma falta só, com dois identificadores (leve, novo na 1.1.3; só lido):** é o caso contrário do item acima. `finding_id` (`commands/diagnostics/report.rs`) passou a incluir o identificador da dependência que falta: o cartão da loja usa o do projeto, e o do jar, o do mod. A mesma falta desconta duas vezes na nota de saúde (30 pontos em vez de 15, pelos pesos de `health-score.toml`) e pede dois **Ignorar**. Só na verificação completa (**Verificar agora** e a conferência final do **Testar**, antes de abrir o jogo), com mod da loja, jar baixado e a falta confirmada.
  - Conserto: juntar os dois achados pela dependência antes de pontuar. Cuidado: `repeated_problem` (`pretest/rules.rs`) os deixa separados de propósito, porque a verificação rápida só conhece o identificador da loja; ao ignorar, guarde os dois. O teste `ignorados_na_completa_nao_barram_a_rapida` espera hoje dois erros.
- **Ignorar todos** numa categoria do cartão Saúde: sugestão para o dono decidir (estende a D41). Hoje, um pack com dezenas de mods sem versão nova pede um clique por mod.
- O raio-x não limita os bytes de texto por classe (`crates/warden-mixin`): um jar hostil pode pedir muita memória.

### Desempenho

- **`rc3-4`:** `remove_with` (`crates/warden-project/src/remove.rs`) roda o `packwiz refresh` duas vezes quando só há arquivo para a Lixeira.
- **`rc3-5`:** `read_for_removal` (`commands/inventory.rs`) lê os jars próprios inteiros, com a trava de leitura.
- Ao salvar uma config do pack, a lista de Configs é lida duas vezes: `config_write` avisa por `pack-changed`, e `useConfigWrite` (`features/configs/api.ts`) invalida tudo e descarta a leitura já começada. A tela não espera. Conserto: com origem no pack e mudança de fato, invalidar só `configsKeys.tree`, com `cancelRefetch: false`; não faça isso com o arquivo aberto, que pode voltar com o texto de antes.
- Perda aceita (ARCHITECTURE §10.1): se o vigia do pack não ligar, ou se outro programa editar uma config até 750 ms depois de o Warden gravar, a árvore só se atualiza ao reabrir a seção ou na próxima mudança.
- `pack_create_check` (`commands/packs.rs`) é síncrono e resolve o caminho de cada pack da lista a cada tecla em Importar.
- `Walk::count` (`crates/warden-import/src/archive.rs`) conta mundos e registros sem limite nem cancelamento.

### Textos

- `saude.ts`: o rótulo para leitor de tela diz "menos 1 pontos".
- `configuracoes.ts`: "Verificar atualizações dos mods" também controla a do Java, e a descrição não diz.
- `captura.ts`: ao descartar, promete que a instância volta às configs do pack, o que não vale para um arquivo preso.
- `importar.ts` e a SPEC T24: "O que não entra no pack" não cita os nomes que o Windows não aceita.
- `java.ts`: "Será removido quando nenhum jogo o usar" é impreciso; o Java trocado pela atualização automática sai na próxima abertura.
- SPEC T14: não menciona o corte em 5 motivos com **Mostrar mais** no cartão Saúde.
- SPEC T12: a lista do painel Detalhes diz que **Tirar do pack…** aparece em qualquer arquivo do pack; só aparece nos das pastas de configs, como o resto da seção já diz.
- `ARCHITECTURE.md`: cita `import_plan` e `import_run`, que não existem, e diz que as sobras `*.warden-tmp` saem ao abrir o pack (só saem quando a pasta é registrada pelo "Abrir pack" e, na pasta do arquivo, ao gravar uma config).

### Código e testes

- `cargo fmt --all` não alcança `src-tauri/commands/*.rs`, que entram por `include!`; há trechos fora do formato.
- `e2e/test.e2e.ts`: `instanceGameDir` usa a primeira pasta de `instances/`, que pode não ser a do pack; a parte de disco do CA-T13-03 pode passar sem provar nada. O certo é achar a instância pelo `packs.json`.
- **`rc3-8`:** `waits_unlocked` e `waits_without_lock` (`lock_rule_tests/templates.rs`) fazem a mesma conferência.
- `reducedMotion` está duplicada (`lib/scroll-within.ts` e `features/diagnostics/ai/Thread.tsx`).
- **Marcar e desmarcar como pessoal, dois casos sem teste (menor):** os `lib113b_pessoal_1_*` (`commands/configs_places.rs`) são cinco: `marcar_e_desmarcar_sem_teste_no_meio_nao_apaga_o_arquivo`, `desmarcar_o_que_uma_versao_anterior_marcou_nao_apaga_o_arquivo`, `marcar_e_testar_deixa_o_arquivo_e_ele_segue_pessoal`, `se_nao_sai_do_pack_o_manifesto_volta` e `desmarcar_o_que_esta_no_pack_nao_mexe_no_manifesto`. Falta cobrir o arquivo alterado na instância entre marcar e desmarcar, que tem de sobreviver ao teste seguinte com o conteúdo novo, e a lista pendente do que mudou durante o teste seguida de **Descartar**, depois de marcar e desmarcar. Pela leitura, os dois estão certos: `check_removals` e `managed_changes` (`crates/warden-instance/src/capture.rs`) só mexem no que está no manifesto.

### Telas (visto em capturas no Linux)

- Os avisos do canto de baixo cobrem por alguns segundos o rodapé do painel de detalhes e o fim da lista do painel de modpack. Com o ponteiro sobre um aviso, a roda provavelmente não rola o painel (não medido).
- Configs em 1024 px: o contorno de foco do editor sai incompleto à esquerda, e o rodapé dele ocupa duas linhas.

### Nunca conferido na prática

- As telas, as barras de rolagem e o painel de detalhes no Windows, a olho.
- **Tirar do pack…** e **Trazer para o pack** com o jogo de verdade (há testes automáticos, inclusive de tela no Linux).
- O Crash Assistant de verdade no modo "como o jogador recebe".
- Fechar o Warden no X durante uma gravação real no Windows.
- A Lixeira de verdade do Windows: o conserto da pasta com arquivo somente leitura foi provado por partes, na CI.
- O ganho na lista de Meus packs (data de "Alterado em") no Windows: o número sai no próximo job "Windows · desempenho (release)" dos Testes longos.
- O jogo aberto com a Fabric API original e a Forgified juntas (veio da leitura do Connector).

## 6. Testes instáveis conhecidos

Falham às vezes sem defeito no app. A CI não repete testes sozinha (`retries = 0` em `.config/nextest.toml`): repita só o job (`gh run rerun --job <id>`). Se o mesmo teste falhar duas vezes seguidas, investigue.

| Teste | O que acontece | Situação |
|---|---|---|
| `e2e/perf/pack-grande.e2e.ts`, "recolher Mods não deixa Resource packs em branco" | `stale element reference`: `expectRowName` guarda uma linha que a lista troca depois da rolagem. Falhou em 5 de cerca de 24 execuções em 26/12, e já tinha falhado antes | **Diagnosticado, não consertado**; o defeito é do teste. Reconsulte a linha a cada tentativa, num `waitUntil`, tratando o erro como "ainda não" |
| `e2e/configs-busca.e2e.ts`, CA-T12-07 | `resultFiles()` lê a lista uma vez e volta vazio | Não consertado; causa não confirmada |
| `reloadSession` (visto em `e2e/full-flow.e2e.ts`; 43 arquivos o usam) | A cópia antiga do app ainda vive, a instância única fecha a nova e o gancho estoura em 60 s | Não consertado. Ideia: um auxiliar único que espere o processo antigo sair |
| `e2e/perf-profile.e2e.ts`, resumo do spark | O arquivo de `WARDEN_E2E_OPEN_URL` é lido vazio: o teste espera ele existir, não ter conteúdo | Não consertado |
| `ImportPage.test.tsx`, "importa com nome, itens marcados…" | Falhou uma vez em `isInvalidated` e passou depois | Só observar |
| `crates/warden-launcher/tests/processor_do_motor.rs`, `processor_travado_e_encerrado_no_limite` (`rc3-6`) | O Java falso tem 5 s para conectar | Risco lido no código; pode reprovar em máquina carregada |
| `e2e/editor.e2e.ts`, "o painel de detalhes rola por dentro…" | A roda dada antes do primeiro quadro se perdia no WebKitGTK | **Consertado na 1.1.3**. O teste passou a esperar o painel aparecer. Branches de base mais antiga ainda falham (é o caso da 4.3); no Windows nada foi medido |
| Windows: `bisect_server`, `ca_t25_06_acha_o_culpado_pelo_servidor_local` | Prazo curto numa máquina lenta: 1 falha em 25 rodadas | **Prazo aumentado na 1.1.3**. O job do Windows passou na CI completa seguinte; é uma amostra só |

## 7. A conferência automática do GitHub

> **Nota de 26/12/2026:** por ordem do dono, os oito pedidos abaixo foram juntados à `main` num conjunto só, depois de uma revisão do conjunto e de uma CI completa. As decisões estão nas ADRs [0190](../decisions/0190-cache-de-compilacao-so-da-main.md), [0191](../decisions/0191-ferramentas-do-cargo-prontas.md) e [0198](../decisions/0198-e2e-do-linux-em-fatias.md). O resto desta seção é o registro de antes da junção.

Há oito pedidos de mudança abertos para deixá-la mais rápida, um ganho em cada. **O dono disse em 25/12 que ele mesmo olha e junta: nenhum agente junta.**

| Pedido | O que faz | Branch |
|---|---|---|
| #5 | Só a `main` grava o cache de compilação | `ci/win-cache-so-da-main` |
| #6 | Baixa prontas as ferramentas do cargo | `ci/win-ferramentas-prontas` |
| #9 | O E2E do Linux roda em 3 máquinas | `ci/win-e2e-em-fatias` |
| #7 | O cargo para de recompilar o que já está pronto | `ci/win-windows-sem-recompilar` |
| #3 | Apaga Android, .NET e Haskell só com o repositório privado | `ci/win-disco-so-no-privado` |
| #2 | O E2E do Linux compila o app uma vez só | `ci/win-e2e-um-build` |
| #4 | Testa a interface sem preparar Rust, Go, apt e packwiz | `ci/win-interface-enxuta` |
| #8 | Baixa as dependências do sistema com prazo e troca de espelho | `ci/win-apt-com-prazo` |

A tabela está na ordem sugerida a ele, do maior ganho com menor risco para o menor. Foram feitos sobre a `main` de 25/12: depois da 1.1.3 podem precisar de atualização, e juntar um pode pedir ajuste nos outros.

O que já vale hoje: na CI, o Windows só roda na `main`, em pedido de mudança com o rótulo `windows`, em push cujo último commit traga `[ci windows]` na mensagem ou quando a CI é disparada à mão.
