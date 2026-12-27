<!-- gerado por gera-pendentes.py -->

# Uma chave da CurseForge aprovada no Testar volta a valer na hora, e testar o pack não baixa de novo as mesmas informações dessa loja

- **Pacote:** `curseforge-chave-e-cliente`
- **Gravidade mais alta:** média · **Achados:** 4 (gravidade: 2 médias, 2 baixas)
- **Trabalho de conferir o conserto:** pesado
- **Depende de:** `portao-e-grafo` (já entrou), `lista-e-detalhes` (já entrou)
- **Vem antes de:** [`app-fechar-espera-criar-pack`](app-fechar-espera-criar-pack.md), [`diagnostico-dependencias-certas`](diagnostico-dependencias-certas.md), [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md), [`diagnostico-mod-em-zip`](diagnostico-mod-em-zip.md), [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md), [`docs-arquitetura`](docs-arquitetura.md), [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md), [`mods-imagem-da-curseforge-na-lista`](mods-imagem-da-curseforge-na-lista.md), [`rust-formatacao`](rust-formatacao.md), [`travou-causa-certa`](travou-causa-certa.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/add_curseforge.rs`
- `apps/desktop/src-tauri/src/commands/secrets.rs`
- `apps/desktop/src-tauri/src/key_checks.rs`
- `apps/desktop/src-tauri/src/commands/inventory.rs`
- `apps/desktop/src-tauri/src/commands/diagnostics/input.rs`
- `apps/desktop/src-tauri/src/commands/diagnostics/mod.rs`
- `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`
- `apps/desktop/src-tauri/src/state.rs`
- `docs/ARCHITECTURE.md`

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Juntos porque os quatro mexem nas mesmas funções: add_curseforge.rs::client(), inventory.rs::curseforge(), secrets_set, secrets_remove e secrets_test. Ordem: app-pack-5, cliente e cache comuns (modrinth-curseforge-3 com t-rede-5), app-pack-10.

Extrair primeiro de secrets_test uma função que receba &amp;AppState (hoje não há como testar o comando).

app-pack-5: a marca é o static rejected() de add_curseforge.rs. Criar forget_rejected() e chamá-la, só para SecretKind::Curseforge, em secrets_set, secrets_remove e secrets_test quando der Valid. Critério: CA-T21-02 ('até ser testada de novo ou substituída'); NotTestable e erro de rede não limpam. Atualizar o comentário do módulo.

Cliente e cache comuns: um lugar só, no AppState (não em static: os testes do app rodam no mesmo processo, com vários runtimes Tokio, e um cliente estático guardaria conexões de um runtime encerrado). Guardar um HttpClient e um MemoryCache, e levar para lá também a marca da chave recusada, se ficar simples: os testes deixam de dividi-la. add_curseforge::client recebe isso dos chamadores, que já têm &amp;AppState (search_source, ready_client, lookup_client). A chave continua lida do cofre a cada uso.

- Conexão reaproveitada (t-rede-5): os dois clientes, add_curseforge::client e inventory::curseforge. A espera do 429 passa a ser comum, o que é desejado.

- Cache em memória (modrinth-curseforge-3): uma variante com cache ao lado de inventory::curseforge(), usada nas duas chamadas de diagnostics/input.rs, em find_dependency (diagnostics/mod.rs) e em item_details. Deixar SEM cache comum: updates.rs, publish.rs, export_formats.rs, prism.rs e import.rs; ai_tools/external.rs fica como está (citar no relatório).

- MemoryCache::clear() existe e ninguém a chama: chamar ao gravar ou remover a chave da CurseForge.

- Em cfg(test), inventory::curseforge usa state.tests.curseforge_base: a variante com cache precisa respeitar isso. A 1b (portao-e-grafo) põe o mesmo endereço em add_curseforge::client: deixar a função simples.

- Não mexer em github.rs, prism.rs, test_session.rs, add_link.rs, modpacks.rs nem nos clientes de IA.

Testes: mezz_curseforge em diagnostics/tests.rs contando os POST em duas chamadas de build_input; servidor local que conta conexões.

app-pack-10: contador por SecretKind sob o MESMO Mutex de KeyChecks. clear() hoje retorna sem fazer nada quando não há registro e precisa incrementar mesmo assim. Em secrets_test, ler o contador ANTES de ler a chave. Se a chave mudar no meio, devolver o resultado à tela sem gravá-lo; e um Valid da chave antiga também não limpa a marca da nova. O teste automático que a tela dispara ao salvar continua sendo gravado. Não guardar, comparar nem registrar em log o valor da chave.

Em diagnostics/, só as trocas de chamada: build_input, snapshot_of e check são de diagnostico-relatorio-fiel.

ORDEM COM A ONDA DA TRAVA DO PACK (1b). Decisão do orquestrador em 25/12, depois da reconferência; vale sobre as notas acima, inclusive onde elas supõem entrar antes da onda 1b. Parta do tronco como ele estiver e conserve o que a onda 1b fez nos arquivos que você divide com ela (a regra dela: com a trava do pack na mão, o Warden não usa a internet nem espera a pessoa).

- Este pacote só começa depois de `portao-e-grafo` (onda 1b) estar no tronco. Mesma função add_curseforge::client. O de fora também deve esperar lista-e-detalhes, porque troca o cliente dentro de item_details.

## Achados

### app-pack-5: Chave da CurseForge marcada como recusada continua bloqueada mesmo depois de "Testar" dar certo

- **Gravidade:** média · **Esforço:** P · **Categoria:** bug
- **Onde:** `apps/desktop/src-tauri/src/commands/add_curseforge.rs:96`
- **Também em:** `apps/desktop/src-tauri/src/commands/secrets.rs:205`, `apps/desktop/src-tauri/src/commands/secrets.rs:178`, `apps/desktop/src-tauri/src/commands/secrets.rs:191`

**Resumo.** Se a CurseForge recusar a chave uma vez durante uma busca, ela some das buscas até você fechar o app, mesmo que em Configurações o botão "Testar" diga que a chave funciona.

**O defeito.** A impressão da chave recusada fica numa variável estática que nenhum caminho de produção limpa; secrets_test, secrets_set e secrets_remove só mexem em key_checks. A SPEC diz que a chave fica Recusada "até ser testada de novo ou substituída". O comentário do módulo ("nem tentam, até a chave mudar") explica o bloqueio, não a permanência depois de um teste positivo. Quão frequente é um 401/403 passageiro com chave boa depende da CurseForge e não foi medido: a gravidade fica no limite entre medio e baixo.

**Quando acontece.** Um 403 passageiro (proteção da CDN, bloqueio de rede) numa busca. A busca combinada passa a mostrar só o Modrinth com "A CurseForge recusou a chave", e plano, gravação e identificação de arquivos também ficam sem a fonte. Testar dá certo e gravar a mesma chave de novo não muda nada; só reiniciar.

**Prova.** apps/desktop/src-tauri/src/commands/add_curseforge.rs:84-99 (estática e única escrita), 129-131 (marca), 149, 168 e 184 (busca, plano/gravação e identificação bloqueados), 335 (só o teste limpa); apps/desktop/src-tauri/src/commands/secrets.rs:167-207 (nenhum limpa a marca); crates/warden-curseforge/src/client.rs:693-703 (401 e 403 viram KeyInvalid); docs/SPEC.md:1009 (CA-T21-02).

**Plano de conserto.** Criar em add_curseforge.rs pub(crate) fn forget_rejected() e chamá-la, só para SecretKind::Curseforge, em secrets_set e secrets_remove e em secrets_test quando o resultado for Valid. Ajustar o comentário do módulo. Não é preciso expiração por tempo na primeira versão.

**Teste que deve falhar antes do conserto.** Em commands/secrets.rs (tests): gravar uma chave de teste, marcá-la recusada, executar a parte testável de secrets_test com um testador que devolve Valid e exigir is_rejected falso; repetir gravando a mesma chave.

**Risco do conserto.** Muito baixo: se a chave for mesmo ruim, a próxima busca a marca de novo. Os testes compartilham a variável estática: usar chaves diferentes ou serializar.

### modrinth-curseforge-3: A maior parte do app cria o cliente da CurseForge com um cache em memória novo a cada chamada

- **Gravidade:** média · **Esforço:** M · **Categoria:** desempenho
- **Onde:** `apps/desktop/src-tauri/src/commands/inventory.rs:84`
- **Também em:** `apps/desktop/src-tauri/src/commands/diagnostics/input.rs:490`, `apps/desktop/src-tauri/src/commands/diagnostics/input.rs:645`, `apps/desktop/src-tauri/src/commands/diagnostics/mod.rs:314`, `apps/desktop/src-tauri/src/commands/inventory.rs:146`

**Resumo.** A cada teste ou verificação do pack, o Warden baixa de novo da CurseForge informações que acabou de baixar, o que acrescenta alguns segundos em packs com muitos mods dessa fonte.

**O defeito.** `inventory::curseforge()` não chama `with_cache`; o cache nasce vazio e morre com o comando, contra o contrato escrito em `with_cache`. Correção ao revisor: o diagnóstico não roda a cada mudança no pack; roda duas vezes por teste (rápida e final) e a cada 'Verificar'. Alguns usos devem continuar sem cache antigo: a verificação de atualizações pedida pelo usuário e as conferências de publicação e exportação.

**Quando acontece.** Pack com 200 mods da CurseForge: cada Testar pede duas vezes os 200 arquivos, os 200 projetos e as dependências que faltam (4 a 6 pedidos, cerca de 10 MB pela medição do revisor de 24,7 KB por projeto), algo como 1 a 5 s por teste conforme a conexão (estimativa). Testes seguidos repetem tudo. Medir com o contador `request_count()` e o tempo das etapas de verificação do teste.

**Prova.** apps/desktop/src-tauri/src/commands/inventory.rs:71-85 (cliente novo, sem `with_cache`). crates/warden-curseforge/src/client.rs:126 (cache novo por cliente) e 131-137 (contrato: um cache para a sessão inteira). apps/desktop/src-tauri/src/commands/add_curseforge.rs:51-73 (`shared_cache` só ali). apps/desktop/src-tauri/src/commands/diagnostics/input.rs:645-680 (arquivos e projetos em lote) e 489-506 (dependências, com outro cliente). apps/desktop/src-tauri/src/test_hooks/diagnostics.rs:76-96 (passagens Quick e Complete no mesmo teste). ADR-0042 e ARCHITECTURE.md:1080 permitem cache só em memória; ARCHITECTURE.md:1184 exige consulta sem cache ao publicar (parte da 1.2).

**Plano de conserto.** Guardar um `MemoryCache` no `AppState` (não num `static`, para não misturar testes que rodam no mesmo processo) e criar, ao lado de `inventory::curseforge()`, uma variante `curseforge_cached()` com `with_cache`. Usá-la em diagnostics/input.rs, diagnostics/mod.rs e `item_details`; fazer add_curseforge.rs usar o mesmo cache. Deixar updates.rs, publish.rs, export_formats.rs e prism.rs como estão. Limpar o cache quando a chave for trocada.

**Teste que deve falhar antes do conserto.** Em apps/desktop/src-tauri/src/commands/diagnostics/tests.rs, com a CurseForge simulada (`mezz_curseforge`): chamar `build_input` duas vezes para o mesmo pack e exigir um só `POST /v1/mods/files` e um só `POST /v1/mods` no servidor (hoje dois de cada).

**Risco do conserto.** Médio: dado de até 30 minutos (por exemplo, distribuição recém-bloqueada) no diagnóstico e nos detalhes. Por isso atualização, publicação e exportação ficam de fora. Mais projetos retidos na memória (o limite é de 4.096 por tabela; ver o achado 5).

### app-pack-10: Trocar a chave durante "Testar" pode gravar o resultado da chave antiga na nova

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** concorrencia
- **Onde:** `apps/desktop/src-tauri/src/commands/secrets.rs:205`
- **Também em:** `apps/desktop/src-tauri/src/commands/secrets.rs:178`, `apps/desktop/src-tauri/src/commands/secrets.rs:191`, `apps/desktop/src-tauri/src/key_checks.rs:102`

**Resumo.** Se a chave for trocada enquanto o teste da antiga ainda espera resposta, a chave nova pode aparecer como recusada, e o Sensor Sculk pula aquele provedor até um novo teste. É muito raro, porque a tela bloqueia os botões durante o teste e testa a chave nova assim que ela é salva.

**O defeito.** O registro do teste é guardado só pelo tipo da chave, sem conferir se a chave testada ainda é a guardada. A interface reduz muito a janela, mas não a fecha.

**Quando acontece.** O caminho descrito pelo revisor está bloqueado na tela: Substituir fica desabilitado durante o teste. Restam dois: (a) abrir Substituir, clicar em Testar todas (continua ativo) e salvar a chave nova; (b) clicar em Testar, sair da página, voltar (o estado do teste é perdido) e substituir. Salvar dispara um teste da chave nova, que normalmente corrige o registro. O erro só fica se a recusa da antiga chegar depois da resposta da nova, ou se o teste da nova falhar por internet.

**Prova.** secrets.rs:201-205 lê a chave, espera a rede e grava só com kind; secrets.rs:177-178 e 190-191 apenas limpam o registro; key_checks.rs:86-99 grava sem condição. Efeito: commands/ai_order.rs:57 pula o provedor recusado. Guardas parciais: KeyDetail.tsx (KeyActions) usa disabled={busy} em Substituir e Remover; onSaved chama onTest(kind). Furos: KeyDetail.tsx, showEditor = state === 'none' || editing mantém o editor aberto durante o teste; KeysPage.tsx:41-47 e o botão Testar todas não olham se o editor está aberto; useKeyTests.ts:30 guarda o estado testing só no componente.

**Plano de conserto.** Em key_checks.rs, manter em memória um contador por SecretKind sob o mesmo Mutex dos registros: clear() sempre o incrementa, mesmo sem registro para apagar (hoje retorna cedo), e um record_if(kind, outcome, geração) só grava se o contador não mudou. Em secrets_test, ler o contador antes de ler a chave e passá-lo a record_check. Não é preciso comparar nem guardar o valor da chave.

**Teste que deve falhar antes do conserto.** Em secrets.rs, extrair o corpo de secrets_test para uma função que receba &amp;AppState e usar um SecretTester que espera um sinal: iniciar o teste da chave A, gravar a chave B e limpar o registro, liberar A com KeyInvalid e exigir key_checks.get(kind) == None. Hoje volta Refused.

**Risco do conserto.** Baixo. Cuidado para o contador subir também quando não havia registro, e para o teste automático, que começa depois de salvar, continuar gravando.

### t-rede-5: Cada comando da CurseForge cria um cliente HTTP novo, sem reaproveitar conexão nem limite

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** desempenho
- **Onde:** `apps/desktop/src-tauri/src/commands/add_curseforge.rs:69`
- **Também em:** `apps/desktop/src-tauri/src/commands/inventory.rs:52`, `apps/desktop/src-tauri/src/commands/github.rs:107`, `apps/desktop/src-tauri/src/commands/prism.rs:35`, `apps/desktop/src-tauri/src/test_session.rs:1453`

**Resumo.** Cada busca ou detalhe da CurseForge abre uma conexão nova com o servidor, o que acrescenta uma fração de segundo a cada ação. Funciona, só é um pouco mais lento do que poderia.

**O defeito.** HttpClient::new é chamado a cada comando; cada instância tem o seu pool de conexões e o seu limitador. Não há keep-alive entre comandos, e o teto de 4 simultâneas e a pausa por 429 valem só dentro de cada comando. Criar o cliente da CurseForge na hora é decisão registrada por causa da chave; ela não exige recriar o HttpClient.

**Quando acontece.** Cada busca que não está no cache em memória refaz DNS, TCP e TLS: estimativa de 50 a 300 ms por comando, não medida. Dois comandos em paralelo podem passar de 4 pedidos simultâneos; não há indício de que isso provoque recusas no uso normal.

**Prova.** add_curseforge.rs:68-74 (HttpClient::new dentro de client(), chamado por search_source, ready_client e lookup_client); inventory.rs:51-53 e 71-83; warden-http/client.rs:42-46 (só os clones dividem conexões e limites) e 80-90 (limitador criado em cada instância). O comentário de add_curseforge.rs:47-48 justifica criar o cliente na hora só pela chave; as respostas já têm cache comum em memória (shared_cache), o que reduz o efeito. ARCHITECTURE linha 116 descreve um cliente HTTP único e a 1064 pede concorrência máxima de 4.

**Plano de conserto.** Guardar um HttpClient em AppState e cloná-lo em add_curseforge::client e inventory::http/curseforge; a chave continua lida a cada uso. Os demais comandos comuns (prism, test_session, modpacks) podem migrar depois. Manter separados os clientes com tempo-limite próprio (IA e, com o t-rede-1, GitHub). Medir antes e depois o tempo da segunda busca.

**Teste que deve falhar antes do conserto.** Nos testes de add_curseforge do warden-desktop, com um servidor HTTP/1.1 local que conta conexões TCP aceitas: dois pedidos diferentes feitos por clientes obtidos em duas chamadas devem usar uma conexão (hoje, duas).

**Risco do conserto.** Baixo a médio: um 429 ou uma operação longa passa a segurar os outros comandos da CurseForge, e downloads ocupam as mesmas vagas por servidor. Conexão ociosa derrubada pelo servidor já é tratada pelas novas tentativas dos pedidos idempotentes.

### f-adicionar-4: Cliente HTTP novo a cada operação da CurseForge

Mesmo defeito do achado t-rede-5, visto por outro revisor.

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** desempenho
- **Onde:** `apps/desktop/src-tauri/src/commands/add_curseforge.rs:69`
- **Também em:** `apps/desktop/src-tauri/src/commands/inventory.rs:51-54 e 82 (além do cliente HTTP, cria também um cache em memória vazio)`

**Resumo.** Cada busca ou prévia na CurseForge abre uma conexão nova em vez de aproveitar a anterior, o que acrescenta uma fração de segundo por ação. É uma economia pequena, quase imperceptível.

**O defeito.** `client()` cria um HttpClient por chamada, com conexões, TLS e limitador próprios; só o MemoryCache é compartilhado. Dentro de um mesmo comando as conexões são reaproveitadas, então o custo é de um aperto de mão TCP e TLS por comando (estimativa de 30 a 200 ms), em paralelo com o Modrinth na busca. Um 429 da CurseForge não é lembrado pelo comando seguinte, mas isso é raro no uso de uma pessoa. Gravidade ajustada de médio para baixo. Dos outros locais citados, add_link.rs:148 (um download avulso) e curseforge.rs:31 (teste da chave) são usos únicos, sem ganho relevante.

**Quando acontece.** O usuário digita, pagina e abre prévias: cada comando abre conexão nova com api.curseforge.com. Se um deles levar 429, o próximo pede de novo sem respeitar a espera, e o limite de 4 simultâneas vale por comando, não no app.

**Prova.** apps/desktop/src-tauri/src/commands/add_curseforge.rs:68-75 (HttpClient::new em client()), 152, 166-171 e 182-187 (chamado a cada uso); crates/warden-http/src/client.rs:71-90 (reqwest::Client e HostLimiter por instância); crates/warden-http/src/limiter.rs (blocked_until e semáforo dentro de cada limitador); contraste em apps/desktop/src-tauri/src/commands/modpacks.rs:38-46 (cliente estático que divide conexões e limites).

**Plano de conserto.** Criar um HttpClient estático (OnceLock) em add_curseforge.rs, como em modpacks.rs, e clonar em client(); usar o mesmo em inventory.rs::curseforge, com o shared_cache(). A chave continua lida do cofre a cada uso, então trocá-la segue valendo na hora.

**Teste que deve falhar antes do conserto.** Em add_curseforge.rs (testes), com um TcpListener local de conexão persistente e a base da CurseForge trocada: duas chamadas seguidas por clientes criados com client() devem usar uma única conexão. Hoje são duas.

**Risco do conserto.** Baixo. Um bloqueio por 429 passa a valer para todos os comandos da CurseForge, que é o comportamento desejado. Em testes com vários runtimes Tokio, um cliente estático pode guardar conexões de um runtime já encerrado: injetar o cliente nos testes.
