<!-- gerado por gera-pendentes.py -->

# Cancelar uma importação para na hora, e nomes que o Windows não aceita não derrubam a importação

- **Pacote:** `importar-cancelar-e-nomes`
- **Gravidade mais alta:** média · **Achados:** 6 (gravidade: 1 média, 5 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`remover-e-lixeira`](remover-e-lixeira.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md), [`testes-rust-firmes`](testes-rust-firmes.md)

## O que o conserto pode alterar

- `crates/warden-import/src/archive.rs`: pb-126: teste: archive.rs: com o token já cancelado, entries_counting devolve erro sem percorrer a pasta (hoje devolve a contagem completa). import.rs…; pb-127: Passar o sinal de cancelamento às funções de archive.rs e conferi-lo a cada entrada e a cada bloco lido; curseforge.rs repassa o que já recebe para a…; pb-128: Em curseforge.rs, antes de chamar o packwiz: se alguma entrada sob overrides tem nome inválido (mesma função invalid_name, tornada pub(crate))…; pb-199: tirar is_junction
- `crates/warden-import/src/build.rs`: pb-126: Passar o CancellationToken de analyze para prism::analyze e curseforge::analyze_app, build::instance_entries, Source::entries_counting e Walk…; pb-128: Em curseforge.rs, antes de chamar o packwiz: se alguma entrada sob overrides tem nome inválido (mesma função invalid_name, tornada pub(crate))…
- `crates/warden-import/src/prism.rs`: pb-126: Passar o CancellationToken de analyze para prism::analyze e curseforge::analyze_app, build::instance_entries, Source::entries_counting e Walk…
- `crates/warden-import/src/curseforge.rs`: pb-126: Passar o CancellationToken de analyze para prism::analyze e curseforge::analyze_app, build::instance_entries, Source::entries_counting e Walk…; pb-127: Passar o sinal de cancelamento às funções de archive.rs e conferi-lo a cada entrada e a cada bloco lido; curseforge.rs repassa o que já recebe para a…; pb-128: Em curseforge.rs, antes de chamar o packwiz: se alguma entrada sob overrides tem nome inválido (mesma função invalid_name, tornada pub(crate))…
- `crates/warden-import/src/lib.rs`: pb-126: Passar o CancellationToken de analyze para prism::analyze e curseforge::analyze_app, build::instance_entries, Source::entries_counting e Walk…
- `crates/warden-import/tests/import.rs`: pb-126: teste: archive.rs: com o token já cancelado, entries_counting devolve erro sem percorrer a pasta (hoje devolve a contagem completa). import.rs…; pb-128: teste: Teste da função que prepara o zip: a cópia não contém a entrada inválida e o plano a mostra como invalidName. Um teste só do Windows com o…
- `apps/desktop/src-tauri/src/commands/import.rs`: pb-129: teste: Em commands/import.rs, no estilo do teste com Probe (perto da linha 590): registrar a thread em que o plano é solto depois de import_apply…; pb-130: Dar ao plano guardado um observador só de teste (cfg(test)) que registra a thread em que é solto, e testar import_discard e import_apply por ele.…
- `crates/warden-import/src/apply.rs`: só se a assinatura do cancelamento pedir

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

O caso do nome inválido no zip da CurseForge só se prova na CI do Windows com o packwiz de verdade. manifest.json tem de ir igual. Não ponha limite na contagem de mundos. O pb-199 é a mesma regra do pb-72 (remover-e-lixeira): se ele já entrou, faça igual; só se prova na CI do Windows.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): import.rs antes de testes-rust-firmes.

## Achados

### pb-126: A contagem de mundos e registros ao importar uma instância não para quando a pessoa desiste

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `crates/warden-import/src/archive.rs:646-661`

**Resumo.** Desistir de importar uma instância com muitos mundos não para a contagem.

**O defeito.** A contagem de mundos e registros ao importar uma instância não para quando a pessoa desiste. Onde: crates/warden-import/src/archive.rs:646-661. Avisos do pacote: O caso do nome inválido no zip da CurseForge só se prova na CI do Windows com o packwiz de verdade. manifest.json tem de ir igual. Não ponha limite na contagem de mundos. O pb-199 é a mesma regra do pb-72 (remover-e-lixeira): se ele já entrou, faça igual; só se prova na CI do Windows.

**Quando acontece.** Instância com 1 milhão de arquivos em saves: sair da página Importar deixa o disco ocupado até o fim da contagem, e a tarefa demora a sumir.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: Walk::count não recebe o token de cancelamento, e lib.rs:95-99 só o confere no fim. O app cancela a leitura quando a página fecha, mas a contagem segue. | Outra fonte (registro-36): Lido: Walk::count percorre tudo e não recebe token; a lista comum para em MAX_ENTRIES (200 mil).

**Plano de conserto.** Passar o CancellationToken de analyze para prism::analyze e curseforge::analyze_app, build::instance_entries, Source::entries_counting e Walk; conferir em visit e count a cada pasta e a cada 1.024 itens; cancelado devolve o mesmo erro interno "cancelado" de lib.rs:98. Não pôr limite na contagem: o número mostrado deixaria de ser verdadeiro.

