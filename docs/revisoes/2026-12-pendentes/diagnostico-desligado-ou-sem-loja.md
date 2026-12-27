<!-- gerado por gera-pendentes.py -->

# A verificação diz "está desligado" ou "não deu para confirmar" em vez de "falta no pack"

- **Pacote:** `diagnostico-desligado-ou-sem-loja`
- **Gravidade mais alta:** média · **Achados:** 3 (gravidade: 1 média, 2 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) (pendente), [`diag-mod-recomendado-que-falta`](diag-mod-recomendado-que-falta.md) (pendente), `diag-aviso-ignorado-que-vira-erro` (já entrou), [`diag-fabric-api-com-o-connector`](diag-fabric-api-com-o-connector.md) (pendente), [`diag-dependencia-num-cartao-so`](diag-dependencia-num-cartao-so.md) (pendente), [`diagnostico-dependencias-certas`](diagnostico-dependencias-certas.md) (pendente), [`diagnostico-mod-em-zip`](diagnostico-mod-em-zip.md) (pendente)
- **Vem antes de:** [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md), [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md), [`rust-formatacao`](rust-formatacao.md), [`travou-causa-certa`](travou-causa-certa.md)

## O que o conserto pode alterar

- `crates/warden-diagnostics/src/pretest/rules.rs`: pb-35: Em rules.rs, quando o id pedido é o de um deles (jar guardado em memória, ou slug/projeto da loja), trocar a correção: lado errado usa SetSide para…; pb-36: Marcar os itens cuja ligação não pôde ser conferida e tratá-los em unidentified como possíveis donos: vira aviso. Depois de…
- `crates/warden-diagnostics/src/pretest/mod.rs`: pb-35: Em input.rs, dar às regras a lista de itens do pack fora do teste com o motivo (lado ou opcional desligado). Em rules.rs, quando o id pedido é o de…
- `crates/warden-diagnostics/src/pretest/tests/dependencias.rs`: pb-35: teste: pretest/tests/dependencias.rs: B só de servidor e A que a exige; hoje a correção é AddDependency, depois é SetSide.
- `apps/desktop/src-tauri/src/commands/diagnostics/input.rs`: pb-35: Em input.rs, dar às regras a lista de itens do pack fora do teste com o motivo (lado ou opcional desligado).; pb-36: Depois de curseforge-chave-e-cliente (mesmo input.rs).; pb-37: Corrigir o comentário para dizer que só a CurseForge é ligada por SHA-1. Depois de curseforge-chave-e-cliente.
- `apps/desktop/src/i18n/pt-BR/diagnostico.ts`: pb-35: Em rules.rs, quando o id pedido é o de um deles (jar guardado em memória, ou slug/projeto da loja), trocar a correção: lado errado usa SetSide para…
- `apps/desktop/src/features/diagnostics/text.ts`: pb-35: Em input.rs, dar às regras a lista de itens do pack fora do teste com o motivo (lado ou opcional desligado). Em rules.rs, quando o id pedido é o de…
- `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`: pb-36: teste: commands/diagnostics/tests.rs: servidor simulado com o Modrinth falhando só em version_files; hoje sai erro, depois aviso.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

O aviso continua barrando o teste quando a dependência está mesmo ausente. Frases novas seguem o tom das que já existem em diagnostico.ts; nenhum desenho novo.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): rules.rs depois de diag-fabric-api-com-o-connector, diag-dependencia-num-cartao-so, diagnostico-dependencias-certas, diagnostico-mod-em-zip; pretest/mod.rs depois de diag-fabric-api-com-o-connector; dependencias.rs depois de diagnostico-dependencias-certas; input.rs depois de curseforge-chave-e-cliente, diagnostico-mod-em-zip e antes de fim-do-teste-sem-espera; diagnostico.ts depois de diag-mod-recomendado-que-falta; diagnostics/text.ts depois de diag-mod-recomendado-que-falta; diagnostics/tests.rs depois de curseforge-chave-e-cliente, diag-aviso-ignorado-que-vira-erro, diag-fabric-api-com-o-connector, diag-dependencia-num-cartao-so, diagnostico-dependencias-certas, diagnostico-mod-em-zip e antes de travou-causa-certa, diagnostico-relatorio-por-modo.

## Achados

### pb-35: Verificação diz que a dependência "não está no pack" quando ela está, mas desligada ou só no servidor

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** diagnostico
- **Onde:** `crates/warden-diagnostics/src/pretest/rules.rs:989`

**Resumo.** Se a dependência está no pack, mas desligada ou marcada só para o servidor, a verificação diz que ela não está no pack e oferece adicioná-la de novo.

