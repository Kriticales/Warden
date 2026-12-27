<!-- gerado por gera-pendentes.py -->

# A tela volta a se atualizar quando a pasta do pack reaparece, e o grafo não mostra dado velho

- **Pacote:** `ui-pasta-que-volta-e-grafo-atual`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** [`moldura-e-avisos`](moldura-e-avisos.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/pack-editor/watch.ts`: pb-163: usePackWatch recebe se a pasta está sumida e religa o vigia quando ela deixa de estar
- `apps/desktop/src/features/pack-editor/watch.test.tsx`: pb-163: caso da pasta que volta
- `apps/desktop/src/features/pack-editor/layout/PackLayout.tsx`: pb-163: só o argumento de usePackWatch
- `apps/desktop/src/lib/ipc/query-client.ts`: pb-164: incluir a consulta que já tem dado, está sendo lida e não tem tela (data === undefined || !query.isActive())
- `apps/desktop/src/lib/ipc/query.test.tsx`: pb-164: caso novo, no fim
- `docs/decisions/0150-aviso-durante-a-primeira-leitura.md`: pb-164: só o trecho deste assunto

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Dois assuntos pequenos do mesmo tipo: a tela mostrando dado velho. Não religue o vigia em repetição enquanto a pasta falta. O segundo muda quando uma consulta é relida: acerte o comentário e a ADR-0150 no mesmo commit, e confira que não aumenta a leitura das telas abertas. Só interface: nada de Rust.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): PackLayout.tsx depois de moldura-e-avisos.

## Achados

### pb-163: Tela aberta com a pasta sumida não percebe mudanças quando a pasta volta

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/pack-editor/watch.ts:35-48; apps/desktop/src/features/pack-editor/layout/PackLayout.tsx:54; apps/desktop/src-tauri/src/commands/watch.rs:20`
- **Também em:** `apps/desktop/src/features/pack-editor/layout/PackLayout.tsx:54`, `apps/desktop/src-tauri/src/commands/watch.rs:20`

**Resumo.** Se a pasta do pack some e volta, a tela aberta não percebe mais mudanças.

**O defeito.** Tela aberta com a pasta sumida não percebe mudanças quando a pasta volta. Onde: apps/desktop/src/features/pack-editor/watch.ts:35-48; apps/desktop/src/features/pack-editor/layout/PackLayout.tsx:54; apps/desktop/src-tauri/src/commands/watch.rs:20. Avisos do pacote: Dois assuntos pequenos do mesmo tipo: a tela mostrando dado velho. Não religue o vigia em repetição enquanto a pasta falta. O segundo muda quando uma consulta é relida: acerte o comentário e a ADR-0150 no mesmo commit, e confira que não aumenta a leitura das telas abertas. Só interface: nada de Rust.

**Quando acontece.** O pack está num disco desconectado e a tela dele é aberta. O disco volta, e as mudanças feitas fora do Warden não aparecem até sair do pack e entrar de novo.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Passar a usePackWatch se a pasta está sumida e religar o vigia quando ela deixa de estar.

**Teste que deve falhar antes do conserto.** No teste do vigia: estado de pasta sumida e depois presente; packWatchStart é chamado de novo. Hoje é chamado uma vez só.

**Risco do conserto.** Não religar em repetição enquanto a pasta falta.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-148 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2125-2126)

### pb-164: Dado velho no grafo quando o pack muda enquanto ele relê e a tela está fechada

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/lib/ipc/query-client.ts:33-35`

**Resumo.** O grafo pode mostrar dado velho quando o pack muda enquanto ele relê.

**O defeito.** Dado velho no grafo quando o pack muda enquanto ele relê e a tela está fechada. Onde: apps/desktop/src/lib/ipc/query-client.ts:33-35. Avisos do pacote: Dois assuntos pequenos do mesmo tipo: a tela mostrando dado velho. Não religue o vigia em repetição enquanto a pasta falta. O segundo muda quando uma consulta é relida: acerte o comentário e a ADR-0150 no mesmo commit, e confira que não aumenta a leitura das telas abertas. Só interface: nada de Rust.

**Quando acontece.** O grafo está relendo, a pessoa sai da tela, o pack muda e ela volta em menos de 30 s: vê o grafo de antes.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: firstReads só pega consulta sem dado (data === undefined).

**Plano de conserto.** Incluir a consulta que já tem dado, está sendo lida e não tem tela: data === undefined || !query.isActive(). Acertar o comentário e a ADR-0150.

**Teste que deve falhar antes do conserto.** Como o teste da tela fechada, mas na segunda leitura e com staleTime de 30 s: hoje a consulta termina como válida.

**Risco do conserto.** Uma releitura a mais ao reabrir.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-13 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:7 (acab-aviso-perdido-na-primeira-leitura))
