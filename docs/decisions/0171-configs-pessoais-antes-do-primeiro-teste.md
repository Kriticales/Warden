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
- Devolver o arquivo ao pack ao desmarcar: mandaria para os jogadores uma preferência sem ninguém pedir.

## Consequências

- Desmarcar uma guardada pode criar a pasta da instância antes do primeiro teste. O teste local fica disponível só com esse arquivo, e o primeiro teste completa o resto sem mexer nele.