**O defeito.** Verificação diz que a dependência "não está no pack" quando ela está, mas desligada ou só no servidor. Onde: crates/warden-diagnostics/src/pretest/rules.rs:989. Avisos do pacote: O aviso continua barrando o teste quando a dependência está mesmo ausente. Frases novas seguem o tom das que já existem em diagnostico.ts; nenhum desenho novo.

**Quando acontece.** O mod A exige a biblioteca B, que está no pack como "Só servidor" (ou opcional desligada). A tela diz que B não está no pack e manda adicionar; em Adicionar, B aparece como "Já no pack" e não há saída.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale: em pretest/rules.rs:989 a falta vista pelo jar só olha quem vai ao teste e sempre sugere AddDependency; o texto (diagnostico.ts:217) diz "que não está no pack". O 64a63ffb tratou só a falta vista pela loja.

**Plano de conserto.** Em input.rs, dar às regras a lista de itens do pack fora do teste com o motivo (lado ou opcional desligado). Em rules.rs, quando o id pedido é o de um deles (jar guardado em memória, ou slug/projeto da loja), trocar a correção: lado errado usa SetSide para os dois lados (já existe); opcional desligado fica sem botão e com texto próprio em diagnostico.ts ("está no pack, mas desligada neste teste"). O erro continua barrando, porque o jogo de fato não abre.

**Teste que deve falhar antes do conserto.** pretest/tests/dependencias.rs: B só de servidor e A que a exige; hoje a correção é AddDependency, depois é SetSide. Mais um caso com o opcional desligado.

**Risco do conserto.** Se o jar de B nunca foi baixado, só o projeto da loja o identifica, e o texto antigo continua. O mesmo laço é mexido por outros itens de E_MISSING_DEP (pb-13, pb-15, pb-36 e, na onda3, pa-20, pa-21 e pa-22): juntar num pacote.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-43 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:718)

### pb-36: Com o Modrinth fora do ar, dependência presente pode aparecer como faltando

- **Gravidade:** média · **Esforço:** M · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/commands/diagnostics/input.rs:578-635; crates/warden-diagnostics/src/pretest/rules.rs:747`
- **Também em:** `crates/warden-diagnostics/src/pretest/rules.rs:747`

**Resumo.** Com o Modrinth fora do ar, um mod que está no pack pode aparecer como faltando.

**O defeito.** Com o Modrinth fora do ar, dependência presente pode aparecer como faltando. Onde: apps/desktop/src-tauri/src/commands/diagnostics/input.rs:578-635; crates/warden-diagnostics/src/pretest/rules.rs:747. Avisos do pacote: O aviso continua barrando o teste quando a dependência está mesmo ausente. Frases novas seguem o tom das que já existem em diagnostico.ts; nenhum desenho novo.

**Quando acontece.** O Modrinth falha na consulta por hash enquanto as versões dele estão em cache: a biblioteca vinda da CurseForge não é ligada ao projeto e o app acusa dependência ausente como erro.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li link_equivalents (input.rs:578-635): falha do Modrinth só registra no log e o item fica sem equivalentes; unidentified (rules.rs:747) dá falso porque há project da CurseForge. | LEVANTAMENTO: Sim, por leitura do código; não reproduzido.

**Plano de conserto.** Marcar os itens cuja ligação não pôde ser conferida e tratá-los em unidentified como possíveis donos: vira aviso. Depois de curseforge-chave-e-cliente (mesmo input.rs).

**Teste que deve falhar antes do conserto.** commands/diagnostics/tests.rs: servidor simulado com o Modrinth falhando só em version_files; hoje sai erro, depois aviso.

**Risco do conserto.** Com o Modrinth fora, uma falta real vira aviso até a próxima conferência.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-58 (&lt;registros da revisão&gt;/para-depois.md:180); s3-23 (pendentes/sobras-2612.md:1154-1155 e 1163)

### pb-37: Comentário promete ligação por SHA-1 para link direto, e o código só aceita CurseForge

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/commands/diagnostics/input.rs:566-592`

**Resumo.** Um comentário interno do código promete uma conferência que não existe.

**O defeito.** Comentário promete ligação por SHA-1 para link direto, e o código só aceita CurseForge. Onde: apps/desktop/src-tauri/src/commands/diagnostics/input.rs:566-592. Avisos do pacote: O aviso continua barrando o teste quando a dependência está mesmo ausente. Frases novas seguem o tom das que já existem em diagnostico.ts; nenhum desenho novo.

**Quando acontece.** Quem mantém o código confia num comportamento que não existe.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Corrigir o comentário para dizer que só a CurseForge é ligada por SHA-1. Depois de curseforge-chave-e-cliente.

**Teste que deve falhar antes do conserto.** Sem teste (comentário).

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-61 (&lt;registros da revisão&gt;/para-depois.md:183); s3-24 (pendentes/sobras-2612.md:1156-1157)
