<!-- gerado por gera-pendentes.py -->

# Colar um link da CurseForge não falha por causa de um nome estranho no índice

- **Pacote:** `packwiz-copia-de-trabalho`
- **Gravidade mais alta:** baixa · **Achados:** 3 (gravidade: 3 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `app-abre-e-limpa-sobras` (já entrou)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-packwiz-cli/src/staging.rs`: pb-108: Tratar io::ErrorKind::InvalidFilename como arquivo ausente, junto de NotFound e NotADirectory.; pb-109: Em for_add, quando o pack.toml é legível e o caminho do índice não passa em check_relative_path, recusar com erro claro em vez de copiar o pack…; pb-110: Ajustar o comentário para "Cancelado antes da cópia"; se for simples, acrescentar um caso que cancela depois do primeiro arquivo.
- `crates/warden-project/tests/add_curseforge.rs`: pb-110: teste: Com o caso novo: tirar a conferência do laço de for_add tem de reprovar.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Todos num arquivo só. Entre depois de app-abre-e-limpa-sobras.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): staging.rs depois de app-abre-e-limpa-sobras.

## Achados

### pb-108: No Windows, um nome proibido no índice impede colar link da CurseForge

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `crates/warden-packwiz-cli/src/staging.rs:213-221`

**Resumo.** No Windows, um nome proibido no índice do pack impede adicionar mod por link da CurseForge.

**O defeito.** No Windows, um nome proibido no índice impede colar link da CurseForge. Onde: crates/warden-packwiz-cli/src/staging.rs:213-221. Avisos do pacote: Todos num arquivo só. Entre depois de app-abre-e-limpa-sobras.

**Quando acontece.** O index.toml lista um arquivo com caractere que o Windows não aceita (pack feito no Linux). Colar um link de arquivo da CurseForge falha com erro de leitura, sem relação com o que a pessoa fez.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Tratar io::ErrorKind::InvalidFilename como arquivo ausente, junto de NotFound e NotADirectory.

**Teste que deve falhar antes do conserto.** Índice com um nome de mais de 255 bytes, que dá InvalidFilename também no Linux: a cópia tem de terminar. Hoje dá erro.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-114 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2018-2019)

### pb-109: Pack com caminho absoluto no índice faz o packwiz regravar um arquivo fora da cópia

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `crates/warden-packwiz-cli/src/staging.rs:62-68,153,198-202; apps/desktop/src-tauri/src/commands/add_curseforge.rs:230-252`
- **Também em:** `apps/desktop/src-tauri/src/commands/add_curseforge.rs:230-252`

**Resumo.** Num pack com um caminho errado no índice, a ferramenta packwiz pode regravar um arquivo fora da cópia de trabalho.

**O defeito.** Pack com caminho absoluto no índice faz o packwiz regravar um arquivo fora da cópia. Onde: crates/warden-packwiz-cli/src/staging.rs:62-68,153,198-202; apps/desktop/src-tauri/src/commands/add_curseforge.rs:230-252. Avisos do pacote: Todos num arquivo só. Entre depois de app-abre-e-limpa-sobras.

**Quando acontece.** Um pack recebido de outra pessoa aponta [index] file para um caminho absoluto. Ao colar um link de arquivo da CurseForge, o packwiz roda "numa cópia", mas lê e regrava o arquivo de fora.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, por leitura: find_file recusa o caminho, files_for_add devolve None e for_add cai na cópia inteira. O pack abre mesmo assim, porque read_pack guarda o erro do índice sem falhar. Não foi executado com o packwiz real.

**Plano de conserto.** Em for_add, quando o pack.toml é legível e o caminho do índice não passa em check_relative_path, recusar com erro claro em vez de copiar o pack inteiro. Conferir no mesmo pacote os outros comandos que rodam o packwiz na pasta do pack.

**Teste que deve falhar antes do conserto.** for_add com index.file absoluto devolve erro e nada é copiado. Hoje copia tudo e segue.

**Risco do conserto.** Baixo: nenhum pack válido usa caminho absoluto.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-120 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2028)

### pb-110: Teste do cancelamento diz cobrir a cópia em andamento, e só cobre antes dela

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `crates/warden-project/tests/add_curseforge.rs:1670; crates/warden-packwiz-cli/src/staging.rs:450`
- **Também em:** `crates/warden-packwiz-cli/src/staging.rs:450`

**Resumo.** Um teste automático diz cobrir o cancelamento no meio da cópia e só cobre antes dela.

**O defeito.** Teste do cancelamento diz cobrir a cópia em andamento, e só cobre antes dela. Onde: crates/warden-project/tests/add_curseforge.rs:1670; crates/warden-packwiz-cli/src/staging.rs:450. Avisos do pacote: Todos num arquivo só. Entre depois de app-abre-e-limpa-sobras.

**Quando acontece.** Se a conferência entre arquivos sumir, cancelar no meio de uma cópia grande para de funcionar e nenhum teste acusa.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Ajustar o comentário para "Cancelado antes da cópia"; se for simples, acrescentar um caso que cancela depois do primeiro arquivo.

**Teste que deve falhar antes do conserto.** Com o caso novo: tirar a conferência do laço de for_add tem de reprovar.

**Risco do conserto.** Nenhum: só teste.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-115 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2020-2021)
