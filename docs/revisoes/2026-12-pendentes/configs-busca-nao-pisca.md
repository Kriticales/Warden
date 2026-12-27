<!-- gerado por gera-pendentes.py -->

# A busca nas configs não apaga os resultados enquanto procura de novo

- **Pacote:** `configs-busca-nao-pisca`
- **Gravidade mais alta:** média · **Achados:** 1 (gravidade: 1 média)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** nada
- **Vem antes de:** [`configs-tela`](configs-tela.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/configs/search/api.ts`: a resposta cancelada em useConfigSearch
- `apps/desktop/src/features/configs/search/ConfigSearchResults.tsx`: o cálculo de `found`
- `apps/desktop/src/features/configs/search/ConfigSearch.test.tsx`: casos novos, no fim

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Só interface: nada em configs_search.rs nem no contrato. No máximo UMA repetição imediata por busca, senão a lista "Mudou do padrão" e o filtro por mod (duas buscas vivas do mesmo tipo) se cancelam em laço. Os resultados mantidos têm de ser da MESMA busca (mesma chave): nunca mostrar os da busca anterior como se fossem da nova. O teste de tela configs-busca.e2e.ts fica como está.

## Achados

### pa-7: Buscar em todas as configs: os resultados somem e voltam a "Buscando…" quando duas buscas se cruzam (defeito do app revelado pelo CA-T12-07)

- **Gravidade:** média · **Esforço:** P · **Categoria:** bug
- **Onde:** `apps/desktop/src/features/configs/search/ConfigSearchResults.tsx:189`
- **Também em:** `apps/desktop/src/features/configs/search/api.ts:82`, `apps/desktop/src-tauri/src/commands/configs_search.rs:156`, `apps/desktop/src/features/configs/search/ConfigSearch.test.tsx`

**Resumo.** Ao buscar em todas as configs, os resultados às vezes somem por meio segundo e a tela volta a dizer "Buscando…". Os resultados passam a ficar na tela até os novos chegarem.

**O defeito.** Buscar em todas as configs: os resultados somem e voltam a "Buscando…" quando duas buscas se cruzam (defeito do app revelado pelo CA-T12-07)

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

VALE, e é CORRIDA DO APP, não do teste. 3 falhas: 51759478020.1, 51840648202.2, 51890613238.1. Nas três, o log diz 'edição por fora apareceu na busca em 669/628/685 ms' (o título com 1 resultado apareceu) e, menos de 100 ms depois, a tela impressa no diagnóstico mostra o título 'Buscando…' com o campo ainda preenchido. Com a mesma busca já respondida, esse estado só existe se a resposta nova veio com cancelled=true (ConfigSearchResults:190). Mecanismo, lido no código: uma edição por fora gera dois avisos (config-index-changed e pack-changed), cada um relê a mesma busca; no Rust as duas chamadas são tarefas concorrentes e begin_search cancela 'a anterior' pela ordem em que chegam à trava, não pela ordem em que a tela pediu. Se a mais velha chega depois, ela cancela a mais nova; a tela já tinha descartado a mais velha e fica só com a cancelada, que apaga os resultados até a repetição de 500 ms (READING_POLL_MS). A inversão da ordem não foi vista em registro (o comando não registra), é a única explicação que o código deixa. O comentário do arquivo promete o contrário: 'a resposta anterior continua na tela até a nova chegar'.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: ConfigSearchResults.tsx:190 zera os resultados quando a resposta vem cancelada, e begin_search (configs_search.rs) cancela a busca que chegou antes, seja ela a mais nova ou não para a tela. A ordem invertida é inferência; o apagão com resposta cancelada é certo pelo código.

**Quando acontece.** A pessoa busca numa config e um arquivo muda por fora (ou o jogo grava): os resultados somem por até meio segundo e voltam. O mesmo pode acontecer digitando depressa. Um clique nesse instante se perde.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** Em search/api.ts, no queryFn: se a resposta vier cancelada e o `signal` do TanStack não estiver abortado (esta ainda é a busca que a tela quer), perguntar de novo uma vez na hora; a busca abandonada tem o signal abortado e não pergunta, então as duas não ficam se cancelando. Se vier cancelada outra vez, devolver os resultados que já estão no cache DESTA chave com cancelled=true (a repetição de 500 ms continua valendo). Em ConfigSearchResults.tsx, `found` passa a usar response.results mesmo com cancelled (o aria-busy já marca que há busca em andamento). Nada muda no Rust nem no contrato do IPC. O teste de tela fica como está: resultFiles() lido uma vez, logo depois do título, é uma conferência correta.

**Teste que deve falhar antes do conserto.** ConfigSearch.test.tsx: com resultados na tela, emitir config-index-changed e responder a busca seguinte com { results: null, cancelled: true }; o título com o total e os grupos têm de continuar. Hoje viram 'Buscando…'. Segundo caso: busca nova cancelada na primeira resposta e respondida na segunda aparece sem esperar 500 ms.

**Risco do conserto.** Baixo. Limitar a uma repetição imediata: com o filtro por mod e a lista "Mudou do padrão" abertos juntos há duas buscas vivas do mesmo tipo (SearchKind::Changed), que se cancelariam em laço. Não toca em wdio.conf.ts nem nos quatro testes dos PRs da CI.

**De onde veio.** docs/revisoes/2026-12-revisao-completa.md:274 (item instaveis-2 de pendentes/a/levantamento)
