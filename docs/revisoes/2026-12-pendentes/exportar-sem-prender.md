<!-- gerado por gera-pendentes.py -->

# Exportar um pack grande não deixa o resto do app esperando

- **Pacote:** `exportar-sem-prender`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `export-copia-e-indice` (já entrou), `export-zip-e-prism` (já entrou), `servidor-mundo-e-mods-manuais` (já entrou)
- **Vem antes de:** [`export-sem-carregar-tudo-na-memoria`](export-sem-carregar-tudo-na-memoria.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-export/src/native.rs`: pb-76: Em native.rs, levar para tokio::task::spawn_blocking os três trechos de disco de prepare_stage (ler e gravar o staging; ler de novo e conferir; os…; pb-77: Preservar o warden_project::Error como origem e convertê-lo no comando com from_domain. Fazer DEPOIS do pacote pendente export-copia-e-indice, que…
- `crates/warden-export/src/prism/mod.rs`: pb-76: O mesmo nas etapas de disco de prism/mod.rs e server_pack/mod.rs.
- `crates/warden-export/src/server_pack/mod.rs`: pb-76: O mesmo nas etapas de disco de prism/mod.rs e server_pack/mod.rs.
- `apps/desktop/src-tauri/src/commands/export.rs`: pb-77: Preservar o warden_project::Error como origem e convertê-lo no comando com from_domain. Fazer DEPOIS do pacote pendente export-copia-e-indice, que…
- `crates/warden-export/src/formats/mod.rs`: só se as etapas de disco passarem por ele
- `crates/warden-export/tests/native_conformance.rs`: casos novos, no fim

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

EM DESTAQUE, TRAVA DO PACK: MUDA ATÉ QUANDO ELA FICA SEGURADA. A guarda passa a viver até o bloco de disco terminar, mesmo que a pessoa cancele (spawn_blocking continua se a espera for abandonada); onde ela é pega não muda. Se não der para garantir isso, pare e relate. Rode a medida de desempenho antes e depois.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): native.rs depois de export-copia-e-indice, export-zip-e-prism e antes de export-sem-carregar-tudo-na-memoria; prism/mod.rs depois de export-zip-e-prism e antes de export-sem-carregar-tudo-na-memoria; server_pack/mod.rs depois de export-zip-e-prism, servidor-mundo-e-mods-manuais e antes de export-sem-carregar-tudo-na-memoria; formats/mod.rs depois de export-copia-e-indice e antes de export-sem-carregar-tudo-na-memoria; native_conformance.rs depois de export-copia-e-indice e antes de export-sem-carregar-tudo-na-memoria.

## Achados

### pb-76: export-9: leitura, cópia e zip das exportações ocupam as threads do Tokio

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** desempenho
- **Onde:** `crates/warden-export/src/native.rs:416`

**Resumo.** Enquanto exporta um pack grande, o Warden ocupa as mesmas linhas de trabalho que o resto do app usa, e outras ações podem travar um pouco.

**O defeito.** export-9: leitura, cópia e zip das exportações ocupam as threads do Tokio. Onde: crates/warden-export/src/native.rs:416. Avisos do pacote: EM DESTAQUE, TRAVA DO PACK: MUDA ATÉ QUANDO ELA FICA SEGURADA. A guarda passa a viver até o bloco de disco terminar, mesmo que a pessoa cancele (spawn_blocking continua se a espera for abandonada); onde ela é pega não muda. Se não der para garantir isso, pare e relate. Rode a medida de desempenho antes e depois.

**Quando acontece.** Exportar um pack grande ocupa por segundos uma thread do Tokio; outros comandos assíncronos podem atrasar (inferência; o efeito não foi medido).

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: prepare_stage (416) chama indexed_files, fs::write por arquivo e snapshot direto na função async; não há spawn_blocking em crates/warden-export/src. Os pacotes export-copia-e-indice e export-zip-e-prism dizem com todas as letras que não põem spawn_blocking (export-9 fica de fora). | Outra fonte (soltos-2): Lido: nenhum spawn_blocking em crates/warden-export/src. prepare_stage (416) lê (429, 444), copia (430-439) e faz dois snapshots (446, 452) direto na async; export chama write_folder/write_zip (524-525). O mesmo em stage_*/finish_* de formats (176, 195), prism (517, 534) e server_pack (667, 697, collect_jars em 991) e nas análises. Nenhum dos dois pacotes de exportação o inclui. Mesmo item: pb-76.

**Plano de conserto.** DEPOIS de export-copia-e-indice e export-zip-e-prism. Em native.rs, levar para tokio::task::spawn_blocking os três trechos de disco de prepare_stage (ler e gravar o staging; ler de novo e conferir; os dois snapshots) e a gravação final; o packwiz.refresh continua async. O mesmo nas etapas de disco de prism/mod.rs e server_pack/mod.rs. O bloco precisa do CancellationToken, conferido por arquivo, e quem chama espera o bloco terminar antes de devolver, senão ele continuaria escrevendo na pasta temporária já apagada.

**Teste que deve falhar antes do conserto.** Teste em runtime current_thread: enquanto a exportação prepara o staging, um temporizador de 10 ms na mesma runtime tem de andar; hoje só anda no fim. Mais um: cancelar no meio não deixa escrita depois do retorno.

**Risco do conserto.** spawn_blocking continua se a espera for abandonada. EM DESTAQUE: não muda onde a trava do pack é pega ou solta, mas a guarda tem de seguir viva até o bloco acabar nos trechos que leem o pack.

**De onde veio.** levantamento dos pendentes de 26/12/2026: registro-1 (docs/revisoes/2026-12-revisao-completa.md:182); soltos-2 (lista.py: export-9)

### pb-77: Exportar: exclude_from_pack perde o erro do packwiz

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** desempenho
- **Onde:** `crates/warden-export/src/native.rs:202, 401-403; apps/desktop/src-tauri/src/commands/export.rs:66-82`
- **Também em:** `apps/desktop/src-tauri/src/commands/export.rs:66-82`

**Resumo.** Se o packwiz falha durante a exportação, aparece um erro interno no lugar da explicação dele.

**O defeito.** Exportar: exclude_from_pack perde o erro do packwiz. Onde: crates/warden-export/src/native.rs:202, 401-403; apps/desktop/src-tauri/src/commands/export.rs:66-82. Avisos do pacote: EM DESTAQUE, TRAVA DO PACK: MUDA ATÉ QUANDO ELA FICA SEGURADA. A guarda passa a viver até o bloco de disco terminar, mesmo que a pessoa cancele (spawn_blocking continua se a espera for abandonada); onde ela é pega não muda. Se não der para garantir isso, pare e relate. Rode a medida de desempenho antes e depois.

**Quando acontece.** Ao deixar um arquivo de fora da exportação, o packwiz falha; a pessoa vê erro interno em vez da causa.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. O erro vira interno.

**Plano de conserto.** Preservar o warden_project::Error como origem e convertê-lo no comando com from_domain. Fazer DEPOIS do pacote pendente export-copia-e-indice, que mexe no mesmo arquivo e não cobre isto.

**Teste que deve falhar antes do conserto.** Com o packwiz falso falhando, o código do erro deve ser o do packwiz; hoje é o interno.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-23 (&lt;registros da revisão&gt;/para-depois.md:40); pdB-25 (&lt;registros da revisão&gt;/para-depois.md:140); s4-140 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2105-2106)
