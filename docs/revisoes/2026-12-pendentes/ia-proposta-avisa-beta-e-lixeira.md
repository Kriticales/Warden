<!-- gerado por gera-pendentes.py -->

# A janela de aplicar uma proposta do Sculk avisa quando o mod é beta ou quando o arquivo vai para a Lixeira

- **Pacote:** `ia-proposta-avisa-beta-e-lixeira`
- **Gravidade mais alta:** média · **Achados:** 2 (gravidade: 2 médias)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** nada
- **Vem antes de:** [`abrir-e-criar-pack`](abrir-e-criar-pack.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/diagnostics/ai/proposals/ApplyDialog.tsx`: os ramos addMod e removeMod da prévia
- `apps/desktop/src/features/diagnostics/ai/proposals/Proposals.test.tsx`: casos novos, no fim

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Sem texto nem desenho novo: reaproveite dialogo.canal.* e as frases voltaLixeira / voltaVariosLixeira do RemoveDialog. As dependências que entram junto também mostram o canal. Uma versão final não mostra nada a mais.

## Achados

### pa-18: Sculk propõe adicionar mod que só tem beta ou alfa sem avisar

- **Gravidade:** média · **Esforço:** P · **Categoria:** mensagem-enganosa
- **Onde:** `apps/desktop/src/features/diagnostics/ai/proposals/ApplyDialog.tsx:123`
- **Também em:** `apps/desktop/src/features/diagnostics/ai/proposals/Proposals.test.tsx`

**Resumo.** Quando o Sculk propõe adicionar um mod que só tem versão de teste (beta ou alfa), a janela não avisa. Passa a avisar.

**O defeito.** Sculk propõe adicionar mod que só tem beta ou alfa sem avisar

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

O ramo addMod não olha channel; o changeVersion (linha 187) já mostra dialogo.canal. O plano já traz channel e outside_channel em cada nó (warden-project/src/add/plan.rs).

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: o ramo addMod do ApplyDialog não usa node.channel; dialogo.canal já existe e é usado em changeVersion.

**Quando acontece.** A pessoa aplica e entra uma alfa sem saber, mesmo com "só versões finais" nas Configurações.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** ApplyDialog.tsx: na lista de itens que entram, mostrar ao lado do nome a frase de canal que já existe para beta e alfa, também nas dependências. Sem texto nem desenho novos (reusa dialogo.canal.*).

**Teste que deve falhar antes do conserto.** Proposals.test.tsx: prévia addMod com channel "beta" deve mostrar "É uma versão beta". Hoje não mostra.

**Risco do conserto.** Nenhum relevante.

**De onde veio.** docs/versoes/1.1.3.md:196 (item notas-19 de pendentes/a/levantamento)

### pa-19: A proposta do Sculk de remover não diz que um arquivo próprio vai para a Lixeira

- **Gravidade:** média · **Esforço:** P · **Categoria:** mensagem-enganosa
- **Onde:** `apps/desktop/src/features/diagnostics/ai/proposals/ApplyDialog.tsx:161`
- **Também em:** `apps/desktop/src/features/diagnostics/ai/proposals/Proposals.test.tsx`

**Resumo.** Quando o Sculk propõe remover um arquivo que a própria pessoa colocou no pack, a janela não diz que ele vai para a Lixeira. Passa a dizer.

**O defeito.** A proposta do Sculk de remover não diz que um arquivo próprio vai para a Lixeira

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

O ramo removeMod mostra alvos, dependentes e sem uso, mas ignora plan.recovery, que já vem no RemovalPlan. O RemoveDialog normal mostra.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: o ramo removeMod ignora plan.recovery.

**Quando acontece.** O Sculk propõe remover um jar que a pessoa colocou à mão e nunca salvou: ela aplica sem saber que a volta é pela Lixeira.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** ApplyDialog.tsx: para alvos com way "trash", mostrar a frase que o RemoveDialog já usa (editor: voltaLixeira / voltaVariosLixeira). Sem contrato novo.

**Teste que deve falhar antes do conserto.** Proposals.test.tsx: prévia removeMod com recovery [{way: "trash"}] mostra "Lixeira". Hoje não.

**Risco do conserto.** Nenhum.

**De onde veio.** docs/versoes/1.1.3.md:236 (item notas-63 de pendentes/a/levantamento)
