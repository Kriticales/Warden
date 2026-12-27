<!-- gerado por gera-pendentes.py -->

# Salvar versão não perde as notas digitadas quando algo falha

- **Pacote:** `historico-tela`
- **Gravidade mais alta:** média · **Achados:** 5 (gravidade: 1 média, 4 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx`: pb-62: Mostrar o erro da prévia no lugar do formulário só quando não há preview.data. Com dados, manter SaveFields montado e mostrar o erro da prévia em…; pb-66: Em SaveVersionFlow, guardar se foi pedida final (as variáveis da mutation) e, com isFinal falso, mostrar em SavedNotice um Alert de aviso: a versão…
- `apps/desktop/src/features/versioning/versioning.test.tsx`: pb-62: teste: versioning.test.tsx: escrever notas, version_save devolver erro e version_save_preview falhar na releitura; as notas continuam no campo.; pb-66: teste: versioning.test.tsx: version_save pedido com markFinal e resposta isFinal false mostra o aviso; hoje não há nada.
- `crates/warden-versioning/src/restore.rs`: pb-63: teste: Em restore.rs, ao lado de voltar_entre_versoes_que_so_mudam_a_caixa_do_nome, com pasta.
- `apps/desktop/src-tauri/src/commands/versioning.rs`: pb-64: Pedir pack_root de novo depois de pegar a escrita. A forma de pegar a trava não muda, só o caminho usado dentro dela.; pb-65: Se client.failed_recently(), ir direto ao cache nas duas funções, como crates/warden-project/src/inventory.rs:531-547.
- `apps/desktop/src/i18n/pt-BR/versoes.ts`: pb-66: só as frases deste achado

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Na restauração com troca de maiúsculas em nome de pasta, desfazer tem de deixar tudo como estava (pasta com arquivo aberto falha no Windows). Só se prova na CI do Windows: diga no relatório. Em Salvar versão a forma de pegar a trava não muda, só o caminho usado dentro dela.

## Achados

### pb-62: Salvar versão: as notas digitadas se perdem se o salvamento e a releitura da prévia falharem

- **Gravidade:** média · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx:141-163`

**Resumo.** Se salvar a versão falha e a releitura também, as notas que você escreveu somem da tela.

**O defeito.** Salvar versão: as notas digitadas se perdem se o salvamento e a releitura da prévia falharem. Onde: apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx:141-163. Avisos do pacote: Na restauração com troca de maiúsculas em nome de pasta, desfazer tem de deixar tudo como estava (pasta com arquivo aberto falha no Windows). Só se prova na CI do Windows: diga no relatório. Em Salvar versão a forma de pegar a trava não muda, só o caminho usado dentro dela.

**Quando acontece.** A pasta do pack está num disco externo que cai, ou outro programa segura o .git: Salvar versão falha, a prévia relida falha pelo mesmo motivo, e as notas longas que a pessoa escreveu somem.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li SaveVersionDialog.tsx:141: preview.isError é testado antes de preview.data e troca o formulário pelo erro. | LEVANTAMENTO: Lido: SaveVersionForm testa preview.isError antes de olhar preview.data, e o formulário com as notas é desmontado. Depois de um salvamento que falha, tudo o que é do pack é relido (useCommandMutation, onSettled), inclusive a prévia.

**Plano de conserto.** Mostrar o erro da prévia no lugar do formulário só quando não há preview.data. Com dados, manter SaveFields montado e mostrar o erro da prévia em ErrorPanel compacto dentro do diálogo, com Tentar de novo.

**Teste que deve falhar antes do conserto.** versioning.test.tsx: escrever notas, version_save devolver erro e version_save_preview falhar na releitura; as notas continuam no campo. Hoje o campo some.

**Risco do conserto.** A prévia pode estar velha: Salvar já é conferido de novo no Rust.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-36 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2871,2875)

### pb-63: Voltar a uma versão em que só mudou a caixa do nome de uma pasta mantém o nome atual no Windows

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** ui
- **Onde:** `crates/warden-versioning/src/restore.rs:344 (plano em 222)`

**Resumo.** No Windows, voltar a uma versão em que só mudou maiúscula ou minúscula no nome de uma pasta não muda o nome.

**O defeito.** Voltar a uma versão em que só mudou a caixa do nome de uma pasta mantém o nome atual no Windows. Onde: crates/warden-versioning/src/restore.rs:344 (plano em 222). Avisos do pacote: Na restauração com troca de maiúsculas em nome de pasta, desfazer tem de deixar tudo como estava (pasta com arquivo aberto falha no Windows). Só se prova na CI do Windows: diga no relatório. Em Salvar versão a forma de pegar a trava não muda, só o caminho usado dentro dela.

**Quando acontece.** No Windows, a pasta Config virou config entre duas versões; ao voltar, create_dirs vê que a pasta "existe" e mantém o nome atual. A versão restaurada aparece logo com alterações não salvas.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Depois de aplicar, quando o nome no disco só difere na caixa, renomear a pasta em dois passos (nome temporário e depois o final), com o passo de desfazer correspondente.

