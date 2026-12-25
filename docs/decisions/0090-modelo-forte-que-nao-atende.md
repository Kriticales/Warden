# ADR-0090: o modelo forte do Gemini que não atende passa a pergunta para o mais leve

- **Status:** aceita · **Data:** 2026-12-24 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achados t-rede-2 e ai-3) · **Complementa:** [ADR-0074](0074-espera-total-do-modelo-forte.md) (fecha o caso que ela deixou "fora desta decisão") e [ADR-0055](0055-ia-modelo-padrao-e-resposta-final.md)

## Contexto

A troca do Flash para o Flash-Lite só acontecia na cota diária e no tempo-limite. Quando o Google recusava o Flash por sobrecarga (503) cinco vezes seguidas, ou quando o limite por minuto continuava depois das quatro esperas, a pergunta terminava em erro, embora o Flash-Lite pudesse responder. Era a limitação avisada na nota da 1.1.1.

Além disso, os 3 minutos da ADR-0074 eram conferidos só entre as rodadas. As novas tentativas de um mesmo pedido não olhavam esse prazo: com recusas demoradas, a pessoa podia esperar bem mais antes do erro.

## Decisão

Só com um modelo mais leve conhecido (hoje, só no Gemini), só naquela pergunta e com a mesma requisição:

- **Sobrecarga (500, 502, 503, 504)** que continua depois das 4 novas tentativas → a pergunta segue no mais leve (`fallbackReason: overloaded`).
- **Limite por minuto** que continua depois das 4 esperas → idem (`fallbackReason: perMinute`). O limite do Gemini é de cada modelo: o erro traz o nome do modelo.
- **As novas tentativas param nos 3 minutos da pergunta.** Se a próxima só sairia depois disso, a troca acontece na hora, sem essa espera.
- **Queda de conexão não troca** depois das 4 novas tentativas: sem internet, o mais leve também não responde. Só troca se as quedas demoradas passarem dos 3 minutos, como demora (`timeout`).
- Se o mais leve também não atender, valem as novas tentativas dele e o erro de sempre, sem outra troca.
- **Sem modelo mais leve (OpenAI, Claude, conta sem Flash-Lite), nada muda.**

## Alternativas consideradas

- **Trocar já no primeiro 503:** os picos costumam passar em segundos, e a resposta do Flash é melhor. As 4 novas tentativas somam 30 s de espera.
- **Usar o motivo `timeout` para tudo:** a tela diria que o modelo demorou quando ele recusou.

## Consequências

- Mais perguntas terminam respondidas, algumas pelo modelo mais fraco, sempre com o aviso e o motivo na tela.
- `fallbackReason` ganha dois valores nas conversas gravadas. Uma versão do Warden anterior a esta não os conhece e não consegue ler uma conversa que os tenha; as conversas antigas continuam lidas sem mudança.
- No teste de rede do Gemini, a troca por um desses motivos sai como `INCONCLUSIVO`, igual à da cota diária.