**Teste que deve falhar antes do conserto.** archive.rs: com o token já cancelado, entries_counting devolve erro sem percorrer a pasta (hoje devolve a contagem completa). import.rs: cancelar durante a leitura de uma instância grande.

**Risco do conserto.** Mudança de assinatura interna em 5 arquivos; nenhum contrato do IPC.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-21 (para-depois.md:244); registro-36 (docs/revisoes/2026-12-revisao-completa.md:231); s3-103 (pendentes/sobras-2612.md:1494-1495)

### pb-127: Cancelar a leitura do zip na importação só vale ao fim do trecho

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** mods
- **Onde:** `crates/warden-import/src/archive.rs (open_zip, verify_sizes, entries, read)`

**Resumo.** Cancelar a leitura do zip só vale no fim do trecho.

**O defeito.** Cancelar a leitura do zip na importação só vale ao fim do trecho. Onde: crates/warden-import/src/archive.rs (open_zip, verify_sizes, entries, read). Avisos do pacote: O caso do nome inválido no zip da CurseForge só se prova na CI do Windows com o packwiz de verdade. manifest.json tem de ir igual. Não ponha limite na contagem de mundos. O pb-199 é a mesma regra do pb-72 (remover-e-lixeira): se ele já entrou, faça igual; só se prova na CI do Windows.

**Quando acontece.** Usuário abre um zip de vários GB e clica em Desistir durante a leitura: o app só para quando o trecho atual termina.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Passar o sinal de cancelamento às funções de archive.rs e conferi-lo a cada entrada e a cada bloco lido; curseforge.rs repassa o que já recebe para a rede. apply.rs já confere por arquivo.

**Teste que deve falhar antes do conserto.** Teste em warden-import: zip com muitas entradas e sinal acionado depois da primeira; hoje lê todas, depois para com CANCELLED.

**Risco do conserto.** Baixo: muda a assinatura interna de várias funções.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-8 (&lt;registros da revisão&gt;/para-depois.md:123); s3-101 (pendentes/sobras-2612.md:1481)

### pb-128: Zip da CurseForge com nome que o Windows não aceita pode falhar dentro do packwiz

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** mods
- **Onde:** `crates/warden-import/src/curseforge.rs:176-222`

**Resumo.** Um zip da CurseForge com nome que o Windows não aceita pode fazer a importação falhar sem explicação.

**O defeito.** Zip da CurseForge com nome que o Windows não aceita pode falhar dentro do packwiz. Onde: crates/warden-import/src/curseforge.rs:176-222. Avisos do pacote: O caso do nome inválido no zip da CurseForge só se prova na CI do Windows com o packwiz de verdade. manifest.json tem de ir igual. Não ponha limite na contagem de mundos. O pb-199 é a mesma regra do pb-72 (remover-e-lixeira): se ele já entrou, faça igual; só se prova na CI do Windows.

**Quando acontece.** No Windows, importar um zip feito no Linux com overrides/config/notas?.txt: o packwiz não consegue criar o arquivo e a importação inteira falha com "o packwiz não conseguiu ler o zip", em vez de deixar só aquele arquivo de fora, como já acontece com .mrpack e Prism.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o zip original vai inteiro para packwiz.curseforge_import, e o filtro de nomes (build.rs:186) só roda depois, sobre a cópia. A falha no Windows é inferência: ninguém a viu.

**Plano de conserto.** Em curseforge.rs, antes de chamar o packwiz: se alguma entrada sob overrides tem nome inválido (mesma função invalid_name, tornada pub(crate)), gravar no staging um zip sem essas entradas (copiando as outras sem recomprimir, com raw_copy_file) e passar esse zip. Depois, acrescentar as retiradas a "O que não entra" com o motivo invalidName. Sem nome inválido, nada muda e nenhum zip é copiado. Fazer em todos os sistemas, para o resultado ser o mesmo e o teste rodar no Linux. verify_sizes continua antes.

**Teste que deve falhar antes do conserto.** Teste da função que prepara o zip: a cópia não contém a entrada inválida e o plano a mostra como invalidName. Um teste só do Windows com o packwiz real: hoje deve falhar com CURSEFORGE_IMPORT_FAILED (a confirmar na CI do Windows, antes do conserto).

**Risco do conserto.** Zip copiado ocupa disco por um momento; fica no staging, que já é apagado. manifest.json tem de ir igual.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-19 (para-depois.md:242); s3-105 (pendentes/sobras-2612.md:1500)

