# ADR-0160: menu do pack e cabeçalho de página mais enxutos

- **Status:** aceita (o menu recolhido deixou de existir: [ADR-0201](0201-menu-do-pack-sempre-aberto-e-loja-de-mods.md)) · **Data:** 2026-12-25 · **Origem:** decisão do dono (pedido de reformular as telas, 25/12/2026; itens tela-1 e tela-2)

## Contexto

O dono mandou redesenhar algumas telas e pediu para trazer o resultado ao app "mais como inspiração, não como regra". Duas mudanças valem para todas as telas do pack:

- O menu lateral tinha 252 px, e cada seção mostrava o nome e uma descrição que quebrava em duas linhas.
- O cabeçalho de página punha o título em cima do resumo, com respiro em volta, e empurrava o conteúdo para baixo.

## Decisão

**Menu do pack**

- Cada seção é uma linha de 44 px: ícone, nome em pixel e contador. O menu tem 208 px em qualquer largura de janela.
- A descrição sai da tela e vira a dica do item (mouse e foco do teclado). O leitor de tela a recebe por `aria-describedby`, separada do nome.
- O menu recolhido para ícones não muda, e quem decide usá-lo continua sendo a rota.

**Cabeçalho de página** (`PageHead`)

- Uma faixa de 56 px (`--size-page-head`) encostada no topo da área principal: título, resumo na mesma linha, ações à direita e uma linha embaixo.
- A linha atravessa a área principal inteira. O título continua alinhado à coluna de conteúdo, também em telas largas.
- Quando falta espaço, o resumo encolhe primeiro, com reticências; o texto inteiro fica na dica (`title`) e no documento. Se título e ações ainda não couberem, as ações descem para uma segunda linha; com um título que ocupa a linha toda, o resumo também desce. Nenhuma ação some.
- As propriedades do componente são as mesmas: nenhuma tela precisou mudar.

## Alternativas consideradas

- **Recolher o menu para ícones abaixo de 1180 px**, como no protótipo: esconderia nome e contador na janela menor sem necessidade, porque 208 px já é menos do que o menu tinha.
- **Esconder o resumo abaixo de 1180 px**, como no protótipo: ele traz informação que só está ali, como a porta do servidor de teste.
- **Faixa fixa ao rolar**, como no protótipo: tiraria altura das listas em janela baixa e poderia cobrir o item em foco. A faixa rola com a página, como antes.
- **Tirar o cabeçalho de dentro da coluna de conteúdo:** exigiria mudar todas as telas que o usam.

## Consequências

- Muda a regra "descrição sempre visível" de `docs/design/ESTRUTURA.md` (princípio 6).
- Quem não conhece uma seção precisa apontar para ela ou focá-la para ler a descrição.
- Um elemento colocado antes do `PageHead`, dentro da mesma tela, tira a faixa do topo: ela fica abaixo dele, sem sobrepor.
