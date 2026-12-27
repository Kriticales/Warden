<!-- gerado por gera-pendentes.py -->

# "O que mudou durante o teste" diz quando um arquivo foi apagado ou quando não há texto para comparar

- **Pacote:** `captura-diz-a-verdade`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** `captura-arquivo-preso-nao-perde-a-lista` (já entrou), [`captura-descartar-diz-o-que-ficou`](captura-descartar-diz-o-que-ficou.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/capture/components/SideDiff.tsx`: pb-104: Quando exists é falso e baseExisted é verdadeiro sem base, mostrar "O arquivo não existe mais aqui." antes da frase de agora.
- `apps/desktop/src/i18n/pt-BR/captura.ts`: pb-104: só as frases deste achado
- `apps/desktop/src/features/capture/Capture.test.tsx`: pb-104: teste: Em Capture.test.tsx, esse caso: hoje só há a frase de texto não guardado.; pb-105: teste: Em Capture.test.tsx, base nula com beforeSha256 preenchido: hoje sai a diferença com tudo acrescentado.
- `apps/desktop/src/features/capture/components/TextDiffDialog.tsx`: pb-105: CaptureReview passa beforeSha256 e o equivalente do depois, que a tela já tem; com hash e sem texto, mostrar a frase "não guardou o texto", como…
- `apps/desktop/src/features/capture/components/CaptureReview.tsx`: pb-105: CaptureReview passa beforeSha256 e o equivalente do depois, que a tela já tem; com hash e sem texto, mostrar a frase "não guardou o texto", como…

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

A onda3 mexe antes nesta área (captura-arquivo-preso-nao-perde-a-lista e captura-descartar-diz-o-que-ficou): releia CaptureReview.tsx.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): captura.ts depois de captura-arquivo-preso-nao-perde-a-lista, captura-descartar-diz-o-que-ficou; Capture.test.tsx depois de captura-arquivo-preso-nao-perde-a-lista, captura-descartar-diz-o-que-ficou; CaptureReview.tsx depois de captura-descartar-diz-o-que-ficou.

## Achados

### pb-104: Conflito da captura não diz que o arquivo foi apagado no pack

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/capture/components/SideDiff.tsx:19-30`

**Resumo.** Num conflito, a tela não diz que o arquivo já foi apagado do pack.

**O defeito.** Conflito da captura não diz que o arquivo foi apagado no pack. Onde: apps/desktop/src/features/capture/components/SideDiff.tsx:19-30. Avisos do pacote: A onda3 mexe antes nesta área (captura-arquivo-preso-nao-perde-a-lista e captura-descartar-diz-o-que-ficou): releia CaptureReview.tsx.

**Quando acontece.** Arquivo grande apagado no pack durante o teste: a pessoa escolhe entre os dois lados sem saber que o do pack não existe mais.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: com exists falso e sem o texto do início, só aparece que o Warden não guardou o texto.

**Plano de conserto.** Quando exists é falso e baseExisted é verdadeiro sem base, mostrar "O arquivo não existe mais aqui." antes da frase de agora.

**Teste que deve falhar antes do conserto.** Em Capture.test.tsx, esse caso: hoje só há a frase de texto não guardado.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-16 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:46 (acab-captura-nao-perder-o-do-pack))

### pb-105: "Ver diferença" mostra o arquivo inteiro como novo quando o texto do início não foi guardado

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src/features/capture/components/TextDiffDialog.tsx:29 e 53-54`

**Resumo.** "Ver diferença" mostra o arquivo inteiro como novo quando o Warden só não guardou o texto antigo.

**O defeito.** "Ver diferença" mostra o arquivo inteiro como novo quando o texto do início não foi guardado. Onde: apps/desktop/src/features/capture/components/TextDiffDialog.tsx:29 e 53-54. Avisos do pacote: A onda3 mexe antes nesta área (captura-arquivo-preso-nao-perde-a-lista e captura-descartar-diz-o-que-ficou): releia CaptureReview.tsx.

**Quando acontece.** Arquivo de mais de 1 MB, ou fora das pastas guardadas, com uma linha mudada pelo jogo: a tela mostra todas as linhas como acrescentadas.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: basta um dos dois textos existir, e o outro vira vazio.

**Plano de conserto.** CaptureReview passa beforeSha256 e o equivalente do depois, que a tela já tem; com hash e sem texto, mostrar a frase "não guardou o texto", como SideDiff.

**Teste que deve falhar antes do conserto.** Em Capture.test.tsx, base nula com beforeSha256 preenchido: hoje sai a diferença com tudo acrescentado.

**Risco do conserto.** Arquivo criado de verdade no teste continua como novo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-17 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:54 (acab-captura-nao-perder-o-do-pack))
