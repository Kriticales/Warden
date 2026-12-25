# ADR-0081: o "Limpar" da higiene usa a Lixeira para o que o histórico não guarda

- **Status:** aceita · **Data:** 2026-12-24 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achado proj-atualizar-1) · **Complementa:** [ADR-0009](0009-exportacao-nativa-e-separacao.md) e a ARCHITECTURE §6.4, §6.5 e §11

## Contexto

O "Limpar" (T04, Exportar e Publicar) cria um ponto de segurança e apaga os itens marcados. A tela dizia "Nada some sem volta".

O ponto de segurança só guarda o que o `.gitignore` não exclui, mais o que já está no histórico. O `.gitignore` do Warden e a lista da higiene saem dos mesmos padrões. Por isso, quase tudo o que a higiene aponta por padrão (mundos, capturas de tela, mods desligados, cópias `.bak`) ficava fora do ponto e era apagado de vez.

## Decisão

- **O que o ponto de segurança guarda** é apagado pela `PackTransaction`, como antes.
- **O que ele não guarda** vai para a Lixeira do sistema (crate `trash`, a mesma do Apagar pack). A lista sai da própria árvore que o ponto grava, e não de uma segunda leitura das regras do `.gitignore`.
- **Uma pasta sem nenhum arquivo no ponto** vai inteira, para voltar inteira.
- **A Lixeira vem depois da transação**, porque não entra na reversão dela. Em seguida roda outro `refresh`: um item que só o `.gitignore` exclui ainda estava no disco no primeiro e ficaria no índice sem existir.
- **Se a Lixeira recusar um item**, ele fica no disco, o resto da limpeza vale e o comando devolve `TRASH_FAILED` com o caminho. O Warden nunca troca a Lixeira por exclusão definitiva.
- **Repetir a mesma lista é seguro.** Um caminho escolhido que não existe mais no disco conta como já limpo; se o índice ainda o lista, ele é atualizado. Um caminho que existe e não é achado da higiene continua recusado.
- **Pastas que ficam sem nenhum arquivo** são removidas com `remove_dir`, que não apaga conteúdo. Como o envio à Lixeira, essa remoção não passa pela `PackTransaction`: não há conteúdo a reverter.

## Alternativas consideradas

- **Pôr os arquivos ignorados à força no ponto de segurança:** um mundo grande incharia o repositório do pack para sempre.
- **Mandar tudo para a Lixeira:** encheria a Lixeira com o que o Histórico já devolve.
- **Só desmarcar mundos e capturas nos diálogos:** não protege os outros itens nem quem marcar à mão. As caixas marcadas por padrão são critério da SPEC (T04) e não mudam aqui.

## Consequências

- Recuperar pode exigir olhar em dois lugares; a mensagem de fim da limpeza cita os dois.
- Mundos grandes continuam ocupando disco até a Lixeira ser esvaziada.
- No Windows, quando a Lixeira não aceita um item (unidade de rede, tamanho), a crate pede ao sistema que avise antes de destruir (`FOF_WANTNUKEWARNING`). Se a pessoa confirmar nesse aviso do Windows, a exclusão é definitiva por escolha dela.

## Nota (24/12/2026): vale também para o Remover

Achado acab-10 da mesma revisão. O Remover (T06) apagava de vez o arquivo local que o `.gitignore` do pack exclui (um pack importado com `*.jar` na lista, por exemplo).

- Removendo um item ou vários, esse arquivo vai para a Lixeira depois da transação, pelas mesmas regras acima: outro `refresh` em seguida, `TRASH_FAILED` na recusa e nunca exclusão definitiva.
- O `.pw.toml` de um mod de loja continua saindo pela transação: ele só aponta para um arquivo que se baixa de novo.
- O que conta como guardado, e o arquivo que o `.gitignore` não exclui, estão na nota "o Remover e as versões salvas", abaixo.

## Nota (25/12/2026): atalhos de pasta e de arquivo

Achado acab-13 da mesma revisão. A verificação aponta links simbólicos e junções, mas o Limpar recusava a lista inteira quando um deles levava para fora do pack ou estava quebrado, e pulava sem aviso o que levava para uma pasta de dentro.

- **Sai só o atalho.** O destino nunca é seguido, apagado nem mandado para a Lixeira.
- **O atalho não volta** pelo Histórico nem pela Lixeira. Ele não tem conteúdo próprio; o caminho e o destino ficam no registro do app, para quem quiser refazê-lo.
- **O que o índice ainda lista por baixo do atalho** (a pasta foi movida e o atalho ficou no lugar) sai só do índice. O Warden não procura o arquivo no disco, porque o caminho levaria ao destino.
- **Os atalhos saem antes do ponto de segurança e da transação**, sem reversão se um dos dois falhar: tanto o ponto quanto o `packwiz refresh` falham enquanto existe um atalho de pasta que nenhum arquivo de ignorar exclui. A lista inteira é conferida antes, então uma escolha recusada não muda nada.
- **Continuam recusados**, com o caminho no detalhe do erro: o atalho que não foi marcado dentro de uma pasta marcada, e o que está no lugar de `pack.toml`, `index.toml`, `.packwizignore` ou `.gitignore`.

## Nota (25/12/2026): mundos e capturas de tela vêm desmarcados

Achados acab-74 e acab-75 da mesma revisão. O dono decidiu (decisão 13 da revisão, resposta A) que as pastas `saves/` e `screenshots/` vêm desmarcadas no Limpar, e quem quiser limpar marca. Isso muda o padrão que esta ADR tinha deixado como estava; o resto dela continua valendo, também para as duas pastas quando a pessoa as marca.

- **Vale nos três diálogos com caixas** (Abrir pack, aviso do cabeçalho e Exportar). Os outros itens continuam marcados, e também o arquivo dessas pastas que só o índice lista: não há nada no disco a perder.
- **Em Publicar não há caixas:** o Limpar deixa as duas pastas no computador e as tira só do que vai para os jogadores, completando o `.packwizignore` e atualizando o índice.
- **A escolha é da interface.** O comando `pack_hygiene_fix` continua recebendo a lista de caminhos.

## Nota (25/12/2026): o Remover e as versões salvas

Achado acab-64 da mesma revisão. O dono decidiu (decisão 4 da revisão, resposta A): "Mandar para a Lixeira do Windows todo arquivo que você mesmo colocou e que o histórico ainda não guarda, removendo um ou vários." Antes, a pergunta era se o arquivo entraria num ponto de segurança. Remover um item só não cria ponto, então o arquivo próprio ainda não salvo sumia de vez.

- **Colocado pela pessoa:** arquivo local, item só com link direto e `.pw.toml` que não se lê. Com os dois últimos se perderia o link ou o texto escrito à mão. O mod de loja válido não conta: ele se adiciona de novo.
- **Guardado:** alguma versão salva (a tag `v<SemVer>`, alcançável ou não) tem o mesmo caminho com o conteúdo que está no disco agora, comparado byte a byte. Ponto de segurança e commit sem versão não contam.
- **Vai para a Lixeira** o que a pessoa colocou, existe no disco e não está guardado. Removendo vários, o ponto de segurança continua sendo criado; o arquivo pode ficar nos dois lugares.
- **Versões que não podem ser lidas**, ou arquivo que não pôde ser comparado, contam como não guardados.
- **A confirmação diz como cada item volta** (`RemovalPlan.recovery`): pelo Histórico, pela Lixeira ou adicionando de novo. É só aviso: quem remove confere de novo.
