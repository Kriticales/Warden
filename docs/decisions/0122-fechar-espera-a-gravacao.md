# ADR-0122: fechar o Warden espera a gravação em curso

- **Status:** aceita · **Data:** 2026-12-26 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achado app-nucleo-2)

## Contexto

O X só era segurado com um jogo aberto. Fechar durante uma gravação encerrava o processo no meio dela. O estado anterior da `PackTransaction` fica só na memória, então o pack podia ficar com parte dos arquivos na versão nova e parte na antiga, sem aviso ao reabrir.

## Decisão

- **O Rust decide e espera** (`commands/quit.rs`). A interface só mostra a situação (evento `quit-waiting`); se ela não responder, o Warden fecha do mesmo jeito quando a gravação terminar.
- **Dois sinais dizem que há gravação:** operação em andamento sem "Cancelar" e trava de escrita ou de publicação na mão (`PackLocks::writing`). O segundo cobre os comandos que gravam sem aparecer em Tarefas. A conferência do pack fica de fora: não tem "Cancelar", mas só lê.
- **As tarefas canceláveis são canceladas** e têm 5 segundos para parar.
- **A cada 30 segundos** de gravação, a interface pergunta entre **Continuar esperando** e **Fechar mesmo assim**. A publicação e as atualizações usam a internet dentro da operação, e uma gravação travada não pode prender o Warden.
- **A espera confere a cada 100 ms** e não entra na fila de nenhuma trava.
- **No fim, o pedido de fechar é repetido** com `close`, em vez de sair direto. Assim ele passa de novo pelas perguntas da interface, que o Rust não enxerga: configs não salvas continuam segurando a janela. Se essa pergunta já está na tela quando a espera começa, a interface encerra a espera (`quit_hold`) antes de qualquer tarefa ser cancelada, e o pedido volta depois da resposta.

## Alternativas consideradas

- **Avisar pelas guardas das travas quando são soltas:** evitaria a conferência periódica, mas mudaria o caminho de toda leitura e gravação por causa do fechamento.
- **Pedir a trava de escrita de todos os packs:** entraria na fila e barraria as leituras de quem ainda trabalha.
- **Diário em disco da transação:** cobriria também a queda de energia. Não substitui a espera e fica para outra decisão.

## Consequências

- Fechar durante uma gravação leva o tempo dela.
- Encerrar o processo por fora (Gerenciador de Tarefas, desligar o computador) continua cortando a gravação.
- Um comando novo que grava num pack entra na espera sozinho, se usar a trava de escrita ou uma operação sem cancelamento.

## Nota de 27/12/2026

- **Criar e importar um pack** não têm operação nem trava (o pack ainda não está na lista). Eles seguram o fechamento com um guarda (`QuitHub::hold_writing`), um contador que conta como o segundo sinal e que só envolve a gravação, nunca as consultas ao catálogo. Um comando novo que grave sem pack faz o mesmo.
- **A janela minimizada** é restaurada antes do aviso e da pergunta do jogo: fechar pela barra de tarefas não pode parecer que não fez nada.
- A queda de energia, o "Fechar mesmo assim" e o encerramento por fora continuam deixando a `.warden-creating-<id>`; a limpeza da abertura só a apaga na pasta padrão dos packs e depois de 24 horas.
