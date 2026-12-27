<!-- gerado por gera-pendentes.py -->

# O fim do teste não fica parado esperando outra tarefa do pack

- **Pacote:** `fim-do-teste-sem-espera`
- **Gravidade mais alta:** média · **Achados:** 3 (gravidade: 1 média, 2 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) (pendente), [`diag-fabric-api-com-o-connector`](diag-fabric-api-com-o-connector.md) (pendente), [`diagnostico-mod-em-zip`](diagnostico-mod-em-zip.md) (pendente), [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md) (pendente), [`travou-causa-certa`](travou-causa-certa.md) (pendente), [`apagar-e-recriar-pack`](apagar-e-recriar-pack.md) (pendente), `app-scripts-servidor-local` (já entrou), `teste-config-desmarcada-na-1-1-2` (já entrou), `captura-arquivo-preso-nao-perde-a-lista` (já entrou), [`captura-descartar-diz-o-que-ficou`](captura-descartar-diz-o-que-ficou.md) (pendente)
- **Vem antes de:** [`docs-arquitetura`](docs-arquitetura.md), [`publicar-aviso-nao-testada`](publicar-aviso-nao-testada.md), [`rust-formatacao`](rust-formatacao.md), [`teste-tela-jogo-fechado`](teste-tela-jogo-fechado.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/test_hooks/diagnostics.rs`: pb-41: EM DESTAQUE: MUDA A ESPERA DA TRAVA. Um prazo único dividido por todos os ganchos (não 3 s para cada); vencido, vira aviso, a sessão é gravada e a…
- `apps/desktop/src-tauri/src/test_hooks/perf_profile.rs`: pb-41: EM DESTAQUE: MUDA A ESPERA DA TRAVA. Um prazo único dividido por todos os ganchos (não 3 s para cada); vencido, vira aviso, a sessão é gravada e a…
- `apps/desktop/src-tauri/src/commands/diagnostics/crash.rs`: pb-41: EM DESTAQUE: MUDA A ESPERA DA TRAVA. Um prazo único dividido por todos os ganchos (não 3 s para cada); vencido, vira aviso, a sessão é gravada e a…
- `apps/desktop/src-tauri/src/commands/diagnostics/input.rs`: pb-41: EM DESTAQUE: MUDA A ESPERA DA TRAVA. Um prazo único dividido por todos os ganchos (não 3 s para cada); vencido, vira aviso, a sessão é gravada e a…
- `apps/desktop/src-tauri/src/test_session/tests.rs`: pb-41: teste: Como escrita_presa_no_pack_nao_prende_o_fim_do_teste (test_session/tests.rs:347), mas com jogo que trava: hoje espera sem fim.; pb-43: teste: Não se aplica.
- `docs/decisions/0078-a-rede-nunca-segura-a-trava-do-pack.md`: pb-41: só o trecho deste assunto (rc3-9: ganchos do fim do teste esperam a trava do pack sem prazo); pb-42: só o trecho deste assunto (ADR-0078, leitor 24: o pior caso não cita os arquivos do pack que não são de…)
- `apps/desktop/src-tauri/src/test_hooks/capture.rs`: pb-41: a espera da captura (LOCK_WAIT) passa a usar o prazo único; pb-43: Corrigir os três comentários.
- `apps/desktop/src/features/test/steps.ts`: pb-43: Corrigir os três comentários.
- `docs/ARCHITECTURE.md`: só a linha do fim do teste, se ela citar a espera
- `apps/desktop/src-tauri/src/test_hooks/mod.rs`: pb-41: só o campo do prazo em ExitContext
- `apps/desktop/src-tauri/src/test_session.rs`: pb-41: só after_exit, onde o prazo nasce uma vez, antes do laço dos ganchos
- `apps/desktop/src-tauri/src/test_hooks/personal.rs`: pb-41: só a montagem de ExitContext no teste (perto da linha 193)
- `apps/desktop/src-tauri/src/commands/capture.rs`: pb-41: só as montagens de ExitContext nos testes (perto das linhas 473, 589 e 645)

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

EM DESTAQUE, TRAVA DO PACK: MUDA A ESPERA. Os ganchos do fim do teste passam a ter um prazo ÚNICO dividido por todos (a captura já tem LOCK_WAIT de 3 s); vencido, vira aviso, a sessão é gravada e a análise é refeita ao abrir o resultado. Onde a trava é segurada e solta não muda. Atualize a ADR-0078 (itens 6 e 12) no mesmo commit. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/test/steps.ts:60: comentário da etapa server. O prazo mora em ExitContext (test_hooks/mod.rs), num campo novo. Runner::after_exit (test_session.rs) o calcula UMA vez, antes do laço dos ganchos, e passa o mesmo a todos: é um instante final, não uma duração, para ninguém recomeçar a contagem. O campo novo quebra a compilação de quem monta ExitContext nos testes (test_hooks/personal.rs e commands/capture.rs): acerte só essas montagens. read_snapshot (input.rs) e diagnose_in (crash.rs) também são chamadas fora do fim do teste (console.rs, diagnostics/mod.rs e server_session.rs), que não estão na posse: não mude a assinatura delas, crie ao lado a versão com prazo. "Por que travou" do servidor (server_session.rs) continua esperando sem prazo: diga isso no relatório e na ADR-0078. PRAZO VENCIDO NÃO É DESISTÊNCIA CEGA: o prazo pode vencer por trabalho legítimo de um gancho anterior (o diagnóstico roda primeiro e lê os jars; a captura vem depois e pode gastar até 2 s relendo um arquivo preso; perf_profile é o último). Com o prazo já vencido, cada gancho ainda tenta a trava UMA vez, sem esperar, e só desiste se ela estiver ocupada (tokio::time::timeout_at com o instante já vencido faz isso, porque tenta a espera antes de olhar o relógio: confira). Teste obrigatório: prazo vencido e trava livre, e o gancho roda. A captura hoje espera 3 s quando há uma gravação em curso: diga no relatório quanto dessa espera sobra com o prazo único. No relatório, diga também que o resumo por mod do perfil de desempenho (perf_profile) NÃO é refeito ao abrir o resultado: sem o pack, ele sai só com os ids do spark.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): crash.rs depois de diag-fabric-api-com-o-connector, travou-causa-certa; input.rs depois de curseforge-chave-e-cliente, diagnostico-mod-em-zip, diagnostico-desligado-ou-sem-loja; test_session/tests.rs depois de apagar-e-recriar-pack e antes de publicar-aviso-nao-testada; steps.ts antes de teste-tela-jogo-fechado; test_session.rs depois de app-scripts-servidor-local, teste-config-desmarcada-na-1-1-2, apagar-e-recriar-pack e antes de publicar-aviso-nao-testada, teste-minecraft-fora-da-tabela; commands/capture.rs depois de captura-arquivo-preso-nao-perde-a-lista, captura-descartar-diz-o-que-ficou.

## Achados

### pb-41: rc3-9: ganchos do fim do teste esperam a trava do pack sem prazo

- **Gravidade:** média · **Esforço:** M · **Categoria:** desempenho
- **Onde:** `apps/desktop/src-tauri/src/test_hooks/diagnostics.rs:118; apps/desktop/src-tauri/src/commands/diagnostics/crash.rs:103; apps/desktop/src-tauri/src/test_hooks/perf_profile.rs:503; apps/desktop/src-tauri/src/commands/diagnostics/input.rs:173-181`
- **Também em:** `apps/desktop/src-tauri/src/commands/diagnostics/crash.rs:103`, `apps/desktop/src-tauri/src/test_hooks/perf_profile.rs:503`, `apps/desktop/src-tauri/src/commands/diagnostics/input.rs:173-181`, `apps/desktop/src-tauri/src/test_hooks/mod.rs (ExitContext)`, `apps/desktop/src-tauri/src/test_session.rs:1147 (after_exit)`

**Resumo.** Quando o jogo trava, o Warden pode ficar sem prazo esperando outra tarefa do mesmo pack terminar antes de mostrar o resultado do teste.

**O defeito.** rc3-9: ganchos do fim do teste esperam a trava do pack sem prazo. Onde: apps/desktop/src-tauri/src/test_hooks/diagnostics.rs:118; apps/desktop/src-tauri/src/commands/diagnostics/crash.rs:103; apps/desktop/src-tauri/src/test_hooks/perf_profile.rs:503; apps/desktop/src-tauri/src/commands/diagnostics/input.rs:173-181. Avisos do pacote: EM DESTAQUE, TRAVA DO PACK: MUDA A ESPERA. Os ganchos do fim do teste passam a ter um prazo ÚNICO dividido por todos (a captura já tem LOCK_WAIT de 3 s); vencido, vira aviso, a sessão é gravada e a análise é refeita ao abrir o resultado. Onde a trava é segurada e solta não muda. Atualize a ADR-0078 (itens 6 e 12) no mesmo commit. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/test/steps.ts:60: comentário da etapa server.

**Quando acontece.** O jogo trava enquanto outra gravação longa segura o pack: a tela fica presa em finalizando e, ao fechar o Warden, a sessão pode não ser gravada.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li read_snapshot (input.rs:173: read_for ou read sem prazo) e a chamada em crash.rs:103. | LEVANTAMENTO: Sim. A captura já tem prazo; estes não. Publicar já solta a trava na rede (bb44bb0e), então acontece menos. | Outra fonte (registro-20): Lido: read_snapshot espera locks.read_for sem limite; é chamado no fim do teste por crash.rs:103 (via test_hooks/diagnostics.rs) e test_hooks/perf_profile.rs:503. A captura já tem prazo de 3 s (test_hooks/capture.rs:26 e 87). ADR-0078, item 12, registra o limite. | Outra fonte (s5-10): Sim, por leitura. crash.rs:103 e test_hooks/perf_profile.rs:503 chamam read_snapshot, que espera locks.read_for sem limite; a captura já tem 3 s (test_hooks/capture.rs:87). ADR-0078, item 12. A publicação já não segura a trava durante a rede; sobra o packwiz refresh (até 120 s). | Outra fonte (soltos-8): Lido: os dois chamam read_snapshot -&gt; locks.read_for sem prazo; só a captura tem limite (LOCK_WAIT 3 s, test_hooks/capture.rs:26). A causa pior saiu: publicar solta a trava durante a rede. Sobram gravações longas de disco (o refresh vai a 120 s, e outra vez ao desfazer; ADR-0078, item 12). Mesmo item: pb-41, pb-41.

**Plano de conserto.** EM DESTAQUE: MUDA A ESPERA DA TRAVA. Um prazo único dividido por todos os ganchos (não 3 s para cada); vencido, vira aviso, a sessão é gravada e a análise é refeita ao abrir o resultado. Atualizar a ADR-0078 (itens 6 e 12). O prazo mora em ExitContext (test_hooks/mod.rs), num campo novo. Runner::after_exit (test_session.rs) o calcula UMA vez, antes do laço dos ganchos, e passa o mesmo a todos: é um instante final, não uma duração, para ninguém recomeçar a contagem.

**Teste que deve falhar antes do conserto.** Como escrita_presa_no_pack_nao_prende_o_fim_do_teste (test_session/tests.rs:347), mas com jogo que trava: hoje espera sem fim.

**Risco do conserto.** A análise pode faltar logo que o teste termina; o teste travamento_sem_analise_e_sem_a_instancia_usa_o_log_da_sessao mostra que ela é refeita.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-36 (&lt;registros da revisão&gt;/para-depois.md:54); registro-20 (docs/revisoes/2026-12-revisao-completa.md:208); s3-70 (pendentes/sobras-2612.md:1332); s5-10 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2182,2213,2220); soltos-8 (lista.py: rc3-9; acabamento/revisao-de-liberacao-113-resultado.json)

### pb-42: ADR-0078, leitor 24: o pior caso não cita os arquivos do pack que não são de texto

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** desempenho
- **Onde:** `docs/decisions/0078-a-rede-nunca-segura-a-trava-do-pack.md (item 6, leitor 24)`

**Resumo.** Um documento interno não conta um caso raro dessa mesma espera.

**O defeito.** ADR-0078, leitor 24: o pior caso não cita os arquivos do pack que não são de texto. Onde: docs/decisions/0078-a-rede-nunca-segura-a-trava-do-pack.md (item 6, leitor 24). Avisos do pacote: EM DESTAQUE, TRAVA DO PACK: MUDA A ESPERA. Os ganchos do fim do teste passam a ter um prazo ÚNICO dividido por todos (a captura já tem LOCK_WAIT de 3 s); vencido, vira aviso, a sessão é gravada e a análise é refeita ao abrir o resultado. Onde a trava é segurada e solta não muda. Atualize a ADR-0078 (itens 6 e 12) no mesmo commit. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/test/steps.ts:60: comentário da etapa server.

**Quando acontece.** Documento incompleto: com pack.toml ilegível e índice em subpasta, um arquivo binário do pack mudado no teste também teria o destino gravado sem a subpasta.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. A linha 24 fala só do options.txt que não veio do pack. Mas baseline.rs:557 só guarda em baseline.pack o que passa em keeps_text; os demais usam layout.index_dir em crates/warden-instance/src/capture.rs:439-445.

**Plano de conserto.** Trocar por: "o destino gravado para o options.txt que não veio do pack, e para os arquivos do pack que não são de texto, sai sem ela". Fazer junto do rc3-9.

**Teste que deve falhar antes do conserto.** Não há: é texto.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-16 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2209)

### pb-43: Três comentários velhos sobre a publicação e a cópia do pack

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** desempenho
- **Onde:** `apps/desktop/src-tauri/src/test_hooks/capture.rs:84; apps/desktop/src-tauri/src/test_session/tests.rs:340; apps/desktop/src/features/test/steps.ts:63-64`
- **Também em:** `apps/desktop/src-tauri/src/test_session/tests.rs:340`, `apps/desktop/src/features/test/steps.ts:63-64`

**Resumo.** Três comentários internos descrevem um comportamento que já mudou.

**O defeito.** Três comentários velhos sobre a publicação e a cópia do pack. Onde: apps/desktop/src-tauri/src/test_hooks/capture.rs:84; apps/desktop/src-tauri/src/test_session/tests.rs:340; apps/desktop/src/features/test/steps.ts:63-64. Avisos do pacote: EM DESTAQUE, TRAVA DO PACK: MUDA A ESPERA. Os ganchos do fim do teste passam a ter um prazo ÚNICO dividido por todos (a captura já tem LOCK_WAIT de 3 s); vencido, vira aviso, a sessão é gravada e a análise é refeita ao abrir o resultado. Onde a trava é segurada e solta não muda. Atualize a ADR-0078 (itens 6 e 12) no mesmo commit. DE CARONA (só comentário, no mesmo commit do achado mais próximo): features/test/steps.ts:60: comentário da etapa server.

**Quando acontece.** Sem efeito para a pessoa; engana quem mexe no código.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. | Outra fonte (s5-8): Ainda vale, só comentário de código. Trocar por "packwiz refresh" quando o rc3-9 mexer nesses arquivos.

**Plano de conserto.** Corrigir os três comentários.

**Teste que deve falhar antes do conserto.** Não se aplica.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-37 (&lt;registros da revisão&gt;/para-depois.md:55); s3-69 (pendentes/sobras-2612.md:1331); s5-8 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2180)
