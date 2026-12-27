<!-- gerado por gera-pendentes.py -->

# Uma versão do Minecraft que o Warden ainda não conhece abre no Java automático

- **Pacote:** `teste-minecraft-fora-da-tabela`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `app-scripts-servidor-local` (já entrou), `teste-config-desmarcada-na-1-1-2` (já entrou), `packs-apagar-sem-prometer-lixeira` (já entrou), [`apagar-e-recriar-pack`](apagar-e-recriar-pack.md) (pendente), [`publicar-aviso-nao-testada`](publicar-aviso-nao-testada.md) (pendente), [`forge-arquivos-inteiros`](forge-arquivos-inteiros.md) (pendente), [`erros-sem-pasta-do-usuario`](erros-sem-pasta-do-usuario.md) (pendente), [`java-escolha-e-download`](java-escolha-e-download.md) (pendente), [`configs-gravacao-avisada`](configs-gravacao-avisada.md) (pendente)
- **Vem antes de:** [`docs-arquitetura`](docs-arquitetura.md), [`rust-formatacao`](rust-formatacao.md), [`testes-rust-firmes`](testes-rust-firmes.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/test_session.rs`: pb-94: teste: Versão fora da tabela com um JSON simulado que pede Java 25: a escolha automática devolve 25. Hoje dá VERSION_REQUIREMENT_UNKNOWN.
- `crates/warden-java/src/policy.rs`: pb-94: Fora da tabela, ler o javaVersion do JSON oficial da versão (manifesto da Mojang) e passá-lo à escolha do Java, que já aceita VersionJavaRequirement.…
- `docs/ARCHITECTURE.md`: pb-94: só o trecho deste assunto (Versão do Minecraft fora da tabela não abre no Automático, embora a arquitetura…)
- `apps/desktop/src/features/pack-editor/test-settings/TestSettingsDialog.tsx`: pb-95: teste: Teste do diálogo com decisão automática sem regra: não aparece o número do Java. Hoje aparece.
- `crates/warden-launcher/src/engine/pmc.rs`: só se a leitura do JSON da versão tiver de sair do motor
- `apps/desktop/src-tauri/src/lock_rule_tests/cases/test_session.rs`: caso da leitura nova
- `apps/desktop/src-tauri/src/lock_rule_tests/rules/test_session.rs`: linha da leitura nova
- `apps/desktop/src/features/pack-editor/PackEditor.test.tsx`: só se o teste do diálogo de ajustes morar ali; senão, arquivo novo em test-settings/

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Caminho novo de rede antes do teste: só SEM a trava do pack (ADR-0078). Passe pelo portão de rede de lock_rule_tests. Sem internet e sem cópia guardada, o erro de hoje continua. Se o conserto crescer além de 2 horas, faça só o segundo achado (a tela não promete o que não funciona) e relate.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): test_session.rs depois de app-scripts-servidor-local, teste-config-desmarcada-na-1-1-2, apagar-e-recriar-pack, fim-do-teste-sem-espera, publicar-aviso-nao-testada; policy.rs depois de java-escolha-e-download; pmc.rs depois de forge-arquivos-inteiros, erros-sem-pasta-do-usuario; test_session.rs antes de testes-rust-firmes; PackEditor.test.tsx depois de packs-apagar-sem-prometer-lixeira, configs-gravacao-avisada.

## Achados

### pb-94: Versão do Minecraft fora da tabela não abre no Automático, embora a arquitetura diga que sim

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** java
- **Onde:** `docs/ARCHITECTURE.md:521; apps/desktop/src-tauri/src/test_session.rs:685-703; crates/warden-java/data/compatibility.toml`
- **Também em:** `apps/desktop/src-tauri/src/test_session.rs:685-703`, `crates/warden-java/data/compatibility.toml`

**Resumo.** Numa versão nova do Minecraft que ainda não está na tabela do Warden, o teste não abre no Java automático.

**O defeito.** Versão do Minecraft fora da tabela não abre no Automático, embora a arquitetura diga que sim. Onde: docs/ARCHITECTURE.md:521; apps/desktop/src-tauri/src/test_session.rs:685-703; crates/warden-java/data/compatibility.toml. Avisos do pacote: Caminho novo de rede antes do teste: só SEM a trava do pack (ADR-0078). Passe pelo portão de rede de lock_rule_tests. Sem internet e sem cópia guardada, o erro de hoje continua. Se o conserto crescer além de 2 horas, faça só o segundo achado (a tela não promete o que não funciona) e relate.

**Quando acontece.** Sai um Minecraft que a tabela do Warden ainda não conhece (ela vai até antes do 27.0). No Automático, Testar dá erro de versão desconhecida até a pessoa escolher um Java à mão ou sair um Warden novo.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim: VersionJavaRequirement só é usado em testes, e o app informa sempre que o JSON não foi lido.

**Plano de conserto.** Fora da tabela, ler o javaVersion do JSON oficial da versão (manifesto da Mojang) e passá-lo à escolha do Java, que já aceita VersionJavaRequirement. A leitura usa a rede e tem de acontecer sem a trava do pack (ADR-0078). Sem rede e sem cópia guardada, manter o erro de hoje.

**Teste que deve falhar antes do conserto.** Versão fora da tabela com um JSON simulado que pede Java 25: a escolha automática devolve 25. Hoje dá VERSION_REQUIREMENT_UNKNOWN.

**Risco do conserto.** Médio: é um caminho novo de rede antes do teste. Conferir pelo portão da regra da trava.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-12 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1685)

### pb-95: Ajustes do teste mostram "Automático: Java 25" onde o Automático não funciona

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** java
- **Onde:** `apps/desktop/src/features/pack-editor/test-settings/TestSettingsDialog.tsx:323; crates/warden-java/src/policy.rs:294-309`
- **Também em:** `crates/warden-java/src/policy.rs:294-309`

**Resumo.** Nos ajustes do teste, a tela mostra "Automático: Java 25" num caso em que o automático não funciona.

**O defeito.** Ajustes do teste mostram "Automático: Java 25" onde o Automático não funciona. Onde: apps/desktop/src/features/pack-editor/test-settings/TestSettingsDialog.tsx:323; crates/warden-java/src/policy.rs:294-309. Avisos do pacote: Caminho novo de rede antes do teste: só SEM a trava do pack (ADR-0078). Passe pelo portão de rede de lock_rule_tests. Sem internet e sem cópia guardada, o erro de hoje continua. Se o conserto crescer além de 2 horas, faça só o segundo achado (a tela não promete o que não funciona) e relate.

**Quando acontece.** Numa versão fora da tabela, com um Java escolhido à mão, a lista oferece "Automático: Java 25". A pessoa troca para ele e o teste não abre.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, visto por leitura.

**Plano de conserto.** Quando a decisão automática não vem de regra nenhuma, mostrar só "Automático", sem número. Se pb-94 for feito, este caso deixa de existir: conferir antes.

**Teste que deve falhar antes do conserto.** Teste do diálogo com decisão automática sem regra: não aparece o número do Java. Hoje aparece.

**Risco do conserto.** Nenhum desenho novo: só some o complemento do texto.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-13 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1686)
