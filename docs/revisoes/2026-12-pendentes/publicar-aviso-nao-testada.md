<!-- gerado por gera-pendentes.py -->

# Publicar avisa "versão não testada" também nos packs que guardam menos dados no índice

- **Pacote:** `publicar-aviso-nao-testada`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `app-scripts-servidor-local` (já entrou), `packs-janela-nao-trava` (já entrou), `ia-ids-sem-nomes` (já entrou), `export-copia-e-indice` (já entrou), `ia-endereco-depois-do-forge` (já entrou), `teste-config-desmarcada-na-1-1-2` (já entrou), [`publicar-previa-mais-rapida`](publicar-previa-mais-rapida.md) (pendente), [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md) (pendente), `publicar-segredos-e-envio` (já entrou), [`apagar-e-recriar-pack`](apagar-e-recriar-pack.md) (pendente), [`ia-leitura-completa`](ia-leitura-completa.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md), [`teste-minecraft-fora-da-tabela`](teste-minecraft-fora-da-tabela.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/publish.rs`: pb-85: Usar a mesma função nos dois lados: test_session.rs, ao registrar a sessão (com a trava de leitura já segurada), e tested_tree_hash em publish.rs…
- `apps/desktop/src-tauri/src/test_session.rs`: pb-85: Usar a mesma função nos dois lados: test_session.rs, ao registrar a sessão (com a trava de leitura já segurada), e tested_tree_hash em publish.rs…
- `apps/desktop/src-tauri/src/test_session/records.rs`: pb-85: Depois do pacote. Nesses packs, o hash da árvore soma o SHA-256 do conteúdo de cada arquivo interno citado no índice. Usar a mesma função nos dois…
- `apps/desktop/src-tauri/src/test_session/tests.rs`: pb-85: teste: commands/publish.rs, tests: pack com no-internal-hashes e uma sessão concluída, editar só o conteúdo de uma config e salvar: a prévia de…
- `apps/desktop/src-tauri/src/ai_tools/perf.rs`: pb-85: Nos outros packs o hash não muda. ai_tools/perf.rs e ai_tools/initial.rs também usam o hash e precisam continuar comparando igual.
- `apps/desktop/src-tauri/src/ai_tools/initial.rs`: pb-85: Nos outros packs o hash não muda. ai_tools/perf.rs e ai_tools/initial.rs também usam o hash e precisam continuar comparando igual.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Depende do que export-copia-e-indice fizer em UntestedCheck: leia o relatório dele antes. A leitura extra acontece com a trava de leitura já segurada, sem rede; a trava não muda. Sessões antigas desses packs contam como não testadas uma vez: diga no relatório.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): commands/publish.rs depois de packs-janela-nao-trava, export-copia-e-indice, publicar-previa-mais-rapida, publicar-segredos-e-envio; test_session.rs depois de app-scripts-servidor-local, teste-config-desmarcada-na-1-1-2, apagar-e-recriar-pack, fim-do-teste-sem-espera e antes de teste-minecraft-fora-da-tabela; test_session/tests.rs depois de fim-do-teste-sem-espera, apagar-e-recriar-pack; initial.rs depois de ia-ids-sem-nomes, ia-endereco-depois-do-forge, ia-leitura-completa.

## Achados

### pb-85: Em pack com no-internal-hashes, publicar pode deixar de avisar "versão não testada" depois de uma edição

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/commands/publish.rs:607-637; apps/desktop/src-tauri/src/test_session.rs:1474`
- **Também em:** `apps/desktop/src-tauri/src/test_session.rs:1474`

**Resumo.** Em alguns packs, mudar o conteúdo de uma config depois do teste não faz o Warden avisar que a versão publicada não foi testada.

**O defeito.** Em pack com no-internal-hashes, publicar pode deixar de avisar "versão não testada" depois de uma edição. Onde: apps/desktop/src-tauri/src/commands/publish.rs:607-637; apps/desktop/src-tauri/src/test_session.rs:1474. Avisos do pacote: Depende do que export-copia-e-indice fizer em UntestedCheck: leia o relatório dele antes. A leitura extra acontece com a trava de leitura já segurada, sem rede; a trava não muda. Sessões antigas desses packs contam como não testadas uma vez: diga no relatório.

**Quando acontece.** Pack com no-internal-hashes = true, testado uma vez. O autor muda uma config, salva a versão e publica sem testar: o Warden não avisa, porque o hash é igual ao do teste antigo.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o hash do Testar sai só do pack.toml e do índice, e nesses packs o índice não guarda o hash dos arquivos internos. Hoje esses packs nem publicam (export-2). O pacote pendente os faz publicar e compara com o mesmo hash (li o código dele no GitHub), então o caso passa a existir quando ele entrar. O pacote não cobre este item: é a parte que sobra.

**Plano de conserto.** Depois do pacote. Nesses packs, o hash da árvore soma o SHA-256 do conteúdo de cada arquivo interno citado no índice. Usar a mesma função nos dois lados: test_session.rs, ao registrar a sessão (com a trava de leitura já segurada), e tested_tree_hash em publish.rs, lendo da versão salva. Nos outros packs o hash não muda. ai_tools/perf.rs e ai_tools/initial.rs também usam o hash e precisam continuar comparando igual.

**Teste que deve falhar antes do conserto.** commands/publish.rs, tests: pack com no-internal-hashes e uma sessão concluída, editar só o conteúdo de uma config e salvar: a prévia de publicar traz Untested; com o pacote pendente, não traz.

**Risco do conserto.** Sessões antigas desses packs contam como não testadas uma vez. Ler os arquivos internos leva algum tempo em pack grande.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s3-132 (pendentes/sobras-2612.md:1272)
