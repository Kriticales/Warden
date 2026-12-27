<!-- gerado por gera-pendentes.py -->

# O documento de desempenho tem os números do Windows e não acusa estouro que não existe

- **Pacote:** `docs-desempenho`
- **Gravidade mais alta:** baixa · **Achados:** 5 (gravidade: 5 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `packs-janela-nao-trava` (já entrou), `export-copia-e-indice` (já entrou), `instance-copia-e-cache` (já entrou), [`versoes-remover-sem-ler-tudo`](versoes-remover-sem-ler-tudo.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-project/benches/pack_grande.rs`: pb-193: Mostrar essa linha como comparação, sem a meta de 1 s; a leitura em lote, usada pelo app, mantém a meta.
- `crates/warden-packwiz/benches/comum/medida.rs`: pb-193: só uma função irmã de resumir, que mede e imprime a linha sem meta; resumir não muda
- `docs/DESEMPENHO.md`: pb-194: só o trecho deste assunto (Falta o número do Windows na medida "linha de um pack nunca salvo"); pb-195: só o trecho deste assunto (Falta o número do Windows da lista de Configs); pb-196: só o trecho deste assunto (O documento de desempenho diz que o que não mudou ficou igual e omite uma…); pb-197: só o trecho deste assunto (DESEMPENHO.md diz no presente que os Shaders não são virtualizados, e o próprio…)

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Depois de instance-copia-e-cache, export-copia-e-indice e packs-janela-nao-trava, que mexem no mesmo documento. Confira cada número no registro da execução (gh, só leitura) antes de escrever. Nenhuma meta muda. pb-193: quem imprime "ESTOUROU" é resumir, em crates/warden-packwiz/benches/comum/medida.rs, usado por seis crates: não mude resumir. Acrescente ali uma função irmã que mede igual e imprime a linha como comparação, sem meta e sem estado ("A-04 | … | comparação, sem meta"), e use-a só para "um read_file por arquivo" (hoje as duas linhas saem do mesmo laço em pack_grande.rs).

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): pack_grande.rs depois de versoes-remover-sem-ler-tudo.

## Achados

### pb-193: Medição de desempenho acusa "ESTOUROU" num caminho que o app não usa

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `crates/warden-project/benches/pack_grande.rs:419-421; crates/warden-packwiz/benches/comum/medida.rs:42`
- **Também em:** `crates/warden-packwiz/benches/comum/medida.rs:42`

**Resumo.** A medição de desempenho acusa "ESTOUROU" num caminho que o app não usa.

**O defeito.** Medição de desempenho acusa "ESTOUROU" num caminho que o app não usa. Onde: crates/warden-project/benches/pack_grande.rs:419-421; crates/warden-packwiz/benches/comum/medida.rs:42. Avisos do pacote: Depois de instance-copia-e-cache, export-copia-e-indice e packs-janela-nao-trava, que mexem no mesmo documento. Confira cada número no registro da execução (gh, só leitura) antes de escrever. Nenhuma meta muda.

**Quando acontece.** O resumo A-04 da CI pode mostrar estouro em toda rodada para "um read_file por arquivo", que é só comparação.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Mostrar essa linha como comparação, sem a meta de 1 s; a leitura em lote, usada pelo app, mantém a meta. Quem imprime "ESTOUROU" é resumir, em crates/warden-packwiz/benches/comum/medida.rs, usado por seis crates: não mude resumir. Acrescente ali uma função irmã que mede igual e imprime a linha como comparação, sem meta e sem estado ("A-04 | … | comparação, sem meta"), e use-a só para "um read_file por arquivo" (hoje as duas linhas saem do mesmo laço em pack_grande.rs).

**Teste que deve falhar antes do conserto.** Rodar o benchmark: a linha de comparação não traz meta nem ESTOUROU.

**Risco do conserto.** Nenhuma conferência enfraquece: o resumo só informa, e o caminho real mantém a meta.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-47 (&lt;registros da revisão&gt;/para-depois.md:167); s3-91 (pendentes/sobras-2612.md:1440-1441)

### pb-194: Falta o número do Windows na medida "linha de um pack nunca salvo"

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/DESEMPENHO.md (linha da data de "Alterado em")`

**Resumo.** Falta o número do Windows numa medida.

**O defeito.** Falta o número do Windows na medida "linha de um pack nunca salvo". Onde: docs/DESEMPENHO.md (linha da data de "Alterado em"). Avisos do pacote: Depois de instance-copia-e-cache, export-copia-e-indice e packs-janela-nao-trava, que mexem no mesmo documento. Confira cada número no registro da execução (gh, só leitura) antes de escrever. Nenhuma meta muda.

**Quando acontece.** O leitor do documento acha que falta medir.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): A medida já existe: Testes longos 51953423878 (26/12, commit 5037aa18), tarefa "Windows · desempenho (release)": mediana 67,3 ms, pior 76,6 ms, meta 1.000 ms. O documento ainda diz que o número "sai na próxima execução".

**Plano de conserto.** Trocar a última frase do parágrafo pelo número, com a execução e a data. Só documentação.

**Teste que deve falhar antes do conserto.** Conferência: a frase "O número do Windows sai na próxima execução" não existe mais no arquivo.

**Risco do conserto.** Nenhum. instance-copia-e-cache e export-copia-e-indice também mexem neste arquivo: juntar depois deles.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-18 (para-depois.md:235); s4-135 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2083)

