<!-- gerado por gera-pendentes.py -->

# Digitar o nome na importação não engasga, e o erro some quando você corrige

- **Pacote:** `importar-tela`
- **Gravidade mais alta:** baixa · **Achados:** 5 (gravidade: 5 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `app-abre-e-limpa-sobras` (já entrou), `packs-janela-nao-trava` (já entrou), [`app-fechar-espera-criar-pack`](app-fechar-espera-criar-pack.md) (pendente), [`apagar-e-recriar-pack`](apagar-e-recriar-pack.md) (pendente), [`java-escolha-e-download`](java-escolha-e-download.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/packs.rs`: pb-131: O pacote packs-janela-nao-trava mexe em outros comandos de packs.rs e não neste: fazer depois dele.
- `apps/desktop/src/features/packs/import/ImportPage.tsx`: pb-131: Tornar pack_create_check assíncrono com spawn_blocking e usar na ImportPage o mesmo atraso de 250 ms do NameStep (useDebounced); canImport só vale…; pb-132: Chamar apply.reset() quando o nome ou o destino mudam.
- `apps/desktop/src/features/packs/import/ImportPage.test.tsx`: pb-131: teste: ImportPage.test.tsx: digitar 10 letras e contar as chamadas a pack_create_check (hoje 10, depois 1), e o botão Importar desligado até a…; pb-132: teste: ImportPage.test.tsx: recusar, trocar o nome, esperar que o erro suma; hoje fica.; pb-133: teste: ImportPage.test.tsx: o texto do painel cita "nome que o Windows não aceita".; pb-134: teste: É cobertura: apagar a chave invalidName de importar.ts tem de reprovar o teste novo.; pb-135: teste: O próprio teste, com a resposta da lista chegando antes da conferência: hoje reprova, depois passa.
- `apps/desktop/src/i18n/pt-BR/importar.ts`: pb-133: só as frases deste achado
- `docs/SPEC.md`: pb-133: só o trecho deste assunto ("O que não entra no pack" e a SPEC T24 não citam os nomes que o Windows não…)

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

commands/packs.rs: só pack_create_check.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): packs.rs depois de app-abre-e-limpa-sobras, packs-janela-nao-trava, app-fechar-espera-criar-pack, apagar-e-recriar-pack, java-escolha-e-download; ImportPage.tsx depois de app-abre-e-limpa-sobras; ImportPage.test.tsx depois de app-abre-e-limpa-sobras.

## Achados

### pb-131: Digitar o nome na importação confere o disco a cada tecla, na thread da janela

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src-tauri/src/commands/packs.rs:118; apps/desktop/src/features/packs/import/ImportPage.tsx:201; crates/warden-project/src/registry.rs:143,312`
- **Também em:** `apps/desktop/src/features/packs/import/ImportPage.tsx:201`, `crates/warden-project/src/registry.rs:143,312`

**Resumo.** Digitar o nome do pack na importação confere o disco a cada letra e pode engasgar a janela.

**O defeito.** Digitar o nome na importação confere o disco a cada tecla, na thread da janela. Onde: apps/desktop/src-tauri/src/commands/packs.rs:118; apps/desktop/src/features/packs/import/ImportPage.tsx:201; crates/warden-project/src/registry.rs:143,312. Avisos do pacote: commands/packs.rs: só pack_create_check.

**Quando acontece.** Usuário com muitos packs (ou um deles em disco lento) digita o nome do pack importado: cada tecla chama pack_create_check, síncrono, que resolve o caminho de todos os packs; a digitação engasga.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. packs-janela-nao-trava cobre pack_hygiene_scan, pack_import_preview e pack_relocate, não pack_create_check. | Outra fonte (registro-35): Lido: comando síncrono; new_pack_destination chama ensure_path_free (registry.rs:143), que resolve o caminho de cada pack da lista. O pacote packs-janela-nao-trava lista pack_hygiene_scan, pack_import_preview e pack_relocate, e não este comando.

**Plano de conserto.** Tornar pack_create_check assíncrono com spawn_blocking e usar na ImportPage o mesmo atraso de 250 ms do NameStep (useDebounced); canImport só vale quando o valor conferido é igual ao digitado. O pacote packs-janela-nao-trava mexe em outros comandos de packs.rs e não neste: fazer depois dele.

**Teste que deve falhar antes do conserto.** ImportPage.test.tsx: digitar 10 letras e contar as chamadas a pack_create_check (hoje 10, depois 1), e o botão Importar desligado até a conferência do último valor.

**Risco do conserto.** Baixo: o botão Importar demora até 250 ms para ligar.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-4 (&lt;registros da revisão&gt;/para-depois.md:120); registro-35 (docs/revisoes/2026-12-revisao-completa.md:230); s3-107 (pendentes/sobras-2612.md:1512-1513)

### pb-132: Erro de uma importação recusada continua no campo depois de corrigir o nome

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/packs/import/ImportPage.tsx:206`

**Resumo.** O erro de nome repetido continua na tela depois de você corrigir o nome.

**O defeito.** Erro de uma importação recusada continua no campo depois de corrigir o nome. Onde: apps/desktop/src/features/packs/import/ImportPage.tsx:206. Avisos do pacote: commands/packs.rs: só pack_create_check.

**Quando acontece.** A importação é recusada (pasta já existe); o usuário troca o nome por um livre e o erro antigo continua no campo até clicar em Importar de novo.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Chamar apply.reset() quando o nome ou o destino mudam.

**Teste que deve falhar antes do conserto.** ImportPage.test.tsx: recusar, trocar o nome, esperar que o erro suma; hoje fica.

**Risco do conserto.** Nenhum relevante.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-5 (&lt;registros da revisão&gt;/para-depois.md:121); s3-109 (pendentes/sobras-2612.md:1519)

### pb-133: "O que não entra no pack" e a SPEC T24 não citam os nomes que o Windows não aceita

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/i18n/pt-BR/importar.ts:106-107; docs/SPEC.md (T24, Resumo da conversão)`
- **Também em:** `docs/SPEC.md (T24, Resumo da conversão)`

**Resumo.** "O que não entra no pack" não cita os nomes que o Windows não aceita.

**O defeito.** "O que não entra no pack" e a SPEC T24 não citam os nomes que o Windows não aceita. Onde: apps/desktop/src/i18n/pt-BR/importar.ts:106-107; docs/SPEC.md (T24, Resumo da conversão). Avisos do pacote: commands/packs.rs: só pack_create_check.

**Quando acontece.** Importar um pack com mods/ruim?.jar: o painel lista o mod sob um texto que o chama de lixo.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o texto fala só de execução, outros launchers e lixo da higiene. O motivo de cada item já está certo (importar.ts:119). | Outra fonte (registro-40): Lido: lixo.texto não cita; o motivo invalidName existe na linha 121. SPEC T24 (1074) também não.

**Plano de conserto.** Texto novo: "Dados de execução, arquivos de outros launchers, lixo encontrado pela verificação de higiene e arquivos com nome que o Windows não aceita. Os itens desconhecidos podem entrar, se você marcar." Acrescentar o mesmo na lista "não entram" da SPEC T24.

**Teste que deve falhar antes do conserto.** ImportPage.test.tsx: o texto do painel cita "nome que o Windows não aceita". Pode ir junto com o teste do pb-134.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-20 (para-depois.md:243); registro-40 (docs/revisoes/2026-12-revisao-completa.md:238); s3-104 (pendentes/sobras-2612.md:1496-1497 e 1501)

### pb-134: O motivo "nome que o Windows não aceita" não tem teste de tela

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/packs/import/ImportPage.test.tsx`

**Resumo.** Esse motivo não tem teste automático de tela.

**O defeito.** O motivo "nome que o Windows não aceita" não tem teste de tela. Onde: apps/desktop/src/features/packs/import/ImportPage.test.tsx. Avisos do pacote: commands/packs.rs: só pack_create_check.

**Quando acontece.** Se a chave do texto for renomeada, a tela mostra a chave crua e nenhum teste percebe.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): git grep de invalidName: só aparece em importar.ts, bindings.ts e nos testes do Rust. Nenhum teste da interface.

**Plano de conserto.** Acrescentar ao teste da página um item excluído com motivo invalidName e canInclude falso, e conferir o texto e a ausência da caixa de marcar.

**Teste que deve falhar antes do conserto.** É cobertura: apagar a chave invalidName de importar.ts tem de reprovar o teste novo.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-23 (para-depois.md:245 (segunda frase)); s3-106 (pendentes/sobras-2612.md:1502)

### pb-135: Teste de tela da importação confere um sinal passageiro e pode falhar à toa

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/packs/import/ImportPage.test.tsx:165 (conferência perto da linha 213)`

**Resumo.** Um teste automático da importação pode reprovar à toa.

**O defeito.** Teste de tela da importação confere um sinal passageiro e pode falhar à toa. Onde: apps/desktop/src/features/packs/import/ImportPage.test.tsx:165 (conferência perto da linha 213). Avisos do pacote: commands/packs.rs: só pack_create_check.

**Quando acontece.** O teste "importa com nome, itens marcados e abre o pack em Mods" olha isInvalidated da lista de packs. Se a lista for buscada de novo antes da conferência, o sinal já foi limpo e o teste reprova sem defeito do app. A causa é inferência por leitura; a falha foi vista uma vez.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Conferir a chamada (espião em queryClient.invalidateQueries com a chave da lista) ou que a lista foi pedida de novo, em vez do sinal passageiro. Não é um dos instáveis das linhas 193-196; se o leitor de instáveis também o trouxe, é um item só.

**Teste que deve falhar antes do conserto.** O próprio teste, com a resposta da lista chegando antes da conferência: hoje reprova, depois passa.

**Risco do conserto.** Nenhum para o app; a conferência continua com a mesma força.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-3 (&lt;registros da revisão&gt;/para-depois.md:119); s3-99 (pendentes/sobras-2612.md:1478)
