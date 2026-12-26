# ADR-0121: o Java se atualiza em segundo plano, sem segurar o teste

- **Status:** aceita · **Data:** 2026-12-26 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achado java-5) · **Complementa:** a ADR-0029

## Contexto

A ADR-0029 manda usar sempre a atualização mais recente de cada Java, e a tela diz isso. Na prática, um Java instalado só mudava com o botão **Procurar atualizações do Java**. A ARCHITECTURE previa conferir ao preparar o teste e instalar antes dele, o que faria o teste esperar a internet e um download de dezenas de megabytes.

## Decisão

- **O app confere sozinho**, ao abrir e de hora em hora, se o intervalo de atualizações de Configurações já venceu (0 = desligada). O teste abre com o Java que já está instalado; o novo vale no seguinte.
- **A rodada automática não remove o Java antigo**, só o marca. Entre escolher o Java e segurá-lo, um teste poderia perder a pasta. A limpeza da próxima abertura do Warden remove.
- **Quem precisa instalar um Java passa na frente.** A rodada automática não começa com uma instalação pedida e é interrompida se uma chega. O download interrompido é retomado depois.
- **A data da última verificação** fica em `java-updates.json`, na pasta de configuração, e só avança quando a fonte respondeu por todos os Javas. O botão também a avança. Sem internet, a hora seguinte tenta de novo. Um pacote que chega e não serve conta como resposta, para não ser baixado de hora em hora.
- **A falha vai só para os registros.** Sem Java instalado, não há requisição.

## Alternativas consideradas

- **Instalar antes do teste:** o teste esperaria a rede para uma troca que quase nunca muda o resultado.
- **Conferir com as atualizações do pack:** quem só testa, sem abrir a lista de mods, ficaria no Java antigo, e a consulta se repetiria por pack.
- **Deixar o teste esperar o download em andamento, podendo cancelar:** mais simples, mas o teste ficaria parado por um Java que não é o dele.

## Consequências

- Por até uma sessão do Warden, o Java antigo e o novo ocupam disco juntos.
- O intervalo de Configurações passa a valer também para o Java.
