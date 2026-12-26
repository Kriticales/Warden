# ADR-0172: trazer para o pack e tirar do pack pela árvore das Configs

- **Status:** aceita · **Data:** 2026-12-26 · **Origem:** pedido do dono de 26/12/2026 (achado dono-2612-8, decisão D43): "na aba de config, coloque uma opção para tirar ou colocar do pack as config"; complementa a [0067](0067-configs-pessoais-e-tres-origens.md)

## Contexto

A 0067 mostra na árvore o que está no pack, o que só existe no teste e o que é pessoal. Para levar um arquivo ao pack era preciso abri-lo e usar a faixa do editor, um por vez. O caminho de volta não existia: a única ação que tirava uma config do pack era **Marcar como pessoal**, que serve para outra coisa (guardar preferências de quem joga).

Dois mecanismos que já existiam tornavam "tirar do pack" perigoso para a cópia do teste:

- **O registro do que veio do pack** (`state/manifest.json` da instância). Ao preparar um teste, o Warden apaga da instância o que está no registro e não está mais no pack. A config tirada do pack sumiria do teste seguinte.
- **"Descartar" em O que mudou durante o teste.** Uma captura feita antes da saída trata o arquivo como do pack e o devolve ao que o pack tem, ou seja, o apaga.

## Decisão

- **Um menu por linha**, o mesmo pelo ⋯, pelo clique direito e por Shift+F10, só com as ações que valem para ela (tabela na SPEC T12). O cabeçalho "Só no teste" tem **Trazer todas para o pack…**. "No pack" não tem ação de grupo: esvaziar as configs do pack de uma vez não é um pedido de verdade. A faixa do editor e os Detalhes também ganham **Tirar do pack…**.
- **Tirar do pack deixa o arquivo no teste local.** A cópia da instância fica como está; se falta, recebe antes a do pack. Os caminhos saem do registro do que veio do pack, e o arquivo passa a ser "Só no teste", como os que o jogo cria. Se a gravação no pack falhar, o registro volta ao que era.
- **Só sai o que continua à vista.** "No pack" lista qualquer arquivo do pack, mas do teste local a lista só mostra as pastas de configs e as opções do jogo. Um `servers.dat` ou um arquivo de `openloader/` tirado do pack sumiria da tela, sem "Trazer para o pack" para voltar. Cada config da lista diz se pode sair (`PlacedConfig.removable`); no que não pode, a ação não aparece, e o comando recusa o pedido inteiro com `INVALID_INPUT`.
- **"Descartar" só mexe no que o registro diz que veio do pack** (`warden-instance`, `capture.rs`). O que saiu do pack depois do teste fica na instância.
- **Sem teste local, tirar é apagar.** O comando só apaga sem deixar cópia se o pedido traz a confirmação (`deleteWithoutTest`) e a instância continua não existindo; sem ela, cria a instância para guardar a cópia. A tela pergunta antes ao `config_kept_in_versions` o que uma versão salva guarda com os mesmos bytes: o que está lá volta pelo Histórico; o que não está muda o botão para **Apagar do pack**. Se a consulta falhar, vale o pior caso.
- **O lote é uma transação só** (`config_bring_many`, `config_take_out`), com um `packwiz refresh`. Um arquivo que falha desfaz tudo, e o erro `CONFIG_FILE_FAILED` diz qual foi. Uma config pessoal no pedido também o recusa inteiro.
- **Sem entrada em Tarefas.** Os comandos novos usam a trava de escrita do pack direto, sem abrir uma operação: são rápidos, não têm o que cancelar, e uma operação mostraria um segundo aviso de conclusão. Nenhum deles usa a rede (ADR-0078), e os testes da regra da trava os exercitam.
- **Pasta e grupo valem para o que a árvore mostra.** Com um filtro ligado, só os arquivos filtrados entram, que são os que o número da linha conta.

## Alternativas consideradas

- Apagar também a cópia do teste: o mod recriaria a config com os valores padrão, e os ajustes da pessoa se perderiam.
- Criar a instância para guardar a cópia quando não há teste local, como a [0171](0171-configs-pessoais-antes-do-primeiro-teste.md) faz com as pessoais: lá era o único exemplar de uma preferência; aqui o Histórico costuma ter o arquivo, e uma instância quase vazia mudaria a vista das Configs sem a pessoa ter testado nada.
- Listar do teste tudo o que caberia no pack, para o `servers.dat` tirado aparecer em "Só no teste": a pasta do jogo tem na raiz muita coisa que o jogo e os mods criam e que não é config, e "Trazer todas para o pack…" levaria tudo aos jogadores.
- Tratar a saída desses arquivos como apagamento, com a confirmação de quando não há teste local: "Tirar do pack" passaria a ter dois resultados, conforme o arquivo.
- Caixas de seleção na árvore: resolveriam qualquer conjunto de arquivos, mas mudam a navegação aprovada para um caso que a pasta e o grupo já cobrem.
- Um botão "Trazer para o pack" escrito em cada linha: não cabe na coluna sem cortar os nomes.

## Consequências

- O registro do que veio do pack deixa de descrever o último teste ao pé da letra: ele perde os arquivos que saíram do pack de propósito.
- A mesma regra do registro vale para **Marcar como pessoal** (e a migração do `options.txt`): o que sai do pack sai do registro antes. **Deixar de ser pessoal** também tira dele o que o pack já não entrega, para quem marcou numa versão anterior. Sem isso, marcar e desmarcar entre dois testes fazia o seguinte apagar o último exemplar.
- **Nota (2026-12-26, versão 1.1.4, achado pa-28).** Faltava quem marcou **e** desmarcou ainda na 1.1.2: o caminho ficou no registro, fora do pack e fora das pessoais, e o primeiro teste apagava o arquivo. Uma vez por instância, a cópia do teste tira do registro, sem apagar nem perguntar, o arquivo do pack que saiu dele e tem o rastro da 1.1.2: o `personal.json` e a pasta onde ficava a cópia guardada. Ele vira "Só no teste". O registro guarda que a conferência foi feita (`unmarkedChecked`) e continua no mesmo formato, que a 1.1.3 lê. A pasta serve a todas as configs dela, então uma config apagada do pack por outro caminho, ao lado de uma que foi pessoal, também pode ficar no teste nessa primeira vez: um arquivo a mais é melhor que o último exemplar perdido. "Descartar" e "Trazer" também deixam de apagar da instância o arquivo que o pack já não copia, mesmo que ele ainda esteja no registro.
- Trazer de volta um arquivo tirado é o "Trazer para o pack" de sempre: ele volta com a versão que o teste tiver nesse momento.

## Nota (26/12/2026): Marcar como pessoal segue a mesma regra (achado pa-29)

"Só sai o que continua à vista" valia para **Tirar do pack…**, mas **Marcar como pessoal** também tira o arquivo do pack e continuava oferecido em todos. Agora as duas ações seguem `removable`. A linha de um arquivo do pack que não pode sair fica sem ação nenhuma, e por isso sem o ⋯. O que já tinha sido marcado aparece na lista e volta ao pack ao deixar de ser pessoal: ver a nota da [0171](0171-configs-pessoais-antes-do-primeiro-teste.md).
