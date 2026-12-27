<!-- gerado por gera-pendentes.py -->

# As chaves do ambiente deixam de chegar ao jogo, aos mods, ao servidor e aos instaladores

- **Pacote:** `processos-sem-chaves`
- **Gravidade mais alta:** média · **Achados:** 3 (gravidade: 1 média, 2 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`launcher-teste-do-processor-lento`](launcher-teste-do-processor-lento.md) (pendente)
- **Vem antes de:** [`docs-arquitetura`](docs-arquitetura.md), [`erros-sem-pasta-do-usuario`](erros-sem-pasta-do-usuario.md), [`export-sem-carregar-tudo-na-memoria`](export-sem-carregar-tudo-na-memoria.md), [`forge-arquivos-inteiros`](forge-arquivos-inteiros.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-core/src/lib.rs`: pb-18: a lista única dos nomes das chaves
- `crates/warden-secrets/src/kind.rs`: pb-18: teste que compara a lista a SecretKind::env_var
- `crates/warden-launcher/src/process/mod.rs`: pb-18: retira do processo filho as chaves da lista única; pb-96: guardar o tempo decorrido logo depois de child.wait() e usá-lo no GameExit
- `crates/warden-launcher/src/bin/java_fake.rs`: pb-18: modo que grava o ambiente recebido, para o teste
- `crates/warden-launcher/tests/processor_do_motor.rs`: pb-18: caso com chaves de mentira no ambiente, no fim
- `crates/warden-java/src/probe.rs`: pb-18: retira do processo filho as chaves da lista única
- `crates/warden-server/src/install.rs`: pb-18: retira do processo filho as chaves da lista única
- `apps/desktop/src-tauri/src/commands/server_pack.rs`: pb-18: retira do processo filho as chaves da lista única; pb-19: Trocar os env_remove avulsos por um laço sobre warden_java::JAVA_ENV_OVERRIDES em player_install.rs e server_pack.rs.
- `crates/warden-instance/src/player_install.rs`: pb-18: retira do processo filho as chaves da lista única; pb-19: Trocar os env_remove avulsos por um laço sobre warden_java::JAVA_ENV_OVERRIDES em player_install.rs e server_pack.rs.
- `crates/warden-scripts/src/vscode.rs`: pb-18: retira do processo filho as chaves da lista única
- `third_party/portablemc/src/process.rs`: pb-18: retira do processo filho as chaves da lista única
- `third_party/portablemc/src/base/mod.rs`: pb-18: retira do processo filho as chaves da lista única; pb-19: teste: No molde do teste de process/mod.rs:716-733: o comando montado em cada lugar retira as três variáveis.
- `third_party/portablemc/WARDEN.md`: pb-18: a linha do patch novo
- `docs/ARCHITECTURE.md`: pb-19: só o trecho deste assunto (Três lugares ainda abrem o Java com variáveis que a arquitetura diz que são…)
- `third_party/portablemc/patches/ (patch novo)`
- `third_party/portablemc/src/forge/mod.rs`: só onde o instalador do Forge abre o Java (perto da linha 1151)
- `crates/warden-launcher/tests/processo.rs`: pb-96: teste: Em tests/processo.rs, no caso da janela aberta pelo jogo que travou: a duração fica abaixo do tempo da espera.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

O risco é no modo de desenvolvimento, nos testes de rede e em quem exportou as chaves no sistema; no app instalado elas ficam no cofre. Nos testes, só chaves de MENTIRA; nunca imprima o ambiente real. Não use env_clear no jogo nem no Java. O portablemc é uma cópia conferida por hash: a mudança entra como patch NOVO em third_party/portablemc/patches/ (próximo número livre) e no WARDEN.md, senão o teste copia_e_o_crate_original_mais_os_patches reprova. O pb-96 (a duração do teste) está aqui só porque mexe no mesmo process/mod.rs: commit próprio, por último. DE CARONA (só comentário, no mesmo commit do achado mais próximo): player_install.rs:205 e warden-server/src/install.rs:726: fechar o Warden não encerra o instalador no Linux.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): src/lib.rs antes de forge-arquivos-inteiros, erros-sem-pasta-do-usuario; java_fake.rs depois de launcher-teste-do-processor-lento; processor_do_motor.rs depois de launcher-teste-do-processor-lento; install.rs antes de erros-sem-pasta-do-usuario; commands/server_pack.rs antes de export-sem-carregar-tudo-na-memoria; player_install.rs antes de erros-sem-pasta-do-usuario; portablemc/patches antes de forge-arquivos-inteiros; forge/mod.rs antes de forge-arquivos-inteiros.

## Achados

### pb-18: As chaves de API do ambiente chegam ao Java, aos instaladores, ao servidor e ao jogo com mods

- **Gravidade:** média · **Esforço:** M · **Categoria:** seguranca
- **Onde:** `crates/warden-launcher/src/process/mod.rs:476-492; crates/warden-java/src/probe.rs:213-222; crates/warden-server/src/install.rs:709-720; apps/desktop/src-tauri/src/commands/server_pack.rs:679-698; crates/warden-instance/src/player_install.rs:214-223; third_party/portablemc/src/base/mod.rs:1513 e :2182; third_party/portablemc/src/forge/mod.rs:1151; crates/warden-scripts/src/vscode.rs:62; origem: xtask/src/dev.rs:66-89`
- **Também em:** `crates/warden-java/src/probe.rs:213-222`, `crates/warden-server/src/install.rs:709-720`, `apps/desktop/src-tauri/src/commands/server_pack.rs:679-698`, `crates/warden-instance/src/player_install.rs:214-223`, `third_party/portablemc/src/base/mod.rs:1513 e :2182`, `third_party/portablemc/src/forge/mod.rs:1151`, `crates/warden-scripts/src/vscode.rs:62`, `origem: xtask/src/dev.rs:66-89`

**Resumo.** Chaves guardadas nas variáveis do computador (CurseForge, Gemini e outras) são repassadas ao Minecraft, aos mods, ao servidor e aos instaladores, que não precisam delas.

**O defeito.** As chaves de API do ambiente chegam ao Java, aos instaladores, ao servidor e ao jogo com mods. Onde: crates/warden-launcher/src/process/mod.rs:476-492; crates/warden-java/src/probe.rs:213-222; crates/warden-server/src/install.rs:709-720; apps/desktop/src-tauri/src/commands/server_pack.rs:679-698; crates/warden-instance/src/player_install.rs:214-223; third_party/portablemc/src/base/mod.rs:1513 e :2182; third_party/portablemc/src/forge/mod.rs:1151; crates/warden-scripts/src/vscode.rs:62; origem: xtask/src/dev.rs:66-89. Avisos do pacote: O risco é no modo de desenvolvimento, nos testes de rede e em quem exportou as chaves no sistema; no app instalado elas ficam no cofre. Nos testes, só chaves de MENTIRA; nunca imprima o ambiente real. Não use env_clear no jogo nem no Java. O portablemc é uma cópia conferida por hash: a mudança entra como patch NOVO em third_party/portablemc/patches/ (próximo número livre) e no WARDEN.md, senão o teste copia_e_o_crate_original_mais_os_patches reprova. O pb-96 (a duração do teste) está aqui só porque mexe no mesmo process/mod.rs: commit próprio, por último. DE CARONA (só comentário, no mesmo commit do achado mais próximo): player_install.rs:205 e warden-server/src/install.rs:726: fechar o Warden não encerra o instalador no Linux.

**Quando acontece.** Um agente roda `cargo xtask dev`, que põe as quatro chaves do .env no ambiente do app. Ele clica em Testar: o Minecraft e todos os mods do pack nascem com as chaves no ambiente, e um mod malicioso pode lê-las com System.getenv.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li dev.rs:75-83 (põe cada variável do .env no ambiente) e build_process (process/mod.rs:476: só retira JAVA_ENV_OVERRIDES). Os outros lugares citados não reli um a um. | LEVANTAMENTO: Sim. Esses lugares só tiram variáveis de opções do Java (JAVA_ENV_OVERRIDES), nenhuma tira chave. O packwiz já usa env_clear (crates/warden-packwiz-cli/src/runner.rs:511-515). base/mod.rs:2182 (Game::command) não é usado pelo Warden, segundo third_party/portablemc/WARDEN.md. No app instalado as chaves ficam no cofre; o risco é o modo de desenvolvimento, os testes de rede e quem exportou as variáveis no sistema. | Outra fonte (registro-4): Lido: dev.rs:75-83 põe cada variável do .env no ambiente do tauri dev; build_process (process/mod.rs:476-491), warden-server/src/install.rs:710, player_install.rs:214, commands/server_pack.rs:679, warden-java/src/probe.rs:213 e third_party/portablemc (process.rs:19) só tiram variáveis do Java. No app instalado as chaves ficam no cofre e este caminho não existe.

**Plano de conserto.** 1) Lista única de nomes em warden-core (CURSEFORGE_API_KEY, GEMINI_API_KEY, OPENAI_API_KEY, ANTHROPIC_API_KEY, GITHUB_TOKEN, GH_TOKEN), com teste em warden-secrets que a compara a SecretKind::env_var. 2) env_remove desses nomes em todos os lugares citados; não usar env_clear no jogo nem no Java (quebra vídeo, áudio e proxy). 3) No portablemc, que é cópia com patches conferida por hash: patch novo em third_party/portablemc/patches, com a lista própria dentro de output_with_limit (src/process.rs) e no `java -version` de base/mod.rs:1513, e registro no WARDEN.md. 4) Conferir se a lista do patch e a do warden-core são iguais num teste.

**Teste que deve falhar antes do conserto.** Java falso (crates/warden-launcher/src/bin/java_fake.rs, modo que grava o ambiente, já usado em processor_nao_recebe_as_opcoes_de_java_do_sistema) aberto com chaves de MENTIRA no ambiente: hoje elas aparecem. Um caso para o processo do jogo, um para o processor do motor, um para a sonda e um para o instalador do servidor.

**Risco do conserto.** Baixo no app. Mexer no portablemc sem patch versionado reprova copia_e_o_crate_original_mais_os_patches. Os testes usam só valores falsos; nenhum teste pode imprimir o ambiente real. O teste de rede que precisa da chave a lê no próprio processo, não no filho.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-1 (&lt;registros da revisão&gt;/para-depois.md:2-9); registro-4 (docs/revisoes/2026-12-revisao-completa.md:192); s3-52 (pendentes/sobras-2612.md:1253-1264)

### pb-19: Três lugares ainda abrem o Java com variáveis que a arquitetura diz que são retiradas

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** seguranca
- **Onde:** `docs/ARCHITECTURE.md:504; crates/warden-java/src/probe.rs:33; crates/warden-instance/src/player_install.rs:218-219; apps/desktop/src-tauri/src/commands/server_pack.rs:694-695; third_party/portablemc/src/base/mod.rs:1512-1523`
- **Também em:** `crates/warden-java/src/probe.rs:33`, `crates/warden-instance/src/player_install.rs:218-219`, `apps/desktop/src-tauri/src/commands/server_pack.rs:694-695`, `third_party/portablemc/src/base/mod.rs:1512-1523`

**Resumo.** Três lugares ainda abrem o Java com configurações do computador que o Warden diz retirar.

**O defeito.** Três lugares ainda abrem o Java com variáveis que a arquitetura diz que são retiradas. Onde: docs/ARCHITECTURE.md:504; crates/warden-java/src/probe.rs:33; crates/warden-instance/src/player_install.rs:218-219; apps/desktop/src-tauri/src/commands/server_pack.rs:694-695; third_party/portablemc/src/base/mod.rs:1512-1523. Avisos do pacote: O risco é no modo de desenvolvimento, nos testes de rede e em quem exportou as chaves no sistema; no app instalado elas ficam no cofre. Nos testes, só chaves de MENTIRA; nunca imprima o ambiente real. Não use env_clear no jogo nem no Java. O portablemc é uma cópia conferida por hash: a mudança entra como patch NOVO em third_party/portablemc/patches/ (próximo número livre) e no WARDEN.md, senão o teste copia_e_o_crate_original_mais_os_patches reprova. O pb-96 (a duração do teste) está aqui só porque mexe no mesmo process/mod.rs: commit próprio, por último. DE CARONA (só comentário, no mesmo commit do achado mais próximo): player_install.rs:205 e warden-server/src/install.rs:726: fechar o Warden não encerra o instalador no Linux.

**Quando acontece.** A pessoa tem JDK_JAVA_OPTIONS no sistema com uma opção que o Java do pack não aceita. O jogo abre, mas "testar como jogador" e o instalador do pacote de servidor falham sem explicar.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: os dois primeiros retiram só duas das três variáveis; a busca do portablemc, nenhuma.

**Plano de conserto.** Trocar os env_remove avulsos por um laço sobre warden_java::JAVA_ENV_OVERRIDES em player_install.rs e server_pack.rs. Na busca de Javas do portablemc, retirar as mesmas variáveis (mudança marcada como do Warden) ou ressalvar a ARCHITECTURE. Fazer junto de pb-18, que mexe nos mesmos pontos.

**Teste que deve falhar antes do conserto.** No molde do teste de process/mod.rs:716-733: o comando montado em cada lugar retira as três variáveis. Hoje falta JDK_JAVA_OPTIONS.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-31 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1738-1739,1744)

### pb-96: A duração mostrada depois de o jogo fechar pode ter até 2 segundos a mais

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `crates/warden-launcher/src/process/mod.rs:525-556`

**Resumo.** A duração mostrada depois de o jogo fechar pode ter até 2 segundos a mais.

**O defeito.** A duração mostrada depois de o jogo fechar pode ter até 2 segundos a mais. Onde: crates/warden-launcher/src/process/mod.rs:525-556. Avisos do pacote: O risco é no modo de desenvolvimento, nos testes de rede e em quem exportou as chaves no sistema; no app instalado elas ficam no cofre. Nos testes, só chaves de MENTIRA; nunca imprima o ambiente real. Não use env_clear no jogo nem no Java. O portablemc é uma cópia conferida por hash: a mudança entra como patch NOVO em third_party/portablemc/patches/ (próximo número livre) e no WARDEN.md, senão o teste copia_e_o_crate_original_mais_os_patches reprova. O pb-96 (a duração do teste) está aqui só porque mexe no mesmo process/mod.rs: commit próprio, por último. DE CARONA (só comentário, no mesmo commit do achado mais próximo): player_install.rs:205 e warden-server/src/install.rs:726: fechar o Warden não encerra o instalador no Linux.

**Quando acontece.** O jogo trava e o Crash Assistant fica aberto segurando a saída. "O jogo fechou depois de Y" conta também os até 2 s que o Warden esperou.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Guardar o tempo decorrido logo depois de child.wait() e usá-lo no GameExit.

**Teste que deve falhar antes do conserto.** Em tests/processo.rs, no caso da janela aberta pelo jogo que travou: a duração fica abaixo do tempo da espera. Hoje inclui os 2 s.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-17 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1696-1697)
