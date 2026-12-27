<!-- gerado por gera-pendentes.py -->

# Depois de um travamento, o botão leva à Fabric API certa nos packs com o Sinytra Connector

- **Pacote:** `diag-fabric-api-com-o-connector`
- **Gravidade mais alta:** média · **Achados:** 1 (gravidade: 1 média)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `diag-aviso-ignorado-que-vira-erro` (já entrou)
- **Vem antes de:** [`diag-dependencia-num-cartao-so`](diag-dependencia-num-cartao-so.md), [`diagnostico-dependencias-certas`](diagnostico-dependencias-certas.md), [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md), [`diagnostico-mod-em-zip`](diagnostico-mod-em-zip.md), [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md), [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md), [`rust-formatacao`](rust-formatacao.md), [`travou-causa-certa`](travou-causa-certa.md)

## O que o conserto pode alterar

- `crates/warden-diagnostics/src/pretest/rules.rs`: a função que troca o id, usada também pelo pré-teste
- `crates/warden-diagnostics/src/pretest/mod.rs`: só exportar
- `crates/warden-diagnostics/src/lib.rs`: só exportar
- `apps/desktop/src-tauri/src/commands/diagnostics/crash.rs`: a troca nas correções
- `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`: casos novos, no fim

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Uma regra só, num lugar só: o pré-teste e o pós-travamento usam a mesma função. Sem o Connector nos jars do pack, nada muda. O padrão do log (log-patterns.toml) não muda.

## Achados

### pa-22: Depois de um travamento, com o Sinytra Connector, o botão leva à Fabric API original

- **Gravidade:** média · **Esforço:** M · **Categoria:** bug
- **Onde:** `crates/warden-diagnostics/data/log-patterns.toml:155`
- **Também em:** `apps/desktop/src-tauri/src/commands/diagnostics/crash.rs:96`, `crates/warden-diagnostics/src/pretest/rules.rs`, `crates/warden-diagnostics/src/pretest/mod.rs`, `crates/warden-diagnostics/src/lib.rs`, `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`

**Resumo.** Num pack de NeoForge com o Sinytra Connector, depois de um travamento por falta da Fabric API, o botão Adicionar leva à versão errada dela, e o jogo trava de novo. Passa a levar à Forgified Fabric API.

**O defeito.** Depois de um travamento, com o Sinytra Connector, o botão leva à Fabric API original

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

O padrão usa mod_id = "{dependency}"; nada em postcrash conhece o Connector. A troca pela Forgified só existe no pré-teste (rules.rs:999 e 1188).

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: rules.rs já troca para FORGIFIED_SLUG no pré-teste; crash.rs não troca.

**Quando acontece.** NeoForge com Connector, sem a Forgified: o log diz que falta fabric_api, a pessoa clica em Adicionar, entra a original, que o Connector descarta, e o jogo trava igual.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** rules.rs: expor uma função pequena (há Connector no pack? e a dependência é a Fabric API? então forgified-fabric-api), usada pelo pré-teste e pelo pós-crash. crash.rs: depois de analyze_session, com os jars do índice já lidos (mod_paths), trocar mod_id das correções AddDependency quando o pack é Forge ou NeoForge com Connector.

**Teste que deve falhar antes do conserto.** diagnostics/tests.rs: sessão com o log real de fabric_api faltando e o jar do Connector no pack: a correção deve ser forgified-fabric-api; sem o Connector, a original. O primeiro falha hoje.

**Risco do conserto.** Um mod Forge que cite "fabric_api" sem Connector não muda. Nenhum efeito na trava.

**De onde veio.** docs/versoes/1.1.3.md:232 (item notas-59 de pendentes/a/levantamento)
