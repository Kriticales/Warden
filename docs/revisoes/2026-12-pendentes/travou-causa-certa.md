<!-- gerado por gera-pendentes.py -->

# "Por que travou" para de culpar um mod que só deu um aviso sem importância

- **Pacote:** `travou-causa-certa`
- **Gravidade mais alta:** média · **Achados:** 3 (gravidade: 1 média, 2 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) (pendente), `diag-aviso-ignorado-que-vira-erro` (já entrou), [`diag-fabric-api-com-o-connector`](diag-fabric-api-com-o-connector.md) (pendente), [`diag-dependencia-num-cartao-so`](diag-dependencia-num-cartao-so.md) (pendente), [`diagnostico-dependencias-certas`](diagnostico-dependencias-certas.md) (pendente), [`diagnostico-mod-em-zip`](diagnostico-mod-em-zip.md) (pendente), [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md) (pendente)
- **Vem antes de:** [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md), [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-diagnostics/data/log-patterns.toml`: pb-38: Catálogo: campo opcional por padrão que exige linha de erro (ex.: ignore_warn = true) em mixin.apply_for_mod_failed e mixin.apply_failed. analyze.rs…
- `crates/warden-diagnostics/src/postcrash/analyze.rs`: pb-38: Catálogo: campo opcional por padrão que exige linha de erro (ex.: ignore_warn = true) em mixin.apply_for_mod_failed e mixin.apply_failed. analyze.rs…
- `crates/warden-diagnostics/src/postcrash/catalog.rs`: pb-38: Catálogo: campo opcional por padrão que exige linha de erro (ex.: ignore_warn = true) em mixin.apply_for_mod_failed e mixin.apply_failed. analyze.rs…
- `crates/warden-diagnostics/src/postcrash/text.rs`: pb-38: Catálogo: campo opcional por padrão que exige linha de erro (ex.: ignore_warn = true) em mixin.apply_for_mod_failed e mixin.apply_failed. analyze.rs…
- `crates/warden-diagnostics/tests/corpus.rs`: pb-38: teste: tests/corpus.rs, caso novo: aviso WARN de um mixin e crash report de outra causa; hoje o primeiro achado é E_MIXIN, depois é a causa real.
- `apps/desktop/src-tauri/src/commands/diagnostics/crash.rs`: pb-39: teste: commands/diagnostics/crash.rs ou tests.rs: sessão A sem análise, crash report na instância com data de uma hora depois do fim de A e…
- `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`: pb-39: teste: commands/diagnostics/crash.rs ou tests.rs: sessão A sem análise, crash report na instância com data de uma hora depois do fim de A e…
- `crates/warden-diagnostics/src/postcrash/collect.rs`: pb-39: 1) SessionFiles ganha o fim da sessão (opcional). 2) crash_of_session o preenche com startedAtMs + duração do registro, com folga de 2 minutos; na…
- `crates/warden-diagnostics/src/console/attribute.rs`: pb-40: Acrescentar "kotlinx-" a NOT_MOD_JARS e "kotlinx." a GAME_PACKAGES (o tamanho do vetor passa de 30 a 31).
- `crates/warden-diagnostics/src/postcrash/stack.rs`: pb-40: teste: postcrash/stack.rs: is_library_jar("kotlinx-coroutines-core-jvm-1.8.1.jar") verdadeiro e mods_in sem esse jar; console…

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Travamentos antigos podem ganhar outra assinatura e aparecer como grupo novo: diga no relatório, para as notas da versão. Rode o corpus: a assinatura usa a mesma lista de candidatos e de bibliotecas. A onda3 (diag-fabric-api-com-o-connector) troca antes a correção em crash.rs, sem mudar log-patterns.toml.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): crash.rs depois de diag-fabric-api-com-o-connector e antes de fim-do-teste-sem-espera; diagnostics/tests.rs depois de curseforge-chave-e-cliente, diag-aviso-ignorado-que-vira-erro, diag-fabric-api-com-o-connector, diag-dependencia-num-cartao-so, diagnostico-dependencias-certas, diagnostico-mod-em-zip, diagnostico-desligado-ou-sem-loja e antes de diagnostico-relatorio-por-modo.

## Achados

### pb-38: "Por que travou" pode culpar um mod cujo mixin opcional só deu aviso, e juntar travamentos diferentes

- **Gravidade:** média · **Esforço:** M · **Categoria:** diagnostico
- **Onde:** `crates/warden-diagnostics/src/postcrash/analyze.rs:211`

**Resumo.** A explicação de um travamento pode culpar um mod que só registrou um aviso inofensivo, e juntar no mesmo grupo travamentos de causas diferentes.

**O defeito.** "Por que travou" pode culpar um mod cujo mixin opcional só deu aviso, e juntar travamentos diferentes. Onde: crates/warden-diagnostics/src/postcrash/analyze.rs:211. Avisos do pacote: Travamentos antigos podem ganhar outra assinatura e aparecer como grupo novo: diga no relatório, para as notas da versão. Rode o corpus: a assinatura usa a mesma lista de candidatos e de bibliotecas. A onda3 (diag-fabric-api-com-o-connector) troca antes a correção em crash.rs, sem mudar log-patterns.toml.

**Quando acontece.** Um mod com mixin opcional escreve "[main/WARN] Mixin apply for mod X failed …" em toda partida. O jogo trava por outro mod: o cartão aponta X com "Atualizar" e "Remover", e todos os travamentos do pack ficam no mesmo grupo.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li match_pattern (analyze.rs:211): não olha o nível da linha; mixin.apply_* tem peso 90 (log-patterns.toml). | LEVANTAMENTO: Vale: match_pattern (postcrash/analyze.rs:211) não olha o nível da linha, e mixin.apply_* tem peso 90 (log-patterns.toml:756-779), acima da maioria. O pacote da busca confirmou por teste que o hash sai desse aviso; no diagnóstico é leitura.

**Plano de conserto.** Catálogo: campo opcional por padrão que exige linha de erro (ex.: ignore_warn = true) em mixin.apply_for_mod_failed e mixin.apply_failed. analyze.rs: pular o candidato se o cabeçalho da linha (já desembrulhado do log4j em text.rs) tem /WARN], sem mexer quando não há nível (1.7.10, relatório). A assinatura usa os mesmos candidatos: conferir signature_of. Documentar o campo no topo do .toml. O filtro próprio da busca (is_other_mixin) continua.

**Teste que deve falhar antes do conserto.** tests/corpus.rs, caso novo: aviso WARN de um mixin e crash report de outra causa; hoje o primeiro achado é E_MIXIN, depois é a causa real. Mesmo log em FATAL continua E_MIXIN. E corpus-assinatura: dois crashes diferentes com o mesmo aviso têm hashes diferentes.

**Risco do conserto.** Travamentos antigos podem ganhar outra assinatura e aparecer como grupo novo: dizer nas notas. O pa-22 (onda3) trata o mesmo assunto em crash.rs, sem mudar o .toml.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-59 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:773,775)

### pb-39: "Por que travou" de um teste antigo pode ler os registros de um teste mais novo que foi apagado da lista

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/commands/diagnostics/crash.rs:173-207; crates/warden-diagnostics/src/postcrash/collect.rs:99-150`
- **Também em:** `crates/warden-diagnostics/src/postcrash/collect.rs:99-150`

**Resumo.** A análise de um teste antigo pode usar o relatório de um teste mais novo que você apagou da lista.

**O defeito.** "Por que travou" de um teste antigo pode ler os registros de um teste mais novo que foi apagado da lista. Onde: apps/desktop/src-tauri/src/commands/diagnostics/crash.rs:173-207; crates/warden-diagnostics/src/postcrash/collect.rs:99-150. Avisos do pacote: Travamentos antigos podem ganhar outra assinatura e aparecer como grupo novo: diga no relatório, para as notas da versão. Rode o corpus: a assinatura usa a mesma lista de candidatos e de bibliotecas. A onda3 (diag-fabric-api-com-o-connector) troca antes a correção em crash.rs, sem mudar log-patterns.toml.

**Quando acontece.** O teste A travou e ficou sem análise gravada; o teste B, mais novo, também travou e a pessoa apagou B em Travamentos. Ao abrir A, o Warden lê o crash report e o latest.log de B e mostra a causa errada.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: records_dir só olha as sessões cuja pasta ainda existe, e collect_session só filtra arquivos anteriores ao começo da sessão, nunca posteriores ao fim. O comentário diz "Nunca de uma instância em que outro teste possa ter escrito".

**Plano de conserto.** 1) SessionFiles ganha o fim da sessão (opcional). 2) crash_of_session o preenche com startedAtMs + duração do registro, com folga de 2 minutos; na análise feita na hora em que o jogo fecha fica vazio. 3) collect_session descarta arquivo modificado depois desse limite; o output.log da sessão entra sempre. 4) Acertar o comentário.

