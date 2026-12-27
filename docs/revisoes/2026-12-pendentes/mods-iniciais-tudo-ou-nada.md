<!-- gerado por gera-pendentes.py -->

# Mods iniciais: ou entram todos, ou a tela diz a verdade

- **Pacote:** `mods-iniciais-tudo-ou-nada`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** [`adicionar-arquivo-e-loja`](adicionar-arquivo-e-loja.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-project/src/initial_mods.rs`: pb-125: teste: Em tests/initial_mods.rs: project.toml que não pode ser lido; no fim nenhum mod fica no pack.
- `crates/warden-project/src/add/mod.rs`: pb-125: Gravar o project.toml e a config do Crash Assistant na mesma transação dos mods, para tudo entrar ou nada. A trava do pack não muda.
- `crates/warden-project/tests/initial_mods.rs`: pb-125: teste: Em tests/initial_mods.rs: project.toml que não pode ser lido; no fim nenhum mod fica no pack.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

A trava do pack não muda: a gravação entra na mesma transação que já existe.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): add/mod.rs depois de adicionar-arquivo-e-loja.

## Achados

### pb-125: Mods iniciais entram no pack, mas a tela diz que não entraram

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** mods
- **Onde:** `crates/warden-project/src/initial_mods.rs:634-656,746-789; apps/desktop/src-tauri/src/commands/initial_mods.rs:82-85; apps/desktop/src/i18n/pt-BR/mods-iniciais.ts:94`
- **Também em:** `apps/desktop/src-tauri/src/commands/initial_mods.rs:82-85`, `apps/desktop/src/i18n/pt-BR/mods-iniciais.ts:94`

**Resumo.** Ao criar um pack, os mods iniciais podem entrar e a tela dizer que não entraram.

**O defeito.** Mods iniciais entram no pack, mas a tela diz que não entraram. Onde: crates/warden-project/src/initial_mods.rs:634-656,746-789; apps/desktop/src-tauri/src/commands/initial_mods.rs:82-85; apps/desktop/src/i18n/pt-BR/mods-iniciais.ts:94. Avisos do pacote: A trava do pack não muda: a gravação entra na mesma transação que já existe.

**Quando acontece.** Os mods são gravados e a segunda gravação (project.toml e config do Crash Assistant) falha. O aviso diz que os mods iniciais não entraram e a lista não se atualiza, mas eles estão no pack.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Gravar o project.toml e a config do Crash Assistant na mesma transação dos mods, para tudo entrar ou nada. A trava do pack não muda.

**Teste que deve falhar antes do conserto.** Em tests/initial_mods.rs: project.toml que não pode ser lido; no fim nenhum mod fica no pack. Hoje ficam.

**Risco do conserto.** CheckedAdd guarda a transação em campo privado: precisa de um ponto para acrescentar arquivos antes de gravar.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-62 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1846)
