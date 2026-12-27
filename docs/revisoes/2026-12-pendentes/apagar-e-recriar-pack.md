<!-- gerado por gera-pendentes.py -->

# Apagar o pack ou recriar a instância não passa por cima de um teste em andamento nem de um mundo que não pôde ser lido

- **Pacote:** `apagar-e-recriar-pack`
- **Gravidade mais alta:** média · **Achados:** 4 (gravidade: 2 médias, 2 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `app-abre-e-limpa-sobras` (já entrou), `app-scripts-servidor-local` (já entrou), `packs-janela-nao-trava` (já entrou), `teste-config-desmarcada-na-1-1-2` (já entrou), `teste-mundos-e-capturas-de-tela` (já entrou), [`app-fechar-espera-criar-pack`](app-fechar-espera-criar-pack.md) (pendente)
- **Vem antes de:** [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md), [`importar-tela`](importar-tela.md), [`java-escolha-e-download`](java-escolha-e-download.md), [`publicar-aviso-nao-testada`](publicar-aviso-nao-testada.md), [`rust-formatacao`](rust-formatacao.md), [`teste-minecraft-fora-da-tabela`](teste-minecraft-fora-da-tabela.md)

## Nota de 27/12/2026, depois da 1.1.4

O achado `pb-9` não se confirmou quando foi relido no código da 1.1.4 (veja a nota nele). O título e as notas deste pacote ainda contam com ele, e o plano do `pb-8` usa a reserva que ele criaria: reveja os dois antes de começar.

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/packs.rs`: pb-8: Chamar state.tests.ensure_closed(pack_id) antes de pegar a trava e de novo depois, como recreate_impl em commands/pack_meta.rs. A forma de pegar a…
- `apps/desktop/src-tauri/src/test_session.rs`: pb-8: teste: Iniciar um teste (begin) e chamar trash_impl: hoje apaga; deve dar GAME_ALREADY_RUNNING e a pasta ficar.; pb-9: Em test_session.rs, uma reserva da instância por pack no mesmo Mutex do "um jogo por vez": reserve_instance(pack) falha com GAME_ALREADY_RUNNING se…
- `apps/desktop/src-tauri/src/test_session/tests.rs`: pb-9: teste: test_session/tests.rs: com a reserva viva, begin do mesmo pack é recusado e o de outro pack passa. pack_meta.rs: instance_recreate segura a…
- `apps/desktop/src-tauri/src/commands/pack_meta.rs`: pb-9: teste: test_session/tests.rs: com a reserva viva, begin do mesmo pack é recusado e o de outro pack passa. pack_meta.rs: instance_recreate segura a…; pb-10: teste: Em pack_meta.rs: com uma pasta de server/ sem permissão de leitura (Linux), has_test_worlds devolve verdadeiro; e o mesmo para saves/.; pb-11: teste: Em pack_meta.rs: remoção que falha no meio (pasta sem permissão, no Linux, ou função de apagar injetada) deixa recreated.json gravado.
- `apps/desktop/src-tauri/src/commands/test.rs`: pb-9: teste: test_session/tests.rs: com a reserva viva, begin do mesmo pack é recusado e o de outro pack passa. pack_meta.rs: instance_recreate segura a…

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

A trava do pack continua pega e solta nos mesmos pontos: o que entra é a conferência "há jogo aberto?" (ensure_closed) e uma reserva da instância no mesmo Mutex do "um jogo por vez". Um teste com permissão de pasta não vale como root: diga isso nele ou use um arquivo no lugar da pasta. Faça a reserva (pb-9) antes do pb-8: recriar, apagar mundos E apagar o pack a seguram durante toda a remoção.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): packs.rs depois de app-abre-e-limpa-sobras, packs-janela-nao-trava, app-fechar-espera-criar-pack e antes de java-escolha-e-download, importar-tela; test_session.rs depois de app-scripts-servidor-local, teste-config-desmarcada-na-1-1-2 e antes de fim-do-teste-sem-espera, publicar-aviso-nao-testada, teste-minecraft-fora-da-tabela; test_session/tests.rs antes de fim-do-teste-sem-espera, publicar-aviso-nao-testada; pack_meta.rs depois de teste-mundos-e-capturas-de-tela; test.rs depois de teste-mundos-e-capturas-de-tela.

## Achados

### pb-8: Apagar o pack não confere se há teste em andamento

- **Gravidade:** média · **Esforço:** P · **Categoria:** dados
- **Onde:** `apps/desktop/src-tauri/src/commands/packs.rs:287-299; apps/desktop/src-tauri/src/test_session.rs:309`
- **Também em:** `apps/desktop/src-tauri/src/test_session.rs:309`

**Resumo.** Dá para mandar o pack para a Lixeira enquanto um teste dele está rodando ou se preparando.

**O defeito.** Apagar o pack não confere se há teste em andamento. Onde: apps/desktop/src-tauri/src/commands/packs.rs:287-299; apps/desktop/src-tauri/src/test_session.rs:309. Avisos do pacote: A trava do pack continua pega e solta nos mesmos pontos: o que entra é a conferência "há jogo aberto?" (ensure_closed) e uma reserva da instância no mesmo Mutex do "um jogo por vez". Um teste com permissão de pasta não vale como root: diga isso nele ou use um arquivo no lugar da pasta. Faça a reserva (pb-9) antes do pb-8: recriar, apagar mundos E apagar o pack a seguram durante toda a remoção.

**Quando acontece.** A pessoa clica em Testar, os mods começam a baixar (a trava do pack fica solta) e ela apaga o pack: a pasta vai para a Lixeira e o teste segue sobre uma pasta que não existe.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li trash_impl (packs.rs:287): pega publishing e write e chama trash_pack_with; nenhum ensure_closed. recreate_impl (pack_meta.rs:198) faz a conferência duas vezes. | LEVANTAMENTO: Sim. trash_impl não chama ensure_closed.

**Plano de conserto.** Chamar state.tests.ensure_closed(pack_id) antes de pegar a trava e de novo depois, como recreate_impl em commands/pack_meta.rs. Com a reserva da instância do pb-9 pronta, trash_impl também a segura: ela entra no lugar da segunda conferência, com a trava já na mão, e vive até o pack ter ido para a Lixeira; sem ela, um teste iniciado entre a segunda conferência e a remoção ainda passaria. A forma de pegar a trava não muda.

**Teste que deve falhar antes do conserto.** Iniciar um teste (begin) e chamar trash_impl: hoje apaga; deve dar GAME_ALREADY_RUNNING e a pasta ficar. E begin chamado de dentro da Lixeira simulada (no meio da remoção) tem de ser recusado.

**Risco do conserto.** Baixo. A mensagem de erro já existe.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-10 (&lt;registros da revisão&gt;/para-depois.md:21)

### pb-9: Um teste iniciado enquanto a instância está sendo recriada não é barrado e perde arquivos

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** dados
- **Onde:** `apps/desktop/src-tauri/src/commands/pack_meta.rs:197`

**Reconferido em 27/12/2026.** Lendo o código da 1.1.4 (commit `755e71b9`), o defeito não se confirmou. `Runner::run` (`apps/desktop/src-tauri/src/test_session.rs`) começa esperando a trava de leitura do pack, e entre o registro do teste (`begin`) e essa espera nada é gravado na instância. `recreate_impl` (`apps/desktop/src-tauri/src/commands/pack_meta.rs`) e `delete_worlds_impl` (`apps/desktop/src-tauri/src/commands/test.rs`) seguram a trava de escrita durante toda a remoção e conferem se há teste registrado antes e depois de pegá-la. Nas duas ordens nada se perde: ou o teste espera a remoção terminar, ou a remoção é recusada. Ninguém executou. Antes de gastar tempo aqui, escreva o teste: se ele passar sem conserto, descarte o achado.

**Resumo.** Se você clica em Testar enquanto o Warden ainda está recriando a instância, o teste começa e perde arquivos no meio.

**O defeito.** Um teste iniciado enquanto a instância está sendo recriada não é barrado e perde arquivos. Onde: apps/desktop/src-tauri/src/commands/pack_meta.rs:197. Avisos do pacote: A trava do pack continua pega e solta nos mesmos pontos: o que entra é a conferência "há jogo aberto?" (ensure_closed) e uma reserva da instância no mesmo Mutex do "um jogo por vez". Um teste com permissão de pasta não vale como root: diga isso nele ou use um arquivo no lugar da pasta. Faça a reserva (pb-9) antes do pb-8: recriar, apagar mundos E apagar o pack a seguram durante toda a remoção.

**Quando acontece.** A pessoa confirma Recriar instância num pack com muitos arquivos (a remoção leva segundos) e clica em Testar. A preparação começa e o que ela já gravou na instância é apagado, ou a remoção falha com arquivo em uso no Windows.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale em parte: recreate_impl (pack_meta.rs:197) e delete_worlds_impl (test.rs:274) agora pegam a trava de escrita e conferem de novo, mas TestSessions::begin (test_session.rs:327) não sabe da remoção, e o teste grava na instância antes da cópia que espera a trava.

**Plano de conserto.** Em test_session.rs, uma reserva da instância por pack no mesmo Mutex do "um jogo por vez": reserve_instance(pack) falha com GAME_ALREADY_RUNNING se há teste do pack, e begin recusa enquanto há reserva daquele pack. recreate_impl, delete_worlds_impl e trash_impl (pb-8) seguram a reserva durante a remoção. A trava do pack continua pega e solta nos mesmos pontos.

**Teste que deve falhar antes do conserto.** test_session/tests.rs: com a reserva viva, begin do mesmo pack é recusado e o de outro pack passa. pack_meta.rs: instance_recreate segura a reserva. Hoje begin passa.

**Risco do conserto.** Médio-baixo: a frase do erro diz "jogo aberto"; conferir se serve ou usar uma frase existente. O pb-8 (apagar o pack com teste aberto) usa a mesma peça: fazer juntos.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-27 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:648)

### pb-10: Recriar instância pode apagar um mundo sem perguntar quando a pasta não pôde ser lida

- **Gravidade:** média · **Esforço:** P · **Categoria:** dados
- **Onde:** `apps/desktop/src-tauri/src/commands/pack_meta.rs:306-314`

**Resumo.** Ao recriar a instância, se a pasta dos mundos não puder ser lida naquele instante, o Warden conclui que não há mundos e não pergunta se quer mantê-los.

**O defeito.** Recriar instância pode apagar um mundo sem perguntar quando a pasta não pôde ser lida. Onde: apps/desktop/src-tauri/src/commands/pack_meta.rs:306-314. Avisos do pacote: A trava do pack continua pega e solta nos mesmos pontos: o que entra é a conferência "há jogo aberto?" (ensure_closed) e uma reserva da instância no mesmo Mutex do "um jogo por vez". Um teste com permissão de pasta não vale como root: diga isso nele ou use um arquivo no lugar da pasta. Faça a reserva (pb-9) antes do pb-8: recriar, apagar mundos E apagar o pack a seguram durante toda a remoção.

**Quando acontece.** A leitura de uma pasta de server/ (ou de saves/) falha por um instante. O diálogo não mostra "Manter os mundos de teste" e envia keepWorlds falso; o mundo é apagado e não volta. Raro.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li has_entries e has_test_worlds (pack_meta.rs:307 e 312): is_ok_and transforma erro de leitura em "não há". | LEVANTAMENTO: Sim: has_entries e has_test_worlds usam is_ok_and, então erro de leitura vira "não há mundos".

**Plano de conserto.** Pasta ausente continua "não há"; qualquer outro erro conta como "há mundos", para a opção aparecer marcada. kept_paths já para com erro, sem apagar nada, se a leitura falhar de novo.

**Teste que deve falhar antes do conserto.** Em pack_meta.rs: com uma pasta de server/ sem permissão de leitura (Linux), has_test_worlds devolve verdadeiro; e o mesmo para saves/.

**Risco do conserto.** Baixo. O teste com permissão não vale como root; dizer isso nele ou trocar a pasta por um arquivo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-27 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2249)

### pb-11: Recriar instância: se a remoção falha no meio, o próximo teste não é marcado como primeira abertura

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** dados
- **Onde:** `apps/desktop/src-tauri/src/commands/pack_meta.rs:215-227`

**Resumo.** Se recriar a instância falha no meio, o próximo teste não é tratado como primeira abertura, e a comparação das configs sai errada.

**O defeito.** Recriar instância: se a remoção falha no meio, o próximo teste não é marcado como primeira abertura. Onde: apps/desktop/src-tauri/src/commands/pack_meta.rs:215-227. Avisos do pacote: A trava do pack continua pega e solta nos mesmos pontos: o que entra é a conferência "há jogo aberto?" (ensure_closed) e uma reserva da instância no mesmo Mutex do "um jogo por vez". Um teste com permissão de pasta não vale como root: diga isso nele ou use um arquivo no lugar da pasta. Faça a reserva (pb-9) antes do pb-8: recriar, apagar mundos E apagar o pack a seguram durante toda a remoção.

**Quando acontece.** No Windows, um arquivo da instância está aberto em outro programa: recriar falha pela metade. A pessoa testa assim mesmo; o teste, bem mais lento, entra na comparação de tempos entre versões.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: clear_except vem antes de mark_recreated, e um erro nele sai antes da marca.

**Plano de conserto.** Com sessões guardadas, gravar a marca antes de apagar e pôr state/recreated.json na lista do que fica.

**Teste que deve falhar antes do conserto.** Em pack_meta.rs: remoção que falha no meio (pasta sem permissão, no Linux, ou função de apagar injetada) deixa recreated.json gravado. Hoje não deixa.

**Risco do conserto.** Baixo. Se nada chegou a ser apagado, o próximo teste sai da comparação sem precisar.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-26 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2247)
