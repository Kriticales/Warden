<!-- gerado por gera-pendentes.py -->

# O console do teste mostra sempre as últimas linhas

- **Pacote:** `console-leitura`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/test/console/Console.tsx`: pb-102: Observar a altura do log (ResizeObserver, com guarda para quando não existe, como em TitleBar.tsx:264) e, se estiver acompanhando, rolar de novo para…; pb-103: Desabilitar Pausar enquanto não há linhas.
- `apps/desktop/src/features/test/console/Console.test.tsx`: pb-102: teste: Em Console.test.tsx, com um ResizeObserver simulado: disparar a mudança de altura com o acompanhamento ligado chama a rolagem para o fim…; pb-103: teste: Console.test.tsx: com zero linhas, o botão deve estar desabilitado; hoje aceita o clique.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Não pode despausar o console nem brigar com quem arrasta a barra.

## Achados

### pb-102: Quando um aviso aparece durante o teste, as últimas linhas do console ficam escondidas

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/test/console/Console.tsx:472-477`

**Resumo.** Quando um aviso aparece durante o teste, as últimas linhas do console ficam escondidas.

**O defeito.** Quando um aviso aparece durante o teste, as últimas linhas do console ficam escondidas. Onde: apps/desktop/src/features/test/console/Console.tsx:472-477. Avisos do pacote: Não pode despausar o console nem brigar com quem arrasta a barra.

**Quando acontece.** O jogo para de escrever e um aviso aparece acima do console. O log encolhe e a última linha, que costuma ser a importante, fica abaixo da borda até chegar outra.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, por leitura: o efeito que volta ao fim só depende de rows.length e lastSeq; a mudança de altura do log não o chama.

**Plano de conserto.** Observar a altura do log (ResizeObserver, com guarda para quando não existe, como em TitleBar.tsx:264) e, se estiver acompanhando, rolar de novo para a última linha.

**Teste que deve falhar antes do conserto.** Em Console.test.tsx, com um ResizeObserver simulado: disparar a mudança de altura com o acompanhamento ligado chama a rolagem para o fim; pausado, não chama.

**Risco do conserto.** Não pode despausar nem brigar com quem está arrastando a barra.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s5-85 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2510)

### pb-103: Pausar o console antes da primeira linha mostra "Nenhuma linha ainda"

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/test/console/Console.tsx:184-186, 331-340`

**Resumo.** Pausar o console antes da primeira linha mostra "Nenhuma linha ainda".

**O defeito.** Pausar o console antes da primeira linha mostra "Nenhuma linha ainda". Onde: apps/desktop/src/features/test/console/Console.tsx:184-186, 331-340. Avisos do pacote: Não pode despausar o console nem brigar com quem arrasta a barra.

**Quando acontece.** A pessoa pausa logo ao abrir: as linhas chegam e a tela segue dizendo que não há nenhuma.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim.

**Plano de conserto.** Desabilitar Pausar enquanto não há linhas.

**Teste que deve falhar antes do conserto.** Console.test.tsx: com zero linhas, o botão deve estar desabilitado; hoje aceita o clique.

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-27 (&lt;registros da revisão&gt;/para-depois.md:40); s6-92 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3143,3155)