**Teste que deve falhar antes do conserto.** commands/diagnostics/crash.rs ou tests.rs: sessão A sem análise, crash report na instância com data de uma hora depois do fim de A e nenhuma sessão B na lista: a análise de A não cita esse arquivo; hoje cita.

**Risco do conserto.** Baixo. Sem duração no registro, não limitar, para não perder um caso que hoje funciona.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s3-8 (pendentes/sobras-2612.md:1098-1099)

### pb-40: Bibliotecas kotlinx podem ser contadas como mod no console e em "Por que travou"

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `crates/warden-diagnostics/src/console/attribute.rs:44-75; crates/warden-diagnostics/src/postcrash/stack.rs:136`
- **Também em:** `crates/warden-diagnostics/src/postcrash/stack.rs:136`

**Resumo.** Bibliotecas do Kotlin podem ser contadas como se fossem mods na explicação do travamento.

**O defeito.** Bibliotecas kotlinx podem ser contadas como mod no console e em "Por que travou". Onde: crates/warden-diagnostics/src/console/attribute.rs:44-75; crates/warden-diagnostics/src/postcrash/stack.rs:136. Avisos do pacote: Travamentos antigos podem ganhar outra assinatura e aparecer como grupo novo: diga no relatório, para as notas da versão. Rode o corpus: a assinatura usa a mesma lista de candidatos e de bibliotecas. A onda3 (diag-fabric-api-com-o-connector) troca antes a correção em crash.rs, sem mudar log-patterns.toml.

**Quando acontece.** Um travamento no Forge ou no NeoForge cuja pilha passa por kotlinx-coroutines-core-jvm-1.8.1.jar: "Por que travou" cita essa biblioteca entre os mods envolvidos.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: as duas listas têm só "kotlin."/"kotlin-"; a da assinatura (signature.rs:308) já tem "kotlinx.". mods_in transforma o nome do jar em item do achado (analyze.rs:258-263). O efeito é inferência: nenhum log real com kotlinx num jar separado foi visto.

**Plano de conserto.** Acrescentar "kotlinx-" a NOT_MOD_JARS e "kotlinx." a GAME_PACKAGES (o tamanho do vetor passa de 30 a 31).

**Teste que deve falhar antes do conserto.** postcrash/stack.rs: is_library_jar("kotlinx-coroutines-core-jvm-1.8.1.jar") verdadeiro e mods_in sem esse jar; console: by_class("kotlinx.coroutines.BuildersKt") dá Owner::Game. Hoje os dois falham.

**Risco do conserto.** Rodar o corpus: a assinatura também usa is_library_jar. Se algum hash mudar, avaliar se a versão da assinatura precisa subir; se precisar, adiar.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s3-22 (pendentes/sobras-2612.md:1146)
