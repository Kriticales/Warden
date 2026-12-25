# ADR-0151: a janela do Crash Assistant fica aberta em "Testar como o jogador recebe"

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** decisão do dono (revisão completa de 24/12/2026, achado launcher-6); complementa a [0033](0033-mods-iniciais-e-kits.md)

## Contexto

A decisão D16 põe o Crash Assistant dentro do "Testar como o jogador recebe" para o autor ver o que o jogador vê. A janela dele é outro processo, que espera o jogo terminar. O Warden encerrava, assim que o jogo saía, tudo o que ele tinha aberto (Job Object no Windows, grupo de processos no Linux) e apagava a instância limpa em seguida. A janela não tinha como aparecer.

## Decisão

- Só nesse modo, e só quando o jogo **trava**, o que ele abriu continua aberto. A tela avisa que o jogo fechou, e o teste termina quando a pessoa fecha a janela, clica em **Parar jogo** ou cancela a operação.
- A sessão e o diagnóstico são gravados assim que o jogo sai, sem esperar a janela. O resultado é "Travou" mesmo que o teste termine por **Parar jogo**.
- A instância limpa e o Java ficam até o fim da espera: a janela os usa. Até lá, vale o "um jogo por vez".
- O Warden não identifica o Crash Assistant: vale para qualquer processo que o jogo deixe aberto. Assim ele não depende do código nem dos arquivos do mod (ADR-0033).
- Fechar o Warden continua encerrando tudo.

## Alternativas consideradas

- Encerrar tudo na hora e avisar no resultado que a janela não aparece neste teste: mais simples, mas o teste deixa de mostrar o que o jogador vê.
- Um prazo para a janela: fecharia na frente de quem está lendo.

## Consequências

- Um mod que deixe um processo sem janela segura o fim do teste depois de um travamento, até **Parar jogo**. O aviso diz isso.
- Se a janela herdar a saída do jogo, o fim do jogo é avisado até 2 s depois, e o que ela escrever daí em diante não vai para o console.
