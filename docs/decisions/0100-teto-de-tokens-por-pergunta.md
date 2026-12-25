# ADR-0100: o teto de tokens do Sculk conta de novo a cada pergunta

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** decisão do dono (revisão completa de 24/12/2026, achados ai-6 e f-sculk-2, decisão 10B) · **Complementa:** [ADR-0055](0055-ia-modelo-padrao-e-resposta-final.md) e [ADR-0060](0060-ia-com-varios-provedores.md)

## Contexto

O laço da IA tinha um teto de 400 mil tokens processados por conversa. Passando dele, o Sculk para de consultar o pack e responde com o que já tem. O valor foi pensado para pegar só a conversa que foge do normal, mas o histórico inteiro vai de novo em cada rodada: num pack grande, duas ou três perguntas comuns chegam lá (estimativa pelo tamanho das consultas, não medição).

Como a conta nunca voltava a zero, dali em diante toda pergunta da conversa era respondida sem consulta nenhuma, e a tela dizia que o limite era "desta pergunta".

## Decisão

- O teto vale **por pergunta**. A pergunta guarda quantos tokens a conversa já tinha processado quando ela entrou (`tokensBefore`), e só a diferença conta.
- Tentar de novo depois de um erro continua a conta da mesma pergunta.
- O valor (400 mil) e o que entra na conta (entrada, com a parte em cache, saída e raciocínio) não mudam.
- A resposta guarda qual limite foi atingido (`limit`: `rounds` ou `tokens`), e a tela tem uma frase para cada um.

## Alternativas consideradas

- **Manter o teto por conversa, com o aviso para começar outra** (a recomendada ao dono): segura o gasto de uma conversa longa, mas obriga a recomeçar e a repetir o contexto. O dono preferiu continuar na mesma conversa.
- **Aumentar o valor ou descontar o cache:** só adia o problema; no Gemini quase não há acerto de cache (S-R5-4 §14).

## Consequências

- Deixa de haver um gasto máximo por conversa. Cada pergunta nova reenvia o histórico, então uma conversa longa fica mais cara a cada pergunta, na chave do usuário.
- Numa conversa muito longa, o histórico reenviado consome o teto da pergunta em menos rodadas.
- As conversas ganham dois campos opcionais. As antigas abrem sem eles: uma pergunta que tinha ficado parada numa delas conta desde zero, como antes, e uma resposta antiga que atingiu um limite continua com a frase das consultas. Uma versão anterior do Warden ignora os campos novos.
