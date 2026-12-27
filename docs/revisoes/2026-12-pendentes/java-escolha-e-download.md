<!-- gerado por gera-pendentes.py -->

# O Java escolhido para um pack não é apagado à toa, e um Java com problema não para os outros

- **Pacote:** `java-escolha-e-download`
- **Gravidade mais alta:** baixa · **Achados:** 6 (gravidade: 6 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `app-abre-e-limpa-sobras` (já entrou), `packs-janela-nao-trava` (já entrou), [`app-fechar-espera-criar-pack`](app-fechar-espera-criar-pack.md) (pendente), [`apagar-e-recriar-pack`](apagar-e-recriar-pack.md) (pendente)
- **Vem antes de:** [`importar-tela`](importar-tela.md), [`rust-formatacao`](rust-formatacao.md), [`teste-minecraft-fora-da-tabela`](teste-minecraft-fora-da-tabela.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/packs.rs`: pb-88: A fonte dos packs (JavaPackSource) passa a devolver também as escolhas de Java dos packs registrados que não puderam ser lidos (java_choices do…
- `apps/desktop/src-tauri/src/commands/java.rs`: pb-88: A fonte dos packs (JavaPackSource) passa a devolver também as escolhas de Java dos packs registrados que não puderam ser lidos (java_choices do…; pb-89: Na rodada em segundo plano, registrar o erro e seguir para o próximo. O botão continua mostrando o erro.; pb-90: Separar "a fonte não respondeu" de "o pacote veio e não confere"; no segundo caso, gravar a data da rodada.
- `crates/warden-java/src/manager.rs`: pb-88: A fonte dos packs (JavaPackSource) passa a devolver também as escolhas de Java dos packs registrados que não puderam ser lidos (java_choices do…; pb-89: Na rodada em segundo plano, registrar o erro e seguir para o próximo. O botão continua mostrando o erro.
- `crates/warden-java/tests/instalacao.rs`: pb-89: teste: Em tests/instalacao.rs, dois Javas com o primeiro falhando: o segundo deve ser atualizado.
- `crates/warden-java/src/error.rs`: pb-90: Separar "a fonte não respondeu" de "o pacote veio e não confere"; no segundo caso, gravar a data da rodada.
- `crates/warden-java/src/policy.rs`: pb-91: Quando a reserva para o Temurin entra e a decisão automática tem teto no mesmo major, preferir o Temurin mais novo que respeita o teto; sem nenhum…
- `crates/warden-java/tests/politica.rs`: pb-91: teste: Em tests/politica.rs: 8u312 e 8u504 instalados, escolha antiga da Mojang, Forge 1.16.5 antigo: espera o 8u312.
- `apps/desktop/src/i18n/pt-BR/configuracoes.ts`: pb-92: só as frases deste achado
- `apps/desktop/src/features/settings/layout/Settings.test.tsx`: pb-92: teste: Teste de Configurações com o texto novo.
- `docs/SPEC.md`: pb-92: só o trecho deste assunto (O ajuste de atualizações não diz que também vale para o Java)
- `apps/desktop/src/i18n/pt-BR/java.ts`: pb-93: só as frases deste achado
- `apps/desktop/src/features/settings/java/components/JavaSettings.test.tsx`: pb-93: teste: Teste da tabela de Javas com o texto novo.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Textos: só as frases dadas nos registros. commands/packs.rs: só a fonte dos packs (JavaPackSource). pb-92: o nome do ajuste muda em Configurações ("Verificar atualizações dos mods" vira "Verificar atualizações dos mods e do Java"), sem mudar o que ele faz: escreva essa troca no relatório, em "Para as notas da versão".

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): packs.rs depois de app-abre-e-limpa-sobras, packs-janela-nao-trava, app-fechar-espera-criar-pack, apagar-e-recriar-pack e antes de importar-tela; policy.rs antes de teste-minecraft-fora-da-tabela.

## Achados

### pb-88: Java escolhido num pack cuja pasta sumiu é apagado por "Remover Javas sem uso"

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** java
- **Onde:** `apps/desktop/src-tauri/src/commands/packs.rs:361-398; apps/desktop/src-tauri/src/commands/java.rs:46-49,325-335; crates/warden-java/src/manager.rs:994`
- **Também em:** `apps/desktop/src-tauri/src/commands/java.rs:46-49,325-335`, `crates/warden-java/src/manager.rs:994`

**Resumo.** "Remover Javas sem uso" apaga o Java escolhido num pack cuja pasta está fora do ar no momento.

**O defeito.** Java escolhido num pack cuja pasta sumiu é apagado por "Remover Javas sem uso". Onde: apps/desktop/src-tauri/src/commands/packs.rs:361-398; apps/desktop/src-tauri/src/commands/java.rs:46-49,325-335; crates/warden-java/src/manager.rs:994. Avisos do pacote: Textos: só as frases dadas nos registros. commands/packs.rs: só a fonte dos packs (JavaPackSource).

**Quando acontece.** O pack está num disco desconectado (ou com o pack.toml ilegível) e só ele usa um Java escolhido à mão. A pessoa clica em "Remover Javas sem uso" e o Warden apaga esse Java. Quando o disco volta, o teste abre com outro Java.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: RegistryJavaPacks descarta o pack com `read_manifest(...).ok()?`.

**Plano de conserto.** A fonte dos packs (JavaPackSource) passa a devolver também as escolhas de Java dos packs registrados que não puderam ser lidos (java_choices do registro). remove_unused resolve essas escolhas com resolve_user_choice e poupa os Javas achados. Nada muda na tela além de o Java não ser apagado.

**Teste que deve falhar antes do conserto.** Registro com uma pasta inexistente e um Java escolhido nele: remover sem uso mantém o Java. Hoje ele some.

**Risco do conserto.** packs-janela-nao-trava e app-abre-e-limpa-sobras também editam packs.rs, em outras funções: fazer depois deles.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-8 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1667-1668,1671)

### pb-89: Erro num Java encerra a rodada automática e os seguintes não são conferidos

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** java
- **Onde:** `crates/warden-java/src/manager.rs:826-895; apps/desktop/src-tauri/src/commands/java.rs:268-296`
- **Também em:** `apps/desktop/src-tauri/src/commands/java.rs:268-296`

**Resumo.** Se a atualização automática de um Java falha, os outros nem são conferidos.

**O defeito.** Erro num Java encerra a rodada automática e os seguintes não são conferidos. Onde: crates/warden-java/src/manager.rs:826-895; apps/desktop/src-tauri/src/commands/java.rs:268-296. Avisos do pacote: Textos: só as frases dadas nos registros. commands/packs.rs: só a fonte dos packs (JavaPackSource).

**Quando acontece.** O Java 8 dá erro de disco: o 17 e o 21 ficam sem conferência até o próximo intervalo.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim.

**Plano de conserto.** Na rodada em segundo plano, registrar o erro e seguir para o próximo. O botão continua mostrando o erro.

**Teste que deve falhar antes do conserto.** Em tests/instalacao.rs, dois Javas com o primeiro falhando: o segundo deve ser atualizado.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-47 (&lt;registros da revisão&gt;/para-depois.md:69); s4-4 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1645-1646,1655)

### pb-90: Pacote de Java que não confere é baixado de novo de hora em hora

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** java
- **Onde:** `crates/warden-java/src/error.rs:220-229; apps/desktop/src-tauri/src/commands/java.rs:242`
- **Também em:** `apps/desktop/src-tauri/src/commands/java.rs:242`

**Resumo.** Um pacote de Java com defeito é baixado de novo a cada hora.

**O defeito.** Pacote de Java que não confere é baixado de novo de hora em hora. Onde: crates/warden-java/src/error.rs:220-229; apps/desktop/src-tauri/src/commands/java.rs:242. Avisos do pacote: Textos: só as frases dadas nos registros. commands/packs.rs: só a fonte dos packs (JavaPackSource).

**Quando acontece.** A fonte publica um pacote com hash errado: o Warden baixa centenas de MB a cada hora.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. Contraria a ADR-0121.

**Plano de conserto.** Separar "a fonte não respondeu" de "o pacote veio e não confere"; no segundo caso, gravar a data da rodada.

**Teste que deve falhar antes do conserto.** Fonte simulada com hash errado: depois da rodada a data deve estar gravada; hoje não está.

**Risco do conserto.** O pacote corrigido só é visto no intervalo seguinte (o botão procura na hora).

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-48 (&lt;registros da revisão&gt;/para-depois.md:69); s4-3 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1643-1644)

### pb-91: A troca do Java da Mojang pelo Temurin ignora o limite do Forge antigo

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** java
- **Onde:** `crates/warden-java/src/policy.rs:274-290,318-322`

**Resumo.** Quando o Java da Mojang não está mais no computador, o Warden pode escolher um Java novo demais para o Forge antigo.

**O defeito.** A troca do Java da Mojang pelo Temurin ignora o limite do Forge antigo. Onde: crates/warden-java/src/policy.rs:274-290,318-322. Avisos do pacote: Textos: só as frases dadas nos registros. commands/packs.rs: só a fonte dos packs (JavaPackSource).

**Quando acontece.** Forge 1.16.5 anterior ao 36.2.26 com o Java 8u51 da Mojang escolhido à mão. A atualização o troca pelo Temurin 8u312, mas, se o 8u504 também está instalado, o teste abre com ele, que esse Forge não aceita: o jogo trava.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Quando a reserva para o Temurin entra e a decisão automática tem teto no mesmo major, preferir o Temurin mais novo que respeita o teto; sem nenhum, manter o de hoje.

**Teste que deve falhar antes do conserto.** Em tests/politica.rs: 8u312 e 8u504 instalados, escolha antiga da Mojang, Forge 1.16.5 antigo: espera o 8u312. Hoje sai o 8u504.

**Risco do conserto.** Baixo: só muda a reserva, não a escolha feita à mão que ainda está instalada.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-11 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1681-1682)

### pb-92: O ajuste de atualizações não diz que também vale para o Java

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** java
- **Onde:** `apps/desktop/src/i18n/pt-BR/configuracoes.ts:333-334`

**Resumo.** O ajuste "Verificar atualizações dos mods" vale também para o Java, e a tela não diz.

**O defeito.** O ajuste de atualizações não diz que também vale para o Java. Onde: apps/desktop/src/i18n/pt-BR/configuracoes.ts:333-334. Avisos do pacote: Textos: só as frases dadas nos registros. commands/packs.rs: só a fonte dos packs (JavaPackSource).

**Quando acontece.** Quem escolhe "Só quando eu pedir" para os mods desliga também a atualização do Java sem saber.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. | Outra fonte (registro-38): Lido: a descrição fala só de mods; auto_update (commands/java.rs:268) usa o mesmo update_check_interval_hours.

**Plano de conserto.** Nome: "Verificar atualizações dos mods e do Java". Descrição: "Procura versões novas dos mods dos packs abertos e do Java que o Warden instalou." Acertar SPEC, testes e E2E que citam o nome.

**Teste que deve falhar antes do conserto.** Teste de Configurações com o texto novo.

**Risco do conserto.** Só texto. O nome do ajuste muda em Configurações ("Verificar atualizações dos mods" vira "Verificar atualizações dos mods e do Java"), sem mudar o que ele faz: escreva essa troca no relatório, em "Para as notas da versão".

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-45 (&lt;registros da revisão&gt;/para-depois.md:67); registro-38 (docs/revisoes/2026-12-revisao-completa.md:236); s4-5 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1647-1648,1654)

### pb-93: "Será removido quando nenhum jogo o usar" é impreciso

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** java
- **Onde:** `apps/desktop/src/i18n/pt-BR/java.ts:29`

**Resumo.** "Será removido quando nenhum jogo o usar" não diz que isso só acontece ao reabrir o Warden.

**O defeito.** "Será removido quando nenhum jogo o usar" é impreciso. Onde: apps/desktop/src/i18n/pt-BR/java.ts:29. Avisos do pacote: Textos: só as frases dadas nos registros. commands/packs.rs: só a fonte dos packs (JavaPackSource).

**Quando acontece.** A pessoa fecha o jogo e o Java antigo continua na lista, porque ele só sai na próxima abertura.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. | Outra fonte (registro-41): Lido: o Java substituído sai em startup_cleanup (warden-java/src/manager.rs:360), chamado ao abrir o app.

**Plano de conserto.** "Será removido na próxima abertura do Warden, se nenhum jogo o estiver usando." Conferir antes se o Java trocado pelo botão segue a mesma regra.

**Teste que deve falhar antes do conserto.** Teste da tabela de Javas com o texto novo.

**Risco do conserto.** Só texto.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-46 (&lt;registros da revisão&gt;/para-depois.md:68); registro-41 (docs/revisoes/2026-12-revisao-completa.md:239); s4-6 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1649-1650,1656)
