# ADR-0171: as configs pessoais aparecem em "Do pack" enquanto não há teste local

- **Status:** aceita · **Data:** 2026-12-26 · **Origem:** decisão do dono de 25/12/2026 (revisão completa de 24/12/2026, achado app-configs-versoes-7); complementa a [0067](0067-configs-pessoais-e-tres-origens.md)

## Contexto

Marcar como pessoal uma config do pack tira o arquivo do pack e guarda a cópia nos dados do Warden. A cópia só volta para a instância de teste no próximo teste. Num pack nunca testado, ou com a instância recriada, o arquivo não estava no pack nem na instância, e a lista das Configs juntava só essas duas pastas. Ele sumia da tela, sem jeito de desfazer.

Desmarcar nesse estado também era perigoso: "Deixar de ser pessoal…" apaga a cópia guardada, que era o único exemplar.

## Decisão

- **A lista inclui as guardadas.** `config_overview` acrescenta as configs pessoais que só têm a cópia guardada, no grupo **Só neste computador**, com `inPack` e `inTest` falsos. O contrato não muda. Um padrão da lista que nunca teve cópia não aparece.
- **"Do pack" mostra o grupo enquanto não há teste local.** As outras duas vistas dependem da instância. Depois que ela existe, "Do pack" volta a mostrar só o que vai para os jogadores, como na 0067.
- **Abrir uma guardada explica onde ela está** e oferece **Deixar de ser pessoal…**. Não há editor: não existe arquivo no pack nem no teste para editar.
- **Desmarcar nunca apaga o único exemplar.** Se o arquivo não está no pack nem na instância, a cópia vai para a instância antes de ser apagada, e a config vira "Só no teste", como a 0067 já dizia. Se a gravação falhar, o arquivo continua pessoal. A tela passa para o teste local, onde **Trazer para o pack** devolve o arquivo aos jogadores.
- **Uma gravação de cada vez.** `config_unmark_personal` usa a trava de escrita do pack, porque lê, muda e regrava o `personal.json` inteiro.

"Sem teste local" quer dizer sem a pasta da instância, não sem histórico de testes: é a pasta que decide se as outras vistas abrem.

## Alternativas consideradas

- Só avisar, ao marcar, que o arquivo reaparece depois do primeiro teste: a regra de "Do pack" não mudaria, mas não haveria como desfazer. O dono preferiu ver o grupo.
- Devolver o arquivo ao pack ao desmarcar: mandaria para os jogadores uma preferência sem ninguém pedir. (A nota abaixo abre uma exceção.)

## Consequências

- Desmarcar uma guardada pode criar a pasta da instância antes do primeiro teste. O teste local fica disponível só com esse arquivo, e o primeiro teste completa o resto sem mexer nele.

## Nota (26/12/2026): o que só a lista do pack mostra (achado pa-29)

A lista do pack mostra qualquer arquivo dele; a do teste, só as configs e as opções do jogo ([0172](0172-tirar-do-pack-pela-arvore-das-configs.md)). Um `servers.dat`, o `icon.png` ou um arquivo de `openloader/` marcado como pessoal saía do pack e, se existisse na instância, sumia da tela, sem jeito de desfazer.

- **Só se marca onde dá para desfazer.** A tela oferece **Marcar como pessoal** no que está só no teste e no que pode sair do pack (`removable`). O comando recusa o resto com `INVALID_INPUT`, antes de mudar qualquer coisa.
- **Os já marcados aparecem.** `config_overview` os inclui em **Só neste computador**, com `inTest` verdadeiro quando há a cópia na instância. O contrato ganha `PlacedConfig.packOnly`: só a lista do pack mostra o arquivo. Fora do pack, a tela não o abre no editor, que recusaria a leitura: explica e oferece **Deixar de ser pessoal…**.
- **Desmarcar um desses o devolve ao pack.** É a exceção à alternativa recusada acima. Uma config comum tem onde ficar ("Só no teste") e dali vai ao pack por escolha da pessoa; estes não têm outro lugar à vista, e foi do pack que saíram. A confirmação diz antes que os jogadores o recebem na próxima versão. Vai o conteúdo mais novo entre a cópia guardada e a da instância, pela sincronização que todo teste já faz; se o arquivo já está no pack, o do pack fica. Se a gravação falhar, ele continua pessoal, com a cópia.
- **A trava do pack fica presa por mais tempo nesse caso.** `config_unmark_personal` já usava a trava de escrita; agora o `packwiz refresh` roda com ela na mão, como em **Marcar como pessoal**. Ela é pega uma vez, no mesmo lugar, e nada ali usa a rede (ADR-0078).
