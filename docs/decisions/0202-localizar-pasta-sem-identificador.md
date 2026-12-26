# ADR-0202: "Localizar…" aceita a pasta de um pack que nunca recebeu o identificador

- **Status:** aceita · **Data:** 2026-12-26 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achados proj-busca-registro-9 e f-inicio-meus-packs-4); complementa a [0021](0021-layout-em-disco.md)

## Contexto

Um pack aberto com o git fora de uma branch, ou no meio de um merge, abre só para leitura: entra na lista com um identificador, mas nada é escrito na pasta. Se ela mudasse de lugar depois, "Localizar…" a recusava como se fosse de outro pack, porque só aceitava o identificador igual. O CA-T02-02 não faz essa exceção. Com uma cópia aberta só para leitura era o mesmo: a pasta dela continua com o identificador do original.

## Decisão

"Localizar…" aceita a pasta escolhida quando:

1. o identificador nela é o do registro (como antes);
2. ela não tem identificador (sem `.warden/project.toml`, ou sem a chave `id`) e o nome do `pack.toml` é o último nome conhecido do pack;
3. o identificador nela é o que o registro guardou em `folderId` ao abrir a cópia só para leitura, e a pasta do original, se ele está na lista, e as das outras cópias dele continuam no lugar. Com alguma delas perdida, a pasta pode ser a dela, e a dúvida é recusada.

A pasta de outro pack da lista continua recusada. Aceita a pasta, o identificador certo é gravado nela se o git deixa escrever, **antes** de mudar o registro: até ali ela não é de nenhum pack da lista, e a gravação não precisa da trava do pack. Se a gravação falhar, a falha vai para o log e o pack é localizado do mesmo jeito.

## Alternativas consideradas

- Gravar o identificador ao abrir a tela do pack, quando o git volta ao normal: seria uma escrita na pasta que ninguém pediu, com trava, e uma alteração não salva a mais no git.
- Aceitar qualquer pasta escolhida à mão: um engano ligaria os testes e as preferências de um pack a outro.

## Consequências

- Outro pack com o mesmo nome e sem identificador, escolhido à mão, é aceito. O risco foi aceito porque a pessoa escolhe a pasta.
- Um pack renomeado fora do Warden e ainda sem identificador não é reconhecido.
- **Abrir pack** não usa o nome: a pasta movida e sem identificador, aberta por ali, ainda entra na lista como outro pack.
