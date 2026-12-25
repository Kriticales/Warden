# ADR-0170: Meus packs na largura toda, com nome legível e selos de situação

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** decisão do dono (reformulação das telas, 25/12/2026; achado tela-3)

## Contexto

O dono mandou redesenhar algumas telas e pediu para aplicar o resultado no app, "mais como inspiração, não como regra". Em Meus packs, a lista ficava numa coluna de até 1600 px, o nome do pack vinha em fonte pixel, a situação era texto colorido solto, e o pack com a pasta não encontrada ocupava uma linha mais alta, com os botões empilhados.

## Decisão

- **Largura:** Meus packs ocupa a janela toda, com a margem normal da área principal (`AppPage width="full"`). Muda, só para esta tela, a coluna de até 1600 px da D38.
- **Nome do pack** na lista em Manrope negrito. O nome no cabeçalho do pack aberto continua em pixel.
- **Situação em selos** (`.tag` com ícone e palavra): resultado do último teste, faixa da saúde (a nota fica ao lado) e o estado do pack que não abre.
- **Pack que não abre** (pasta não encontrada ou `pack.toml` ilegível): o nome com o caminho embaixo e, numa célula só, o selo, o motivo e as ações. Assim os botões dele não alargam a coluna do **Abrir** dos outros packs.
- **Falta de espaço:** a coluna do nome encolhe e corta com reticências; o texto inteiro fica na dica. Em 1024 px o motivo do pack que não abre pode ocupar mais de uma linha, e a faixa da saúde mostra só o ícone, com a palavra na dica e no leitor de tela.

## Do desenho recebido, o que não entrou

- **A data ao lado do resultado do último teste:** o registro de packs guarda só o resultado. Mostrar a data exigiria mudar o dado gravado, fora desta mudança, que é só de interface.
- **"na pasta Documents\Warden" no resumo:** os packs podem estar em pastas diferentes.
- **"Duplicar" no menu ⋯:** é função nova, não desenho.

## Consequências

- `.packrow*` e `.health--sm` mudam em `design/system/components.css` e na galeria. No app, só Meus packs usa essas classes.
- O protótipo antigo (`design/prototipo-final/`) usa os mesmos arquivos e passa a mostrar a linha nova.
