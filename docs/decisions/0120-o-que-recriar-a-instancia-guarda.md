# ADR-0120: o que "Recriar instância de teste" guarda

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** decisão do dono (revisão completa de 24/12/2026, achado app-pack-7) · **Relacionadas:** [ADR-0032](0032-servidor-local-sob-demanda.md) e [ADR-0067](0067-configs-pessoais-e-tres-origens.md)

## Contexto

"Recriar instância de teste" existe para refazer a pasta onde o jogo roda. Na mesma pasta do pack em `instances/` ficam, porém, coisas que não se refazem: as sessões de teste (Travamentos e desempenho), as buscas do culpado, a escolha dos mods opcionais e o mundo do teste com servidor. O comando é anterior a quase todas elas e apagava tudo, mesmo com "Manter os mundos de teste" marcado.

## Decisão

Do dono: o histórico de testes, travamentos e buscas do culpado e a escolha dos opcionais ficam **sempre**; o mundo do teste com servidor fica quando "Manter os mundos de teste" está marcado.

Na prática (`commands/pack_meta.rs`), a instância inteira é apagada, menos uma lista do que fica, montada antes de apagar qualquer coisa:

- `state/sessions/`, com os crash reports e `hs_err_pid` que as sessões citam: eles moram em `minecraft/`, e sem eles o botão **Abrir crash report** de um travamento guardado daria erro;
- `state/bisect-results/` e, se a busca atual **terminou**, `state/bisect.json` e os registros das rodadas dela, que são o que a tela da busca mostra. A busca pausada some, como antes: ainda não é histórico, e as pastas em que ela trabalha são apagadas;
- `state/optional-choices.json`;
- com os mundos mantidos, `minecraft/saves/` e, em `server/`, as pastas com `level.dat` (nela ou um nível abaixo). O resto de `server/` e todo o `state/server/` saem juntos, porque um descreve o outro.

O próximo teste depois de recriar continua marcado como **primeira abertura**, que fica fora da comparação de tempos. Como as sessões antigas agora ficam, `state/recreated.json` guarda o momento, e só as sessões posteriores contam.

"A instância existe" passa a querer dizer que `minecraft/` ou `server/` existe; só o histórico guardado não conta.

## Alternativas consideradas

- **Continuar apagando tudo, com um aviso claro:** recusada pelo dono.
- **Achar o mundo do servidor pelo `level-name` do `server.properties`:** o arquivo some ao recriar, então recriar duas vezes seguidas perderia um mundo com outro nome; e um `level-name` trocado pelo pack esconderia o mundo antigo.
- **Copiar os crash reports para a pasta da sessão:** mudaria onde os leitores os procuram, sem ganho.

## Consequências

- Recriar não libera o espaço das sessões. A retenção delas não muda: 30 que não travaram e até 500 MB das que travaram.
- As mudanças do teste ainda não trazidas para o pack se perdem, como antes; agora o diálogo diz isso.
- As capturas de tela feitas no teste (`minecraft/screenshots/`) também se perdem, sem passar pela Lixeira. Nota de 2026-12-26 (achado pa-36): o diálogo passou a dizer isso.
- Se uma sessão guardada citou um crash report, `minecraft/` continua existindo com ele, e o Warden trata a instância como existente.
