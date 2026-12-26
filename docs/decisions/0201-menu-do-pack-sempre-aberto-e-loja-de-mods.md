# ADR-0201: menu do pack sempre aberto e a entrada "Loja de mods"

- **Status:** aceita · **Data:** 2026-12-26 · **Origem:** decisão do dono (achado dono-2612-2 da revisão de 24/12/2026) · **Substitui em parte:** [ADR-0036](0036-funcoes-avancadas-na-estrutura.md) (o menu recolhido na página de descoberta, mudança N6 da ESTRUTURA) e [ADR-0160](0160-menu-e-cabecalho-enxutos.md) (o menu recolhido que ela mantinha) · **Complementa:** [ADR-0026](0026-estrutura-de-navegacao.md)

## Contexto

Em 26/12/2026 o dono escreveu: "deixe a sidebar sempre aberta, coloque uma opção na sidebar, para abrir a 'Loja de mods'".

Até aqui, duas telas recolhiam o menu do pack para ícones, para sobrar largura: Adicionar (ESTRUTURA N6) e Configs. O Sensor Sculk já tinha deixado de fazer isso (ADR-0180). A página Adicionar só se abria pelos botões **Adicionar** da seção Mods.

## Decisão

1. **Menu sempre aberto.** O menu do pack tem 208 px, com ícone, nome e contador, em todas as telas do pack. O modo recolhido deixa de existir no app e no design system, sem opção para ligar.
2. **"Loja de mods", logo abaixo de Mods.** Abre a página que já existe (`/packs/$packId/adicionar`), com ícone, a descrição "Buscar e adicionar mods, resource packs e shaders" na dica e no leitor de tela, e sem contador. Enquanto a página está aberta, a entrada marcada é a Loja de mods, e não Mods.
3. **Continuam 6 seções.** A Loja de mods é um atalho para uma tela de Mods, não uma sétima seção: não tem contador nem conteúdo próprio. O título "Adicionar ao pack", "← Mods" e os botões **Adicionar** não mudam.
4. **Adicionar se arruma pela largura da coluna dos resultados** (*container query*), e não só pela da janela. Até 1000 px as colunas da tabela ficam mais juntas e o autor cede espaço ao nome do mod; até 860 px sai o Resumo; até 800 px o Tipo vira lista suspensa; até 680 px a linha do mod fica em dois andares e a busca desce o que não cabe.
5. **Configs cede largura das laterais ao editor.** Com Detalhes aberto, em até 1280 px, a árvore fica com 256 px e Detalhes com 240 px. Em até 1180 px, o controle de cada opção do formulário desce para baixo do texto.

## Alternativas consideradas

- **Esconder os filtros ou os Detalhes em janela estreita:** tiraria da tela o que hoje está à vista em 1024 px.
- **Uma sétima seção no registro das seções:** contadores e páginas de seção dependem desse registro, e a loja não é nem uma coisa nem outra.
- **Mudar o título da página para "Loja de mods":** o dono pediu a entrada no menu. O título diz o que a página faz e serve também a resource packs e shaders.

## Consequências

- O menu ocupa 152 px a mais do que o recolhido em Adicionar e Configs. Em 1024 px, com a coluna da direita aberta, os resultados ficam com 476 px e o editor de configs com 320 px.
- A barra do editor de Configs, com Detalhes aberto, cabe numa linha só a partir de 1518 px (antes, 1366). Abaixo disso usa duas linhas, com **Salvar** junto dos outros botões. Em 1024 px, com um arquivo alterado, **Salvar** pode descer sozinho para uma terceira linha; Detalhes já começa fechado abaixo de 1280 px.
- Abrir a pré-visualização estreita os resultados: em janelas de uns 1365 a 1450 px o Resumo sai, e de uns 1305 a 1390 px o Tipo vira lista suspensa; ao fechar, voltam. É de propósito: com os quatro botões do Tipo, o campo de busca ficaria com cerca de 180 px em 1366 px. Em 1920 px nada muda.
- O protótipo aprovado (`design/prototipo-final/`) usa os componentes do design system e ainda pede o menu recolhido na página de descoberta dele. Como a variante saiu, o protótipo passa a mostrar ali o menu aberto. Não é defeito, e os arquivos do protótipo não mudam.
- Uma tela nova do pack tem de caber ao lado de 208 px de menu.
