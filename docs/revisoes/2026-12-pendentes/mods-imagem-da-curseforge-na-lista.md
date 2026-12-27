<!-- gerado por gera-pendentes.py -->

# A lista de Mods mostra a imagem dos mods que vieram da CurseForge

- **Pacote:** `mods-imagem-da-curseforge-na-lista`
- **Gravidade mais alta:** média · **Achados:** 2 (gravidade: 1 média, 1 baixa)
- **Trabalho de conferir o conserto:** médio
- **Muda contrato** (comando, tipo do IPC ou formato em disco): sim. Regenerar o `bindings.ts`.
- **Depende de:** [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) (pendente), `mods-imagem-no-grafo-e-nas-atualizacoes` (já entrou), `configs-pessoal-so-no-que-da-para-desfazer` (já entrou)
- **Vem antes de:** [`adicionar-tela`](adicionar-tela.md), [`atualizacoes-alvo-certo`](atualizacoes-alvo-certo.md), [`rust-formatacao`](rust-formatacao.md)

## Nota de 27/12/2026, depois da 1.1.4

A instrução "NÃO crie o arquivo `docs/versoes/1.1.4.md`" valia enquanto a 1.1.4 era preparada. Agora a frase para quem usa vai nas notas da versão em que este conserto sair.

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/curseforge.rs`: o comando novo curseforge_icons, o corpo testável e os testes no fim
- `apps/desktop/src-tauri/src/commands/add_curseforge.rs`: só uma função pequena para lembrar a chave recusada (releia o arquivo: curseforge-chave-e-cliente o reescreve)
- `apps/desktop/src-tauri/src/lock_rule_tests/rules/no_network.rs`: a linha do comando novo, em ordem alfabética
- `apps/desktop/src/lib/ipc/bindings.ts`: regenerado
- `apps/desktop/src/features/pack-editor/icons.ts (novo)`: o hook que junta as imagens aos itens
- `apps/desktop/src/features/pack-editor/mods/ModsPage.tsx`: a chamada do hook em ModsList
- `apps/desktop/src/features/pack-editor/mods/ModsPage.test.tsx`: casos novos, no fim
- `apps/desktop/e2e/mock-server/curseforge.ts`: a imagem do "Mod Só da CurseForge"
- `apps/desktop/e2e/add-curseforge.e2e.ts`: a conferência da imagem no caso "voltar para Mods"
- `docs/SPEC.md`: a frase da T06 sobre a imagem (perto da linha 374)
- `docs/ARCHITECTURE.md`: §4.1 (comando novo) e §17.1

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

PEDIDO DO DONO com todas as letras. Comece lendo o relatório de curseforge-chave-e-cliente: ele leva a marca da chave recusada para o AppState e limpa o cache ao trocar a chave; o comando novo só herda isso. O cliente da CurseForge não guarda NADA em disco (ARCHITECTURE: "Sem persistência"): nem a imagem nem o endereço vão para arquivo. TRAVA: o comando não recebe o pack, usa a rede e NUNCA pega a trava (Rule::NoLock); a lista (inventory_list) não muda e não espera por ele. A falha da consulta não aparece para a pessoa: fica o desenho. Os outros testes de tela que usam o "Mod Só da CurseForge" (add-curseforge e discover) têm de continuar passando com a imagem nova. Depende de configs-pessoal-so-no-que-da-para-desfazer só por causa de no_network.rs (linhas diferentes da mesma tabela): se aquele atrasar, o orquestrador pode soltar esta dependência. Diga no relatório a frase para as notas da versão: com a chave salva, abrir a lista manda à CurseForge os números dos mods dela que há no pack.

## Achados

### pa-1: Mods da CurseForge na lista de Mods mostram o desenho gerado, não a imagem do mod

- **Gravidade:** média · **Esforço:** M · **Categoria:** ui
- **Onde:** `crates/warden-project/src/inventory.rs:464`
- **Também em:** `apps/desktop/src/features/pack-editor/mods/ModRow.tsx:91`, `apps/desktop/src-tauri/src/commands/curseforge.rs`, `apps/desktop/src-tauri/src/commands/add_curseforge.rs`, `apps/desktop/src-tauri/src/lock_rule_tests/rules/no_network.rs`, `apps/desktop/src/lib/ipc/bindings.ts`, `apps/desktop/src/features/pack-editor/icons.ts (novo)`, `apps/desktop/src/features/pack-editor/mods/ModsPage.tsx`, `apps/desktop/src/features/pack-editor/mods/ModsPage.test.tsx`, `apps/desktop/e2e/mock-server/curseforge.ts`, `apps/desktop/e2e/add-curseforge.e2e.ts`, `docs/SPEC.md`, `docs/ARCHITECTURE.md`

**Resumo.** Na lista de Mods, os mods que vieram da CurseForge aparecem com um desenho gerado em vez da imagem de verdade. Com a chave da CurseForge salva, a imagem passa a aparecer; a lista continua abrindo na hora e as imagens chegam em seguida.

**O defeito.** Mods da CurseForge na lista de Mods mostram o desenho gerado, não a imagem do mod

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

Lido no código de 5037aa18: enrich_inventory filtra source == Modrinth; inventory_list_impl (commands/inventory.rs:143-154) só chama o Modrinth. Nada na interface busca o logo da CurseForge para a lista. Confirmado nas notas da 1.1.3 (docs/versoes/1.1.3.md:15) e na SPEC T06 (docs/SPEC.md:374). Só leitura, nada executado.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido no código: enrich_inventory (crates/warden-project/src/inventory.rs) só trata itens do Modrinth; ModRow usa item.iconUrl; ready_client devolve None sem chave ou com chave recusada; remember_rejected é privada; icon_of e proxy_url existem. O limite da CurseForge (nada em disco) é respeitado: a resposta fica no cache em memória do cliente e a imagem passa pelo warden-img. Onde o plano fala em docs/versoes/1.1.4.md, NÃO crie o arquivo: ponha a frase no relatório.

**Quando acontece.** Pack com mods da CurseForge e a chave da CurseForge salva: a lista de Mods mostra o desenho gerado do nome em todos eles, embora os Detalhes do mesmo mod mostrem a imagem certa.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** DESENHO: um comando novo, separado da lista, que recebe os IDs dos projetos e NÃO recebe o pack. A lista (inventory_list) não muda em nada; as imagens chegam depois.

RUST

1. commands/curseforge.rs (arquivo fora da posse do pacote curseforge-chave-e-cliente; o build.rs registra o comando sozinho): `curseforge_icons(state, project_ids: Vec<String>) -> Result<Vec<CurseforgeIcon>, AppError>`, com `CurseforgeIcon { project_id: String, icon_url: String }` (Serialize, specta::Type, camelCase), e o corpo em `icons_impl(&AppState, &[String])` para os testes.

- converte os IDs para u64, ignorando os que não são número; lista vazia: devolve vazio;

- cliente por add_curseforge::ready_client(state) (já existe: chave lida na hora, None sem chave ou com chave recusada, cache só em memória comum à sessão). None: devolve lista vazia, sem erro e sem nenhum pedido;

- client.projects(&amp;ids, None): já deduplica, usa o cache em memória (30 min) e manda POST /mods em lotes de 500;

- endereço: warden_project::add::curseforge::icon_of(&amp;projeto) (thumbnail, senão url) passado por warden_discovery::images::proxy_url. O endereço já sai como warden-img://: a imagem é baixada pelo Rust, fica só na memória e vai com no-store. Além de cumprir os termos, isso deixa o E2E usar a imagem do servidor simulado. Sem logo, ou servidor fora da lista: o projeto fica de fora da resposta;

- erro da API volta como Err (a interface o ignora). Não devolver lista vazia em falha de rede: ficaria guardada como resposta boa até o fim da sessão. Sem log em nível de erro.

2. commands/add_curseforge.rs: função pequena pub(crate) para que uma chave recusada (Error::KeyInvalid) nesta chamada também seja lembrada (remember_rejected, hoje privada); sem isso, com chave recusada, cada abertura da lista faria um pedido inútil. ESTE É O PONTO DE CHOQUE com curseforge-chave-e-cliente.

3. lock_rule_tests/rules/no_network.rs, em ordem alfabética: ("curseforge_icons", Rule::NoLock("consulta os projetos na CurseForge pelos IDs; não recebe pack")). É a classificação certa: o comando usa rede e nunca pede a trava. NENHUMA mudança em como a trava do pack é pega, segurada ou solta. Não entra na lista de leitores sem trava da ADR-0078 §6, porque não lê o pack.

4. bindings.ts regenerado (cargo xtask bindings), no mesmo commit.

INTERFACE

5. pack-editor/icons.ts (novo): hook `useItemsWithIcons(packId, items)`.

- IDs: itens com source 'curseforge', state 'ok', iconUrl null e projectId; sem repetição e em ordem fixa;

- consulta com a chave [...queryKeys.pack(packId), 'curseforgeIcons', ...ids]. Começa por ['pack', ...] de propósito: salvar, trocar ou remover a chave da CurseForge já invalida ['pack'] (refreshPackSearches, features/settings/api.ts:62), e a imagem aparece sem reabrir o app. Não fica na área 'inventory', para não ser pedida de novo a cada mudança do pack;

- enabled só com pelo menos um ID; staleTime Infinity; refetchOnWindowFocus false; placeholderData = dado anterior (adicionar um mod muda a chave da consulta, e as imagens já à vista não podem piscar). O app já usa retry: false. isError nunca é mostrado;

- devolve, por useMemo, a mesma lista com iconUrl preenchido nos itens que têm imagem; os outros objetos continuam os mesmos, para o memo do ModRow não redesenhar tudo.

6. mods/ModsPage.tsx, em ModsList: `const items = useItemsWithIcons(packId, inventory.items)`. Lista e Detalhes passam a receber a imagem por aí, sem mudar ModRow nem HeadBlock.

DOCS: SPEC T06 (linha 374: tirar CurseForge do 'não tem a imagem', dizer 'só com a chave'); ARCHITECTURE §4.1 (linha 173, comando novo) e §17.1 (linha 1153); frase no relatório, para as notas da 1.1.4, dizendo que abrir a lista consulta a CurseForge quando há chave.

CHOQUE COM curseforge-chave-e-cliente: fazer DEPOIS dele. Ele reescreve client(), ready_client e a marca da chave recusada (leva para o AppState) e passa a limpar o cache ao trocar a chave. O comando novo só chama ready_client e herda isso. Também tocam bindings.ts: bisect-continuar-a-busca, packs-janela-nao-trava e app-abre-e-limpa-sobras (regenerar após o rebase, nunca juntar à mão).

**Teste que deve falhar antes do conserto.** O comando e o hook ainda não existem: os testes de Rust nascem com eles. O que falha HOJE é o de interface (a) e o de tela.

RUST (commands/curseforge.rs, wiremock com TestSessions::with_curseforge_base, como mezz_curseforge em diagnostics/tests.rs): (1) dois projetos com logo e um sem: um só POST /v1/mods, IDs sem repetir, dois endereços warden-img:// e nada para o sem logo; (2) sem chave: lista vazia e nenhum pedido; (3) 500: devolve erro; (4) 403: erro, e a segunda chamada não pede nada; (5) segunda chamada igual não repete o pedido: só dá para provar depois de curseforge-chave-e-cliente, porque hoje client() em cfg(test) não usa cache comum. E toda_operacao_tem_uma_regra, que reprova enquanto o comando não estiver na tabela.

INTERFACE (ModsPage.test.tsx, editorBackend): (a) item da CurseForge com curseforge_icons simulado: a linha passa a ter a imagem; (b) resposta presa (deferred): a lista aparece com o desenho antes dela; (c) erro: desenho, sem painel de erro nem aviso; (d) só itens do Modrinth: curseforge_icons não é chamado; (e) invalidar ['pack'] pede de novo.

TELA (add-curseforge.e2e.ts, no caso 'voltar para Mods mostra os itens da CurseForge na lista'): dar logo ao 'Mod Só da CurseForge' em e2e/mock-server/curseforge.ts (project() tem logo: null), servido em /curseforge-img/, e esperar na linha img com src warden-img e naturalWidth &gt; 0.

**Risco do conserto.** Baixo. A lista não depende da consulta nova. Pontos de atenção: a chave da consulta não pode ficar na área 'inventory'; trocar a chave da CurseForge tem de invalidar; dar logo ao mod simulado pode mudar os outros E2E que o usam (add-curseforge e discover: conferir). Privacidade: com chave, abrir a lista passa a mandar à CurseForge os IDs dos mods dela (já permitido pela SPEC, regra geral 8; dizer nas notas).

**De onde veio.** para-depois.md:72; pedido do dono 26/12 (parte 1) (item imagens-1 de pendentes/a/levantamento)

### pa-4: Nenhum teste de tela confere a imagem do mod na lista

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** teste
- **Onde:** `apps/desktop/e2e/add-curseforge.e2e.ts:389`
- **Também em:** `apps/desktop/e2e/mock-server/curseforge.ts:92`

**Resumo.** Nenhum teste automático abre o app de verdade e confere se a imagem do mod aparece na lista. Passa a haver um.

**O defeito.** Nenhum teste de tela confere a imagem do mod na lista

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

Lido: nenhum E2E procura .tile__image. A do Modrinth não dá para testar sem internet (o app só aceita https e o servidor simulado é http). A da CurseForge dá, porque o warden-img aceita o servidor simulado em build de debug (crates/warden-discovery/src/images.rs, fixture_origin); discover.e2e.ts:375 já faz isso com a galeria.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

É o teste de tela do pa-1: mesmo pacote.

**Quando acontece.** Uma mudança que quebre o caminho da imagem (protocolo warden-img, permissão do WebView) passa na CI, porque os testes de componente não carregam imagem de verdade.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** É o teste de tela de imagens-1; fazer junto, no mesmo pacote. curseforge.ts: logo com thumbnailUrl em /curseforge-img/ para o 'Mod Só da CurseForge'. project() não recebe a origem do servidor: preencher em withScreenshots, que já a recebe. add-curseforge.e2e.ts: esperar a imagem carregada na linha. O E2E do pack aberto continuar tentando o cdn.modrinth.com não reprova nada: sem rede aparece o desenho.

**Teste que deve falhar antes do conserto.** O próprio caso: hoje a linha do 'Mod Só da CurseForge' não tem imagem.

**Risco do conserto.** O logo muda o que os outros casos desses dois arquivos mostram (busca, prévia, dependências): conferir que nenhum conta imagens.

**De onde veio.** para-depois.md:74 (E2E) (item imagens-6 de pendentes/a/levantamento)