**Teste que deve falhar antes do conserto.** Em restore.rs, ao lado de voltar_entre_versoes_que_so_mudam_a_caixa_do_nome, com pasta. Só falha antes no Windows (CI); no Linux os nomes são distintos.

**Risco do conserto.** Renomear pasta com arquivo aberto falha no Windows: precisa desfazer limpo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-24 (&lt;registros da revisão&gt;/para-depois.md:139); s6-100 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3172)

### pb-64: Salvar versão usa a pasta do pack pedida antes da consulta à Modrinth

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src-tauri/src/commands/versioning.rs:491-497`

**Resumo.** Se a pasta do pack muda de lugar no meio de Salvar versão, o Warden ainda usa o lugar antigo.

**O defeito.** Salvar versão usa a pasta do pack pedida antes da consulta à Modrinth. Onde: apps/desktop/src-tauri/src/commands/versioning.rs:491-497. Avisos do pacote: Na restauração com troca de maiúsculas em nome de pasta, desfazer tem de deixar tudo como estava (pasta com arquivo aberto falha no Windows). Só se prova na CI do Windows: diga no relatório. Em Salvar versão a forma de pegar a trava não muda, só o caminho usado dentro dela.

**Quando acontece.** A pessoa salva uma versão e, durante a consulta, muda a pasta do pack: a gravação vai para o caminho antigo.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. A ADR-0078 item 1 manda pedir de novo a cada trava. | Outra fonte (registro-18): Lido: pack_root na linha 491, rede em 494, write_for em 496, save_impl com a mesma root.

**Plano de conserto.** Pedir pack_root de novo depois de pegar a escrita. A forma de pegar a trava não muda, só o caminho usado dentro dela.

**Teste que deve falhar antes do conserto.** Mudar a pasta do pack durante a consulta simulada: hoje grava na antiga ou falha; deve gravar na nova.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-31 (&lt;registros da revisão&gt;/para-depois.md:49); registro-18 (docs/revisoes/2026-12-revisao-completa.md:206); s3-64 (pendentes/sobras-2612.md:1322-1323 e 1326)

### pb-65: Histórico sem internet repete as tentativas ao Modrinth a cada leitura

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src-tauri/src/commands/versioning.rs:147-203`

**Resumo.** Sem internet, o Histórico insiste no Modrinth a cada leitura e fica lento.

**O defeito.** Histórico sem internet repete as tentativas ao Modrinth a cada leitura. Onde: apps/desktop/src-tauri/src/commands/versioning.rs:147-203. Avisos do pacote: Na restauração com troca de maiúsculas em nome de pasta, desfazer tem de deixar tudo como estava (pasta com arquivo aberto falha no Windows). Só se prova na CI do Windows: diga no relatório. Em Salvar versão a forma de pegar a trava não muda, só o caminho usado dentro dela.

**Quando acontece.** Sem internet e com uma versão fora do cache, cada abertura do Histórico espera de novo a rodada de tentativas.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: as duas funções vão à rede e só leem o cache depois do erro.

**Plano de conserto.** Se client.failed_recently(), ir direto ao cache nas duas funções, como crates/warden-project/src/inventory.rs:531-547.

**Teste que deve falhar antes do conserto.** Servidor falso que falha: a segunda leitura no mesmo minuto não faz requisição; hoje faz.

**Risco do conserto.** No minuto depois de a internet voltar, uma versão pode aparecer pelo nome do arquivo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-30 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:295 (acab-modrinth-lista-sem-rede))

### pb-66: Salvar como versão final não avisa quando só a marca de final falhou

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `crates/warden-versioning/src/versions.rs:338-346; apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx:385-425`
- **Também em:** `apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx:385-425`

**Resumo.** Se a versão foi salva, mas a marca de "versão final" falhou, ninguém avisa.

**O defeito.** Salvar como versão final não avisa quando só a marca de final falhou. Onde: crates/warden-versioning/src/versions.rs:338-346; apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx:385-425. Avisos do pacote: Na restauração com troca de maiúsculas em nome de pasta, desfazer tem de deixar tudo como estava (pasta com arquivo aberto falha no Windows). Só se prova na CI do Windows: diga no relatório. Em Salvar versão a forma de pegar a trava não muda, só o caminho usado dentro dela.

**Quando acontece.** A pessoa marca "versão final" para publicar; a marca falha (arquivo do .git preso). O aviso diz que salvou, sem o botão Publicar, e ela não sabe por quê.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o Rust devolve is_final: false e só registra no log. A tela mostra "Versão X salva", igual a quem não pediu final.

**Plano de conserto.** Em SaveVersionFlow, guardar se foi pedida final (as variáveis da mutation) e, com isFinal falso, mostrar em SavedNotice um Alert de aviso: a versão foi salva, mas não ficou marcada como final; use Marcar como versão final no Histórico. Sem mudar o contrato.

**Teste que deve falhar antes do conserto.** versioning.test.tsx: version_save pedido com markFinal e resposta isFinal false mostra o aviso; hoje não há nada.

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-106 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3214,3219)
