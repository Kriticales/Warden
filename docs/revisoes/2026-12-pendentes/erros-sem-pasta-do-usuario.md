<!-- gerado por gera-pendentes.py -->

# Os detalhes técnicos dos erros nunca mostram a sua pasta de usuário

- **Pacote:** `erros-sem-pasta-do-usuario`
- **Gravidade mais alta:** baixa · **Achados:** 2 (gravidade: 2 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** [`processos-sem-chaves`](processos-sem-chaves.md) (pendente), [`forge-arquivos-inteiros`](forge-arquivos-inteiros.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md), [`teste-minecraft-fora-da-tabela`](teste-minecraft-fora-da-tabela.md)

## O que o conserto pode alterar

- `crates/warden-core/src/path.rs`: pb-86: Na função única, casar barras dos dois tipos, forma file:/ e, no Windows, qualquer caixa; crates/warden-diagnostics/src/redact.rs é a referência.; pb-87: Uma função única em warden-core, usada pelos três. Fazer junto do item da troca por texto exato.
- `crates/warden-launcher/src/engine/pmc.rs`: pb-86: Na função única, casar barras dos dois tipos, forma file:/ e, no Windows, qualquer caixa; crates/warden-diagnostics/src/redact.rs é a referência.; pb-87: Uma função única em warden-core, usada pelos três. Fazer junto do item da troca por texto exato.
- `crates/warden-server/src/install.rs`: pb-86: Na função única, casar barras dos dois tipos, forma file:/ e, no Windows, qualquer caixa; crates/warden-diagnostics/src/redact.rs é a referência.; pb-87: Uma função única em warden-core, usada pelos três. Fazer junto do item da troca por texto exato.
- `crates/warden-instance/src/player_install.rs`: pb-86: Na função única, casar barras dos dois tipos, forma file:/ e, no Windows, qualquer caixa; crates/warden-diagnostics/src/redact.rs é a referência.; pb-87: Uma função única em warden-core, usada pelos três. Fazer junto do item da troca por texto exato.
- `crates/warden-core/src/lib.rs`: a exportação da função

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Privacidade. Primeiro a função única em warden-core, depois as três trocas. Não pode trocar a pasta de quem tem nome parecido (nome2). crates/warden-diagnostics/src/redact.rs é só referência: não mexa nele.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): pmc.rs depois de forge-arquivos-inteiros e antes de teste-minecraft-fora-da-tabela; install.rs depois de processos-sem-chaves; player_install.rs depois de processos-sem-chaves; src/lib.rs depois de processos-sem-chaves, forge-arquivos-inteiros.

## Achados

### pb-86: A pasta do usuário pode aparecer nos detalhes técnicos em outra escrita

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** privacidade
- **Onde:** `crates/warden-launcher/src/engine/pmc.rs:651`

**Resumo.** O nome da sua conta do Windows pode aparecer nos detalhes técnicos de um erro quando o caminho vem escrito de outro jeito.

**O defeito.** A pasta do usuário pode aparecer nos detalhes técnicos em outra escrita. Onde: crates/warden-launcher/src/engine/pmc.rs:651. Avisos do pacote: Privacidade. Primeiro a função única em warden-core, depois as três trocas. Não pode trocar a pasta de quem tem nome parecido (nome2). crates/warden-diagnostics/src/redact.rs é só referência: não mexa nele.

**Quando acontece.** Um erro traz file:/C:/Users/nome ou outra caixa; a troca por texto exato não casa e o nome do usuário fica nos Detalhes técnicos, que ele pode colar num relato.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Na função única, casar barras dos dois tipos, forma file:/ e, no Windows, qualquer caixa; crates/warden-diagnostics/src/redact.rs é a referência.

**Teste que deve falhar antes do conserto.** Teste em warden-core com as três escritas; hoje duas passam sem troca.

**Risco do conserto.** Não trocar pasta com nome parecido (nome2).

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-54 (&lt;registros da revisão&gt;/para-depois.md:175); s4-29 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1730)

### pb-87: A troca da pasta do usuário por &lt;usuário&gt; está repetida em três lugares

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** privacidade
- **Onde:** `crates/warden-launcher/src/engine/pmc.rs:651; crates/warden-server/src/install.rs:783; crates/warden-instance/src/player_install.rs:376`
- **Também em:** `crates/warden-server/src/install.rs:783`, `crates/warden-instance/src/player_install.rs:376`

**Resumo.** A troca que esconde essa pasta está escrita três vezes no código, e as três têm a mesma falha.

**O defeito.** A troca da pasta do usuário por &lt;usuário&gt; está repetida em três lugares. Onde: crates/warden-launcher/src/engine/pmc.rs:651; crates/warden-server/src/install.rs:783; crates/warden-instance/src/player_install.rs:376. Avisos do pacote: Privacidade. Primeiro a função única em warden-core, depois as três trocas. Não pode trocar a pasta de quem tem nome parecido (nome2). crates/warden-diagnostics/src/redact.rs é só referência: não mexa nele.

**Quando acontece.** Uma correção de privacidade precisa ser feita três vezes, e uma pode ficar para trás.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Uma função única em warden-core, usada pelos três. Fazer junto do item da troca por texto exato.

**Teste que deve falhar antes do conserto.** Os testes atuais dos três lugares continuam passando; o da função nova fica em warden-core.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-52 (&lt;registros da revisão&gt;/para-depois.md:174); s4-25 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1723-1724)
