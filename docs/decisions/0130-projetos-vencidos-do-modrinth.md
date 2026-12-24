# ADR-0130: projetos vencidos do cache do Modrinth não seguram quem pediu

- **Status:** aceita · **Data:** 2026-12-24 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achado proj-atualizar-5) · **Complementa:** a ARCHITECTURE §17

## Contexto

Os projetos do Modrinth valem 24 h no cache. No primeiro uso do dia, a lista de Mods esperava a consulta de todos os vencidos, um lote de 100 depois do outro. Sem internet, cada lote pagava a sua rodada de quatro tentativas: mais de 10 segundos num pack de 300 mods, e minutos se a rede só engolisse as conexões, com tudo já guardado no computador. A espera se repetia a cada mudança no pack.

## Decisão

Vale para `ModrinthClient::projects`, o pedido em lote:

- **Os vencidos são renovados numa tarefa à parte.** Quem pediu espera por ela no máximo 1 segundo (`STALE_WAIT`). Com a rede boa, recebe o dado novo, como antes; senão, recebe o do cache, e a renovação segue para a próxima leitura.
- **Um ID é renovado por uma tarefa de cada vez.** Outro pedido do mesmo ID espera a que já corre, até o mesmo prazo.
- **A primeira falha de rede encerra a renovação** e vale por 1 minuto, em memória: nesse tempo os vencidos saem do cache sem nova consulta. Qualquer resposta do Modrinth encerra o prazo antes.
- **A lista de Mods respeita o mesmo minuto** (acab-39). A falha ao pedir versões em lote também conta e, nesse prazo, o inventário lê projetos e versões direto do cache, sem tentar a rede por um item sem cópia. `projects` e `versions` não mudam para quem adiciona ou troca versão: vão à rede e devolvem o erro.
- **Um ID que a API omitiu não é pedido de novo por 5 minutos**, o mesmo prazo da busca em memória. Se ele tinha cópia vencida, some do resultado, como antes.
- **Os erros continuam aparecendo.** Um ID sem cópia no cache depende da rede e a falha dela é erro. Uma recusa do Modrinth que chegue dentro do prazo também é. As que chegam depois ficam no registro.

## Alternativas consideradas

- **Só parar no primeiro lote que falha:** a mudança menor, mas ainda deixa 3,5 segundos sem rede, cerca de 43 com as conexões engolidas, e nada muda com o Modrinth lento.
- **Devolver o vencido sem esperar nada:** quem adiciona ou confere um mod receberia dado de ontem mesmo com a rede boa.
- **Renovar no inventário e avisar a tela com `pack-changed`:** a tela se atualizaria sozinha, mas mexe nos comandos do app e na trava do pack. Pode ser somado depois.

## Consequências

- Com a rede lenta, resumo, ícone e situação de um projeto podem aparecer com mais de 24 h até a leitura seguinte.
- Depois de a internet voltar, a renovação pode demorar até 1 minuto para ser tentada, e só acontece quando alguém lê de novo. Vale também para o ícone, o resumo e a versão de um mod nunca visto.
- Quando gravar no cache falha (disco cheio, por exemplo), a resposta da renovação se perde e vale a cópia vencida.
