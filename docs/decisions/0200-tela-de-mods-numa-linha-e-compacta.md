# ADR-0200: tela de Mods com os filtros numa linha e a tabela compacta

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** pedido do dono (reformulação das telas, achado tela-5 da revisão de 24/12/2026)

## Contexto

O dono mandou refazer algumas telas e pediu que o app siga o resultado como inspiração, não como regra. Na tela de Mods, o desenho novo põe a busca, os filtros e **Ver como** numa linha só e aproveita melhor a largura.

Antes, cada filtro tinha a largura da sua opção mais comprida, e a barra quebrava em duas linhas até numa janela de 1366 px. As colunas da tabela seguiam o conteúdo das linhas à vista: mudavam de lugar ao rolar e não batiam de um grupo para o outro.

## Decisão

1. **Uma barra só:** busca, Tipo, Fonte, Lado, Mostrar, **Limpar filtros** (quando há filtro) e, no fim, **Ver como**. No Grafo, **Ver como** fica no mesmo lugar.
2. **Cada filtro tem a largura do valor escolhido** (`field-sizing: content`), e a busca ocupa a sobra. Se faltar espaço, o valor corta com reticências e fica inteiro na dica: ligar um filtro não empurra a lista para baixo.
3. **Colunas fixas** (`table-layout: fixed`), iguais em todos os grupos. O nome fica com a sobra. Nome, descrição e versão cortam com reticências, com o texto inteiro na dica.
4. **Linhas de 48 px,** em vez de 53 a 57. `ROW_HEIGHT` acompanha.
5. **O arquivo inválido usa a linha inteira,** porque não tem versão, fonte nem lado.
6. **Nome do grupo em Manrope, com a contagem num selo,** para não repetir o "Mods" em letra de pixel do título.
7. **As medidas seguem a largura da seção** (*container queries*), não a da janela. Até 920 px, a busca fica numa linha e os filtros com **Ver como** na de baixo.

## Alternativas consideradas

- **Linhas de 56 px, como no desenho novo:** é a altura que o app já tinha, e o pedido é de uma tabela mais compacta.
- **Uma linha também em 1024 px:** sobrariam menos de 100 px para a busca.
- **Tirar a linha pontilhada de "Lado",** como no desenho: ela mostra que o título tem uma explicação. Fica.

## Consequências

- Nenhuma função some, e a ordem do Tab segue a ordem visual.
- Onde o motor não conhece `field-sizing`, os filtros voltam à largura da opção mais comprida e encolhem para caber.
- As marcas ao lado do nome (Fixado, Fora do índice) descem para outra linha quando não cabem; essa linha fica mais alta.