### pb-195: Falta o número do Windows da lista de Configs

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/DESEMPENHO.md`

**Resumo.** Falta o número do Windows da lista de Configs.

**O defeito.** Falta o número do Windows da lista de Configs. Onde: docs/DESEMPENHO.md. Avisos do pacote: Depois de instance-copia-e-cache, export-copia-e-indice e packs-janela-nao-trava, que mexem no mesmo documento. Confira cada número no registro da execução (gh, só leitura) antes de escrever. Nenhuma meta muda.

**Quando acontece.** O documento promete o número e ele já existe.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. O ramo do teste que só roda no Windows passou na CI.

**Plano de conserto.** Preencher com mediana 161,5 ms e pior 222,1 ms (meta: menos de 1 s), do job 160630206068 da execução 51953423878, de 26/12/2026.

**Teste que deve falhar antes do conserto.** Só documento; conferir os números no log do job.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-111 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2009)

### pb-196: O documento de desempenho diz que o que não mudou ficou igual e omite uma variação

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/DESEMPENHO.md:203`

**Resumo.** O documento diz que tudo ficou igual e omite uma variação.

**O defeito.** O documento de desempenho diz que o que não mudou ficou igual e omite uma variação. Onde: docs/DESEMPENHO.md:203. Avisos do pacote: Depois de instance-copia-e-cache, export-copia-e-indice e packs-janela-nao-trava, que mexem no mesmo documento. Confira cada número no registro da execução (gh, só leitura) antes de escrever. Nenhuma meta muda.

**Quando acontece.** Quem compara medidas no futuro toma como ganho ou perda o que é ruído da máquina.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Trocar por: "medidas de controle na mesma execução: Meus packs 174 e 172 ms; inventário 35 e 36 ms; atualizar índice 364 e 298 ms (ruído da máquina compartilhada)".

**Teste que deve falhar antes do conserto.** Só documento.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-110 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2005-2006)

### pb-197: DESEMPENHO.md diz no presente que os Shaders não são virtualizados, e o próprio parágrafo desmente

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/DESEMPENHO.md:178`

**Resumo.** O documento diz no presente algo que já mudou.

**O defeito.** DESEMPENHO.md diz no presente que os Shaders não são virtualizados, e o próprio parágrafo desmente. Onde: docs/DESEMPENHO.md:178. Avisos do pacote: Depois de instance-copia-e-cache, export-copia-e-indice e packs-janela-nao-trava, que mexem no mesmo documento. Confira cada número no registro da execução (gh, só leitura) antes de escrever. Nenhuma meta muda.

**Quando acontece.** Só documentação: quem lê o começo entende o contrário do que o código faz.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o título ainda é "O que ainda pesa (não mexido)" e a segunda frase diz que o grupo de 50 linhas "fica abaixo do mínimo (80)"; o fim diz que o mínimo já é 40.

**Plano de conserto.** Pôr o começo no passado ("ficava abaixo do mínimo, então 80, e entrava inteiro") e trocar "não mexido" por "mexido em parte depois da 1.1.1".

**Teste que deve falhar antes do conserto.** Não há teste; revisão do texto.

**Risco do conserto.** Nenhum. Outros pacotes têm este arquivo na posse.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-65 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2996)
