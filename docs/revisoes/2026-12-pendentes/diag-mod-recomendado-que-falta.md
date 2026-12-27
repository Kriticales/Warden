<!-- gerado por gera-pendentes.py -->

# O aviso de um mod recomendado que falta diz qual é o mod

- **Pacote:** `diag-mod-recomendado-que-falta`
- **Gravidade mais alta:** média · **Achados:** 1 (gravidade: 1 média)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** nada
- **Vem antes de:** [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/diagnostics/text.ts`: phraseKey e phraseParams
- `apps/desktop/src/features/diagnostics/text.test.ts`: casos novos, no fim
- `apps/desktop/src/features/diagnostics/diagnostics.fixtures.ts`: um achado de exemplo, se precisar
- `apps/desktop/src/i18n/pt-BR/diagnostico.ts`: a frase nova em `achados`

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Id, regra e gravidade do achado não mudam: o que a pessoa já ignorou continua ignorado. Confira que o texto que vai para o Sculk e o relatório copiado saem com a mesma frase.

## Achados

### pa-23: O aviso de mod recomendado ausente diz "pode dar problema com ?"

- **Gravidade:** média · **Esforço:** P · **Categoria:** mensagem-enganosa
- **Onde:** `apps/desktop/src/features/diagnostics/text.ts:96`
- **Também em:** `crates/warden-diagnostics/src/pretest/rules.rs:1055`, `apps/desktop/src/features/diagnostics/diagnostics.fixtures.ts`, `apps/desktop/src/i18n/pt-BR/diagnostico.ts`

**Resumo.** O aviso de um mod recomendado que não está no pack diz "X pode dar problema com ?". Passa a dizer que X recomenda outro mod, com o nome dele.

**O defeito.** O aviso de mod recomendado ausente diz "pode dar problema com ?"

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

rules.rs põe recommended_mod no achado W_CONFLICTS sem segundo item; a frase usa outro = segundo item ou "?". Nenhum arquivo da interface lê recommended_mod.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: rules.rs:1055 põe recommended_mod e nenhum código da interface lê; phraseParams cai em '?'.

**Quando acontece.** Mod que recomenda o Mod Menu, ausente: "X pode dar problema com ?", que além de incompleto está errado: falta um recomendado, não há conflito.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** text.ts, phraseKey: com recommended_mod nos parâmetros, usar a frase nova achados.recomendadoAusente ("{{nome}} recomenda {{outro}}, que não está no pack" / "O jogo abre sem ele, mas o autor recomenda usar os dois juntos."), com outro = o nome conhecido ou o id. Mesma frase no texto que vai à IA e no relatório copiado, que usam findingTitle.

**Teste que deve falhar antes do conserto.** Teste de text.ts: achado W_CONFLICTS com recommended_mod "modmenu" e um item: o título contém "modmenu" e não contém "?". Hoje contém.

**Risco do conserto.** Nenhum: id e gravidade não mudam.

**De onde veio.** docs/versoes/1.1.3.md:228 (item notas-55 de pendentes/a/levantamento)
