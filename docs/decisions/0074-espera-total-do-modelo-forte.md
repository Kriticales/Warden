# ADR-0074: uma pergunta espera o modelo forte do Gemini por até 3 minutos no total

- **Status:** aceita · **Data:** 2026-12-22 · **Origem:** decisão técnica (tarefa FIX-NOTURNO) · **Complementa:** [ADR-0060](0060-ia-com-varios-provedores.md) (complementos de 19/10/2026: Flash como modelo do Gemini e troca para o Flash-Lite no tempo-limite) e [ADR-0055](0055-ia-modelo-padrao-e-resposta-final.md)

## Contexto

O teste de rede `rede_d04_conversa_completa_com_o_modelo_padrao` faz uma conversa inteira com o Gemini de verdade, como o app. Ele ficou vermelho na maior parte das noites, sempre no mesmo código.

**O que as noites mostram** (62 execuções de 20/10 a 21/12/2026):

| Provedor | Terminou | Tempo da conversa |
|---|---|---|
| Gemini (Flash) | 22 de 62 | 32 a 144 s nas que passaram; 18 trocaram de modelo por tempo-limite e 22 foram encerradas aos 180 s |
| OpenAI | 62 de 62 | mediana de 14,7 s, máximo de 39 s |
| Claude | 62 de 62 | mediana de 10,5 s, máximo de 22,5 s |

**O que a medida direta mostrou** (21/12/2026, cerca de 23h30 no horário local, com o pack fictício do teste; 3 conversas e 10 pedidos avulsos):

- uma conversa completa levou 117,5 s, em pedidos de 26,5 s, 35,0 s, 25,6 s e 25,2 s, com um 503 no meio. O tempo **não acompanha o raciocínio**: o pedido de 35,0 s pensou 84 tokens, e o de 25,2 s, 2.188;
- um pedido mínimo ("Responda só: ok") levou 77,8 s; com raciocínio baixo, 41,0 s; em *streaming*, 103,8 s, com o primeiro pedaço aos 103,7 s;
- o Flash-Lite respondeu em 2,8 s e 3,7 s, na mesma hora e com a mesma chave;
- um cliente em Python, sem nada do Warden, viu a mesma demora;
- em 10/2026, na pesquisa S-R5-4, o mesmo Flash respondia em 2,4 s (mediana de 17 respostas, máximo de 8,8 s).

A demora está na fila do Google, não no nosso pedido. Isso corrige o que o complemento da ADR-0060 supunha ("a demora vem do raciocínio do modelo"); a decisão que saiu de lá, trocar na hora em vez de repetir, continua certa. Que a causa seja o plano gratuito é inferência: o erro de cota diária que a medida recebeu é o dele, mas o Google não publica prazo nem prioridade.

**O defeito que isso revelou no app:** o tempo-limite vale para cada requisição (120 s). Uma pergunta faz até 8 rodadas. Com cada rodada demorando 100 s, nenhuma estourava, o app nunca trocava de modelo e a pessoa podia esperar mais de 15 minutos.

## Decisão

- **Uma pergunta espera o modelo forte por até 3 minutos, somando as rodadas** (`Limits::strong_model_wait`). Passado isso, a próxima rodada já vai para o Flash-Lite, só naquela pergunta, pelo mesmo caminho e com o mesmo aviso do tempo-limite (`fallbackReason: timeout`). O que já foi consultado no pack continua valendo: a troca não recomeça a pergunta.
- **Por que 3 minutos.** É o menor valor redondo que não corta nenhuma das 22 conversas que deram certo (a mais longa levou 144 s). Um valor de 2 minutos trocaria uma em cada quatro delas (6 de 22, entre 112 e 144 s) por uma resposta mais fraca sem necessidade; mais que 3 só alonga a espera de quem não vai ser atendido.
- **O pedido em andamento não é interrompido.** A conta é feita entre as rodadas; um pedido que começou antes dos 3 minutos ainda pode usar os 120 s dele. O pior caso até a troca é de cerca de 5 minutos. Cortar no meio jogaria fora uma resposta que costuma estar para chegar e gastaria uma das poucas requisições diárias do Flash.
- **Sem modelo mais leve, nada muda** (OpenAI, Claude, conta sem Flash-Lite).
- O tempo de cada pedido vai para o log do app (modelo, milissegundos e tokens; nunca o conteúdo nem a chave).

