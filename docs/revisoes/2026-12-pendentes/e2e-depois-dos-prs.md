<!-- gerado por gera-pendentes.py -->

# Os testes de tela não usam a Lixeira de verdade e mostram o erro certo

- **Pacote:** `e2e-depois-dos-prs`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** [`e2e-reabrir-espera-o-app-fechar`](e2e-reabrir-espera-o-app-fechar.md) (pendente), [`moldura-e-avisos`](moldura-e-avisos.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/wdio.conf.ts`: pb-178: Guardar o primeiro erro; se já houver um, registrar a falha do rmSync no stderr sem lançá-la. Sem erro anterior, ela continua reprovando.; pb-179: No Linux, abrir o app com XDG_DATA_HOME numa pasta temporária em wdio.conf.ts.
- `apps/desktop/e2e/packs.e2e.ts`: pb-179: teste: packs.e2e.ts: a pasta apagada aparece na Lixeira temporária.
- `apps/desktop/e2e/export.e2e.ts`: pb-179: teste: packs.e2e.ts: a pasta apagada aparece na Lixeira temporária.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

SÓ DEPOIS DO TREM DOS PRS (nº 2 a 9): os dois achados mexem em apps/desktop/wdio.conf.ts. A onda3 (e2e-reabrir-espera-o-app-fechar) mexe antes nesse arquivo. A conferência da trava não pode enfraquecer: sem erro anterior, a falha ao apagar a pasta continua reprovando.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): wdio.conf.ts depois de e2e-reabrir-espera-o-app-fechar; export.e2e.ts depois de moldura-e-avisos.

## Achados

### pb-178: E2E no Windows: erro ao apagar a pasta esconde a violação da trava

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/wdio.conf.ts:261-272`

**Resumo.** No Windows, um erro ao apagar uma pasta de teste esconde o erro importante.

**O defeito.** E2E no Windows: erro ao apagar a pasta esconde a violação da trava. Onde: apps/desktop/wdio.conf.ts:261-272. Avisos do pacote: SÓ DEPOIS DO TREM DOS PRS (nº 2 a 9): os dois achados mexem em apps/desktop/wdio.conf.ts. A onda3 (e2e-reabrir-espera-o-app-fechar) mexe antes nesse arquivo. A conferência da trava não pode enfraquecer: sem erro anterior, a falha ao apagar a pasta continua reprovando.

**Quando acontece.** No Windows um arquivo preso faz rmSync falhar no finally; o log da CI mostra esse erro e não a violação que importa.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim.

**Plano de conserto.** Guardar o primeiro erro; se já houver um, registrar a falha do rmSync no stderr sem lançá-la. Sem erro anterior, ela continua reprovando.

**Teste que deve falhar antes do conserto.** Conferir com uma violação forçada e uma pasta que não apaga: a mensagem da violação deve aparecer.

**Risco do conserto.** Não enfraquecer a conferência. Choca com os PRs abertos da CI que mexem em wdio.conf.ts: fazer depois deles.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-34 (&lt;registros da revisão&gt;/para-depois.md:52); s3-63 (pendentes/sobras-2612.md:1320-1321)

### pb-179: Testes do app inteiro mandam packs para a Lixeira real da máquina

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** testes
- **Onde:** `apps/desktop/e2e/packs.e2e.ts; apps/desktop/e2e/export.e2e.ts:161`
- **Também em:** `apps/desktop/e2e/export.e2e.ts:161`

**Resumo.** Os testes de tela mandam packs de mentira para a Lixeira de verdade do computador.

**O defeito.** Testes do app inteiro mandam packs para a Lixeira real da máquina. Onde: apps/desktop/e2e/packs.e2e.ts; apps/desktop/e2e/export.e2e.ts:161. Avisos do pacote: SÓ DEPOIS DO TREM DOS PRS (nº 2 a 9): os dois achados mexem em apps/desktop/wdio.conf.ts. A onda3 (e2e-reabrir-espera-o-app-fechar) mexe antes nesse arquivo. A conferência da trava não pode enfraquecer: sem erro anterior, a falha ao apagar a pasta continua reprovando.

**Quando acontece.** Cada execução dos testes E2E deixa pastas na Lixeira de quem rodou.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18). | Outra fonte (s2-78): Só enche a Lixeira da máquina de teste. Mexe em wdio.conf.ts, que o PR 9 também muda.

**Plano de conserto.** No Linux, abrir o app com XDG_DATA_HOME numa pasta temporária em wdio.conf.ts. No Windows não há como isolar. Depois dos PRs #2 e #9.

**Teste que deve falhar antes do conserto.** packs.e2e.ts: a pasta apagada aparece na Lixeira temporária.

**Risco do conserto.** XDG_DATA_HOME pode mudar outras pastas do app: conferir que WARDEN_E2E_DATA_ROOT continua valendo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-38 (&lt;registros da revisão&gt;/para-depois.md:149); s2-78 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:856)
