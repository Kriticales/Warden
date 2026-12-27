<!-- gerado por gera-pendentes.py -->

# A prévia de Publicar abre mais depressa em packs com muitos mods da CurseForge

- **Pacote:** `publicar-previa-mais-rapida`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `packs-janela-nao-trava` (já entrou), `export-copia-e-indice` (já entrou), `publicar-segredos-e-envio` (já entrou)
- **Vem antes de:** [`publicar-aviso-nao-testada`](publicar-aviso-nao-testada.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/publish.rs`: só o laço que procura no Modrinth os mods da CurseForge; testes no fim

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Primeiro meça o que o cache de packs-janela-nao-trava já resolveu: se a primeira abertura ficar aceitável, diga isso e não mude nada. `futures-util` não está nas dependências diretas do app: prefira tokio (JoinSet com um semáforo de 4) a pôr dependência nova. O resultado sai na mesma ordem e o limite de pedidos do Modrinth continua valendo. A consulta continua FORA da trava do pack, como hoje.

## Achados

### pa-41: A prévia de Publicar demora em packs com muitos mods da CurseForge

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** desempenho
- **Onde:** `apps/desktop/src-tauri/src/commands/publish.rs:405`

**Resumo.** A prévia de Publicar demora na primeira vez em packs com muitos mods da CurseForge, porque o Warden consulta um mod por vez. Passa a consultar alguns ao mesmo tempo.

**O defeito.** A prévia de Publicar demora em packs com muitos mods da CurseForge

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

O pacote packs-janela-nao-trava resolve a repetição (cache de 30 min em memória, app-configs-versoes-6), mas o plano dele diz "Não paralelizar": a primeira abertura continua consultando um mod por vez.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: o laço de swaps em publish.rs espera cada busca do Modrinth antes da próxima.

**Quando acontece.** 100 mods da CurseForge: a primeira prévia faz 100 procuras em fila.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** Depois do pacote: consultar com concorrência pequena (futures-util buffered(4), mantendo a ordem) sobre o mesmo cache, com o limite do cliente do Modrinth valendo.

**Teste que deve falhar antes do conserto.** Servidor simulado com 200 ms por resposta e 8 mods: medir pedidos simultâneos (pico &gt; 1) e mesma ordem do resultado. Hoje o pico é 1.

**Risco do conserto.** Limite de pedidos do Modrinth (o cliente já trata 429). Pode esperar se o cache bastar.

**De onde veio.** docs/versoes/1.1.3.md:221 (item notas-50 de pendentes/a/levantamento)
