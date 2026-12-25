# ADR-0110: a instalação do motor sempre termina

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achados launcher-3, t-processos-4, launcher-2 e t-processos-5) · **Complementa:** [ADR-0057](0057-motor-do-launcher-portablemc.md), [ADR-0062](0062-emenda-do-portablemc-java-sem-janela.md) e [ADR-0140](0140-download-do-motor-com-nome-provisorio.md)

## Contexto

O adaptador do motor faz uma instalação por vez, com uma trava. Cancelar responde na hora, mas a thread termina o que começou segurando a trava, e a instalação seguinte espera. Isso supõe que o motor sempre termina, e ele não garantia:

- o cliente HTTP do `portablemc` 5.0.5 não tem limite de tempo: um servidor (ou proxy, ou antivírus) que para de mandar dados sem fechar a conexão prendia a instalação para sempre;
- cada processor do instalador do Forge e do NeoForge rodava sem prazo, embora a ARCHITECTURE §15 prometa 10 minutos;
- o JSON da versão do loader era gravado direto no nome final, e a falha da última escrita era ignorada. Um cortado impedia aquele loader de abrir em todos os testes, porque o motor só pede de novo o que falta.

Nos dois primeiros casos, nenhum pack podia ser testado até fechar e abrir o Warden.

## Decisão

No motor, com três patches em `third_party/portablemc/patches/`:

- **`0004`: os limites da ARCHITECTURE §15 no cliente HTTP,** 10 s para conectar e 30 s sem receber dados. Não há limite para o download inteiro. A nova tentativa que o motor já fazia no meio do corpo (duas) continua.
- **`0004`: um lote desiste do resto quando 40 arquivos seguidos esgotam o tempo** (40 é quantos ele baixa ao mesmo tempo). Só com o limite por pedido, uma rede calada seguraria a trava por até uma hora: são milhares de assets, de 40 em 40. Qualquer outra resposta zera a conta. Os que não foram pedidos contam como falha de rede, e a instalação seguinte continua de onde parou.
- **`0005`: 10 minutos por processor,** não para a instalação toda. Passado o prazo, o motor encerra o processo e devolve um erro próprio (`InstallerProcessorStuck`), que chega à tela como falha ao instalar o loader. As duas saídas são lidas ao mesmo tempo, porque o processo trava com o pipe cheio.
- **`0006`: o JSON da versão é gravado em `<arquivo>.part`,** com `sync_all`, e só depois ganha o nome final.

No adaptador (`crates/warden-launcher/src/engine/pmc.rs`):

- quem foi cancelado enquanto esperava a vez não instala nada quando ela chega;
- com a trava na mão, o JSON da versão do loader pedido é apagado se não for um JSON inteiro, e o motor o pede de novo. Falha de leitura não conta: o arquivo fica.

**Variáveis que mudam o Java por fora:** `_JAVA_OPTIONS`, `JAVA_TOOL_OPTIONS` e `JDK_JAVA_OPTIONS` são retiradas do jogo, do servidor local, do instalador do servidor e dos processors, como a validação do Java já fazia (`warden_java::JAVA_ENV_OVERRIDES`). Um `-Xmx` em `_JAVA_OPTIONS` vence o da linha de comando e anulava a memória escolhida no Warden. O que o próprio Warden põe no ambiente do comando continua valendo.

## Alternativas consideradas

- **Soltar a trava ao cancelar:** duas instalações escreveriam no mesmo armazenamento ao mesmo tempo.
- **Interromper o lote e o processor no cancelamento:** resolveria também a espera depois de cancelar numa conexão lenta, mas pede um ponto de cancelamento novo por todo o motor. Com os prazos, a espera tem fim.
- **Prazo para a instalação inteira:** a primeira de uma conexão lenta demora legitimamente.
- **Os limites do teste numa opção do app:** a função `portablemc::shorten_read_timeout` existe só para os testes automáticos; o app não a chama.

## Consequências

- Uma conexão tão lenta que passe 30 s sem entregar nada a um dos 40 downloads simultâneos agora falha, depois das novas tentativas, em vez de insistir. Testar de novo continua de onde parou.
- Cancelar durante um processor ainda faz a instalação seguinte esperar o fim dele, agora por no máximo 10 minutos.
- O motor encerra só o processo do processor, não os filhos dele, e um processor continua vivo se o Warden fechar no meio: a cópia do motor não usa a árvore de processos da `warden-launcher`.
- Quem usava `JAVA_TOOL_OPTIONS` de propósito no sistema usa agora os argumentos do perfil de teste.