### O que a pessoa vê

- **Durante a espera:** "Sculk lendo… N s", com os segundos correndo e cada consulta já feita ao pack, e "Você pode sair desta tela; a conversa continua.". Sobrecarga do Google e limite por minuto aparecem com a tentativa ou os segundos de espera.
- **Na troca:** a conversa continua sem clique nenhum. A resposta vem com "O modelo mais forte demorou demais para responder; esta resposta usou o mais leve.".
- **Na pergunta seguinte:** o app volta a tentar o modelo forte.

### O teste de rede

Um teste que falha quando o Google está lento não diz nada sobre o Warden, e um que sempre passa esconderia um erro nosso. Quando a conversa demora demais, o teste procura a causa em dois passos.

**1. Nas medidas da própria conversa,** se nenhum pedido estourou os 120 s:

- **as rodadas de até 20 s, sozinhas, já somam 3 minutos, ou nada demorou nem foi recusado:** o tempo é do nosso laço, e o teste falha. Muitas rodadas rápidas não são culpa do Google;
- **nada demorou, mas houve recusas:** o tempo foi das esperas que o Google pediu, e o teste passa como `INCONCLUSIVO`.

**2. Com dois pedidos a mais,** fora do laço do app, quando houve pedido lento: um mínimo e o mais lento de novo.

- **O mínimo também demora ou é recusado:** é o Google. O teste passa e escreve `INCONCLUSIVO` com os números.
- **O mínimo é rápido e a demora do nosso passou:** era o Google. Também `INCONCLUSIVO`. "Passou" quer dizer:
  - se o pedido tinha estourado ou sido recusado, a repetição cabe nos 120 s;
  - se tinha respondido, a repetição leva no máximo **metade** do tempo original. Só o tempo-limite não serve aqui: um pedido que não estourou quase sempre cabe nele de novo, e o teste culparia o Google sempre.
- **O mínimo é rápido e o nosso continua lento:** é o nosso pedido, e o teste falha.

**Por que metade.** Só se compara pedido de mais de 20 s, cuja metade passa de 10 s; com o Google bem, o Flash nunca passou de 8,8 s (17 respostas da S-R5-4). Uma fila que acabou fica, portanto, abaixo da metade. Um pedido lento por culpa nossa teria de variar mais de duas vezes para escapar, e os da conversa medida variaram 1,4 vez (25,2 a 35,0 s). São amostras pequenas: um Google que melhorou só em parte entre as duas medidas ainda pode dar um vermelho sem culpa nossa, e os números na mensagem mostram isso.

Uma resposta que chega é sempre conferida, em qualquer caso.

O `INCONCLUSIVO` vira o aviso "Gemini sem conclusão" na página da execução, e os tempos vão para o resumo. Para o aviso não virar rotina, o job "Gemini · sequência sem conclusão" conta as execuções seguidas e falha na terceira (`cargo xtask testes-longos sequencia-gemini`, [ADR-0075](0075-testes-longos-por-necessidade.md)).

## Alternativas consideradas

- **Tempo-limite menor por requisição** (60 s): cortaria pedidos que respondem e não resolve a soma das rodadas.
- **Raciocínio baixo:** o pedido com raciocínio baixo também levou 41 s, e o diagnóstico perderia qualidade. O Google recomenda o nível médio para usos com ferramentas.
- **Streaming:** o primeiro pedaço chegou quase junto com o último; a pessoa não veria nada antes.
- **Aumentar o prazo do teste e só:** deixaria o app como estava.
- **Repetir no mesmo modelo:** dobra a espera na mesma fila.

## Consequências

- No pior caso medido por conta, a espera pelo modelo forte cai de mais de 15 para cerca de 5 minutos; depois disso o Flash-Lite responde em segundos por rodada.
- **O modelo padrão do Gemini continua o Flash.** Com o Google como estava nessas noites, muitas perguntas vão terminar no Flash-Lite depois de uma espera longa. Trocar o padrão é decisão do dono, com os números acima (Flash: cerca de 20 pedidos por dia no plano gratuito, visto no erro de cota; Flash-Lite: cerca de 3 s por pedido).
- **Fora desta decisão:** quando o Flash devolve 503 até acabarem as 4 tentativas, a pergunta termina com erro em vez de seguir no Flash-Lite.
