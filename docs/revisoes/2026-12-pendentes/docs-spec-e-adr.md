<!-- gerado por gera-pendentes.py -->

# A especificação diz o que as telas mostram hoje

- **Pacote:** `docs-spec-e-adr`
- **Gravidade mais alta:** baixa · **Achados:** 6 (gravidade: 6 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `configs-pessoal-so-no-que-da-para-desfazer` (já entrou)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `docs/SPEC.md`: pb-187: só o trecho deste assunto (A SPEC T14 não diz que o cartão Saúde mostra 5 motivos e "Mostrar mais N"); pb-188: só o trecho deste assunto (A SPEC diz que "Tirar do pack…" aparece em qualquer arquivo do pack nos Detalhes); pb-189: só o trecho deste assunto (A SPEC não cita a CurseForge fora do ar entre os motivos do item desabilitado); pb-190: só o trecho deste assunto (A abertura do §10 da SPEC não diz de onde vieram D40 e D43)
- `docs/decisions/0130-projetos-vencidos-do-modrinth.md`: pb-191: só o trecho deste assunto (A ADR-0130 diz que qualquer resposta do Modrinth encerra o minuto sem rede, e…); pb-192: só o trecho deste assunto (A ADR-0130 não diz que as dependências também podem faltar no minuto depois de…)
- `crates/warden-modrinth/src/renewal.rs`: pb-191: Escrever "qualquer resposta com sucesso" na ADR e no comentário de failed_recently (renewal.rs).

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Só documento e um comentário em renewal.rs. A frase de "Tirar do pack…" muda antes na onda3 (configs-pessoal-so-no-que-da-para-desfazer, Marcar como pessoal): parta do texto dela. Não cite nada além do que o código faz. NÃO mexa em docs/versoes/.

## Achados

### pb-187: A SPEC T14 não diz que o cartão Saúde mostra 5 motivos e "Mostrar mais N"

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/SPEC.md:750`

**Resumo.** A especificação não conta que o cartão Saúde mostra 5 motivos e "Mostrar mais".

**O defeito.** A SPEC T14 não diz que o cartão Saúde mostra 5 motivos e "Mostrar mais N". Onde: docs/SPEC.md:750. Avisos do pacote: Só documento e um comentário em renewal.rs. A frase de "Tirar do pack…" muda antes na onda3 (configs-pessoal-so-no-que-da-para-desfazer, Marcar como pessoal): parta do texto dela. Não cite nada além do que o código faz. NÃO mexa em docs/versoes/.

**Quando acontece.** Quem seguir a SPEC pode tirar o corte achando que é defeito.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o item 1 da T14 não cita o corte. O código corta em 5 (HealthLosses.tsx:53).

**Plano de conserto.** Uma frase no item 1: "Uma categoria com mais de 5 motivos mostra os 5 primeiros e **Mostrar mais N**, que abre o resto no lugar; o mesmo vale para **Ignorados por você**."

**Teste que deve falhar antes do conserto.** Conferência: grep de "Mostrar mais" no item 1 da T14.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-26 (para-depois.md:250); registro-42 (docs/revisoes/2026-12-revisao-completa.md:240); s6-81 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3091,3096)

### pb-188: A SPEC diz que "Tirar do pack…" aparece em qualquer arquivo do pack nos Detalhes

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/SPEC.md:587`

**Reconferido em 27/12/2026.** Lendo a SPEC da 1.1.4, o defeito está resolvido em parte. A frase já remete à tabela ("onde valem (tabela abaixo)"), e a tabela ganhou a linha "Outro arquivo do pack". Falta só trocar o parêntese "(num arquivo que está no pack)" por um que diga onde a ação vale, como a tabela da própria SPEC diz.

**Resumo.** A especificação diz que "Tirar do pack…" aparece em qualquer arquivo, e só aparece nas configs.

**O defeito.** A SPEC diz que "Tirar do pack…" aparece em qualquer arquivo do pack nos Detalhes. Onde: docs/SPEC.md:587. Avisos do pacote: Só documento e um comentário em renewal.rs. A frase de "Tirar do pack…" muda antes na onda3 (configs-pessoal-so-no-que-da-para-desfazer, Marcar como pessoal): parta do texto dela. Não cite nada além do que o código faz. NÃO mexa em docs/versoes/.

**Quando acontece.** Contradição dentro da mesma tela da SPEC.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: a linha 587 diz "(num arquivo que está no pack)"; a tabela (605) e "O que não sai por aqui" (615) já dizem o certo. | Outra fonte (registro-43): Lido: a linha 587 diz "num arquivo que está no pack"; 605 e 615 dizem só pastas de configs.

**Plano de conserto.** Trocar por "(num arquivo do pack que está numa pasta de configs)". Fazer junto com o que o pa-29 (onda3) deixou, que muda a mesma frase.

**Teste que deve falhar antes do conserto.** Conferência por leitura.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdC-37 (para-depois.md:266); registro-43 (docs/revisoes/2026-12-revisao-completa.md:241); s6-25 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2828)