### pb-129: Importar apaga a cópia temporária numa thread compartilhada do app

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src-tauri/src/commands/import.rs:265-312; crates/warden-import/src/model.rs:257`
- **Também em:** `crates/warden-import/src/model.rs:257`

**Resumo.** No fim da importação, apagar a cópia temporária pode atrasar outras partes do app.

**O defeito.** Importar apaga a cópia temporária numa thread compartilhada do app. Onde: apps/desktop/src-tauri/src/commands/import.rs:265-312; crates/warden-import/src/model.rs:257. Avisos do pacote: O caso do nome inválido no zip da CurseForge só se prova na CI do Windows com o packwiz de verdade. manifest.json tem de ir igual. Não ponha limite na contagem de mundos. O pb-199 é a mesma regra do pb-72 (remover-e-lixeira): se ele já entrou, faça igual; só se prova na CI do Windows.

**Quando acontece.** Ao fim da importação de um pack grande, a pasta temporária é apagada (ImportPlan::drop) numa thread do Tokio; enquanto isso, outras tarefas do app nessa thread esperam. Não é a thread da janela.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Em import_apply, tirar o plano do mapa e entregá-lo a release(...), que já existe (linha 325) e apaga em thread de bloqueio, inclusive no caminho de erro.

**Teste que deve falhar antes do conserto.** Em commands/import.rs, no estilo do teste com Probe (perto da linha 590): registrar a thread em que o plano é solto depois de import_apply; hoje é a do Tokio.

**Risco do conserto.** Baixo: a ordem entre publicar e apagar não muda.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-7 (&lt;registros da revisão&gt;/para-depois.md:123); s3-100 (pendentes/sobras-2612.md:1480)

### pb-130: O teste "descarte apaga fora da thread" não chama o comando que diz provar

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** mods
- **Onde:** `apps/desktop/src-tauri/src/commands/import.rs:589-603`

**Resumo.** Um teste automático diz provar esse apagamento e não prova.

**O defeito.** O teste "descarte apaga fora da thread" não chama o comando que diz provar. Onde: apps/desktop/src-tauri/src/commands/import.rs:589-603. Avisos do pacote: O caso do nome inválido no zip da CurseForge só se prova na CI do Windows com o packwiz de verdade. manifest.json tem de ir igual. Não ponha limite na contagem de mundos. O pb-199 é a mesma regra do pb-72 (remover-e-lixeira): se ele já entrou, faça igual; só se prova na CI do Windows.

**Quando acontece.** Alguém troca release(...) por drop(...) em import_discard: a interface volta a esperar o disco e nenhum teste reprova.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: descarte_apaga_fora_da_thread_que_pediu chama só release(Probe), e desistir_esquece_o_plano… passaria com drop direto.

**Plano de conserto.** Dar ao plano guardado um observador só de teste (cfg(test)) que registra a thread em que é solto, e testar import_discard e import_apply por ele. Fazer junto do pb-129, que mexe em import_apply e precisa do mesmo apoio.

**Teste que deve falhar antes do conserto.** Trocar release por drop dentro de import_discard tem de reprovar o teste novo; hoje nada reprova.

**Risco do conserto.** Mínimo; só teste.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s3-98 (pendentes/sobras-2612.md:1474-1475)

### pb-199: No Windows, pasta do OneDrive pode ser tratada como atalho ao importar uma instância

- **Gravidade:** média · **Esforço:** P · **Categoria:** dados
- **Onde:** `crates/warden-import/src/archive.rs:612 e 661-671`
- **Também em:** `crates/warden-import/src/archive.rs:661-671`

**Resumo.** Ao importar uma instância que está numa pasta do OneDrive, o Warden pode achar que a pasta é um atalho e deixar o conteúdo dela de fora.

**O defeito.** No Windows, pasta do OneDrive pode ser tratada como atalho ao importar. Onde: crates/warden-import/src/archive.rs:612 e 661-671. Avisos do pacote: O caso do nome inválido no zip da CurseForge só se prova na CI do Windows com o packwiz de verdade. manifest.json tem de ir igual. Não ponha limite na contagem de mundos. O pb-199 é a mesma regra do pb-72 (remover-e-lixeira): se ele já entrou, faça igual; só se prova na CI do Windows.

**Quando acontece.** Instância do Prism ou do app da CurseForge dentro da pasta Documentos sincronizada: as subpastas entram na lista como atalho e o conteúdo delas não é importado, com o motivo "atalho".

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: archive.rs:612 trata como EntryKind::Symlink tudo o que tem FILE_ATTRIBUTE_REPARSE_POINT (is_junction, linhas 661-671), igual ao pb-72. Que o OneDrive mostre esse atributo ao app é inferência.

**Plano de conserto.** Tirar is_junction e usar só file_type().is_symlink(), que no Rust já vale para link simbólico e junção. É a mesma regra do pb-72 (pacote remover-e-lixeira, na mesma frente e antes).

**Teste que deve falhar antes do conserto.** Teste cfg(windows) em archive.rs: junção continua como atalho. A decisão numa função pura, testada com o atributo sem ser link: hoje dá atalho, deve dar pasta.

**Risco do conserto.** Só se prova na CI do Windows. Uma junção de verdade tem de continuar fora da importação.

**De onde veio.** crítica do plano da onda4, 26/12/2026 (mesmo defeito do pb-72, num terceiro lugar)
