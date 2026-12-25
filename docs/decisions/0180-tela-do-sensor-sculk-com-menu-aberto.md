# ADR-0180: tela do Sensor Sculk com o menu do pack aberto

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** pedido do dono (reformulação das telas, achado tela-4 da revisão de 24/12/2026) · **Substitui em parte:** [ADR-0064](0064-sensor-sculk-e-modo-por-pergunta.md) (item 2, o layout)

## Contexto

O dono mandou refazer algumas telas e pediu que o app siga o resultado como inspiração, não como regra. Na tela do Sensor Sculk, o desenho novo traz três mudanças: o menu do pack fica aberto, o topo tem o cabeçalho das outras telas com **Nova conversa** à direita, e a lista e a conversa usam o resto da largura.

A ADR-0064 recolhia o menu para ícones nesta tela, para sobrar largura. Com o menu aberto, a tela do Sculk fica com 772 a 816 px numa janela de 1024 px, e lista, conversa e gaveta **Detalhes** não cabem juntas.

## Decisão

1. **Menu do pack aberto.** A rota `/packs/$packId/ia` deixa de declarar `packMenu: 'compact'` e passa a declarar `contentWidth: 'full'`, como as outras telas em colunas.
2. **Cabeçalho de tela** (`PageHead`): "Sensor Sculk", a frase do menu e **Nova conversa** à direita. O botão sai da coluna de conversas. O formulário da conversa nova perde o título repetido.
3. **"Analisar um log" acompanha,** com o mesmo cabeçalho. O título, que só o leitor de tela ouvia, fica visível.
4. **As colunas seguem a largura da tela do Sculk,** com *container queries*, e não a da janela. A mesma regra vale com o menu de qualquer largura e sem menu.
5. **Em tela estreita, Detalhes toma o lugar da lista** enquanto está aberta. O X, o Esc e o botão **Detalhes** trazem a lista de volta, e **Nova conversa** continua no cabeçalho.
6. **O foco vai para o título da conversa** ao trocar de conversa. `focusPageTitle` prefere um título marcado como interno (`data-page-title="interno"`) ao título da tela, que ali não muda.

## Alternativas consideradas

- **Gaveta por cima da conversa na tela estreita:** esconde o trecho que os itens de "Tudo o que foi enviado" mostram ao clicar.
- **Manter o menu só nos ícones na janela estreita:** o menu mudaria de forma conforme a janela só nesta seção.
- **Tirar a linha à esquerda das respostas,** como no desenho novo: ela separa a resposta do Sculk do resto e foi aprovada na ADR-0064. Fica.

## Consequências

- Nenhuma função some e a lógica da conversa não muda.
- Os textos que a lista corta aparecem inteiros na dica.
- Mudar a largura do menu do pack não exige mexer no CSS do Sculk.