### pb-189: A SPEC não cita a CurseForge fora do ar entre os motivos do item desabilitado

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/SPEC.md:272`

**Resumo.** A especificação não cita a CurseForge fora do ar entre os motivos de um item desligado.

**O defeito.** A SPEC não cita a CurseForge fora do ar entre os motivos do item desabilitado. Onde: docs/SPEC.md:272. Avisos do pacote: Só documento e um comentário em renewal.rs. A frase de "Tirar do pack…" muda antes na onda3 (configs-pessoal-so-no-que-da-para-desfazer, Marcar como pessoal): parta do texto dela. Não cite nada além do que o código faz. NÃO mexa em docs/versoes/.

**Quando acontece.** O app já mostra esse estado e a SPEC só fala da falta de chave.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Acrescentar "ou com a CurseForge fora do ar" ao parêntese.

**Teste que deve falhar antes do conserto.** Só documento.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-123 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:2039-2040)

### pb-190: A abertura do §10 da SPEC não diz de onde vieram D40 e D43

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/SPEC.md:1525`

**Resumo.** A especificação não diz de onde vieram duas decisões suas.

**O defeito.** A abertura do §10 da SPEC não diz de onde vieram D40 e D43. Onde: docs/SPEC.md:1525. Avisos do pacote: Só documento e um comentário em renewal.rs. A frase de "Tirar do pack…" muda antes na onda3 (configs-pessoal-so-no-que-da-para-desfazer, Marcar como pessoal): parta do texto dela. Não cite nada além do que o código faz. NÃO mexa em docs/versoes/.

**Quando acontece.** Quem lê a SPEC não sabe a origem da D43. Só documentação.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o parágrafo conta a origem de D1 a D39, D41 e D42; D40 e D43 só estão na tabela (1568 e 1571).

**Plano de conserto.** Acrescentar que D43 é o pedido do dono de 26/12/2026 sobre pôr e tirar configs pela árvore, e a origem da D40, conferida na linha dela e no git.

**Teste que deve falhar antes do conserto.** Não há teste; cargo xtask check-docs continua verde.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: soltos-18 (acabamento/revisao-da-diferenca-113-resultado.json: cobertura (interface-moldura, ponto 7))

### pb-191: A ADR-0130 diz que qualquer resposta do Modrinth encerra o minuto sem rede, e não é assim

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/decisions/0130-projetos-vencidos-do-modrinth.md; crates/warden-modrinth/src/client.rs:154-171`
- **Também em:** `crates/warden-modrinth/src/client.rs:154-171`

**Resumo.** Um documento sobre o Modrinth diz uma regra que não é bem assim.

**O defeito.** A ADR-0130 diz que qualquer resposta do Modrinth encerra o minuto sem rede, e não é assim. Onde: docs/decisions/0130-projetos-vencidos-do-modrinth.md; crates/warden-modrinth/src/client.rs:154-171. Avisos do pacote: Só documento e um comentário em renewal.rs. A frase de "Tirar do pack…" muda antes na onda3 (configs-pessoal-so-no-que-da-para-desfazer, Marcar como pessoal): parta do texto dela. Não cite nada além do que o código faz. NÃO mexa em docs/versoes/.

**Quando acontece.** A internet volta e a primeira resposta é um 404: a lista continua mais um pouco só com o cache, ao contrário do que o documento diz.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: um 404 ou 400 volta como erro antes de answered().

**Plano de conserto.** Escrever "qualquer resposta com sucesso" na ADR e no comentário de failed_recently (renewal.rs). Não mudar o código: a espera é de no máximo 1 minuto.

**Teste que deve falhar antes do conserto.** Só documento: cargo xtask check-docs.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-28 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:293 (acab-modrinth-lista-sem-rede))

### pb-192: A ADR-0130 não diz que as dependências também podem faltar no minuto depois de uma queda

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** documentos
- **Onde:** `docs/decisions/0130-projetos-vencidos-do-modrinth.md (Consequências); crates/warden-project/src/remove.rs:111-133`
- **Também em:** `crates/warden-project/src/remove.rs:111-133`

**Resumo.** O mesmo documento não conta um efeito para as dependências.

**O defeito.** A ADR-0130 não diz que as dependências também podem faltar no minuto depois de uma queda. Onde: docs/decisions/0130-projetos-vencidos-do-modrinth.md (Consequências); crates/warden-project/src/remove.rs:111-133. Avisos do pacote: Só documento e um comentário em renewal.rs. A frase de "Tirar do pack…" muda antes na onda3 (configs-pessoal-so-no-que-da-para-desfazer, Marcar como pessoal): parta do texto dela. Não cite nada além do que o código faz. NÃO mexa em docs/versoes/.

**Quando acontece.** No minuto depois de uma falha, remover um mod sem jar local pode não listar quem depende dele. Sem rede já era assim.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: direct_dependencies usa modrinth_versions, que nesse minuto lê só o cache; a ADR cita só ícone, resumo e versão.

**Plano de conserto.** Acrescentar uma frase às Consequências. O mesmo commit do item anterior da ADR.

**Teste que deve falhar antes do conserto.** Só documento: cargo xtask check-docs.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-29 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:291,300 (acab-modrinth-lista-sem-rede))
