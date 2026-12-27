<!-- gerado por gera-pendentes.py -->

# Apagar uma conversa do Sensor Sculk na hora da resposta não a traz de volta

- **Pacote:** `ia-conversa-ocupada`
- **Gravidade mais alta:** média · **Achados:** 3 (gravidade: 1 média, 2 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `ia-ids-sem-nomes` (já entrou), `ia-conversa-antiga-com-nome-trocado` (já entrou), `ia-endereco-depois-do-forge` (já entrou)
- **Vem antes de:** [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md), [`ia-leitura-completa`](ia-leitura-completa.md), [`ia-motor-e-respostas`](ia-motor-e-respostas.md), [`rust-formatacao`](rust-formatacao.md), [`trocar-versao-e-previa`](trocar-versao-e-previa.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/ai.rs`: pb-26: Mover state.ai.begin e a guarda para antes de store.load, mantendo a volta sem erro quando não há pergunta pendente.; pb-27: Em ai.rs, send_impl e standalone_send_impl (ai.rs:1885, redação na 1903) passam a usar redator.learning_from(log cru da sessão) quando a origem é uma…
- `apps/desktop/src-tauri/src/ai_tools/read.rs`: pb-27: Em ai.rs, send_impl e standalone_send_impl (ai.rs:1885, redação na 1903) passam a usar redator.learning_from(log cru da sessão) quando a origem é uma…
- `apps/desktop/src-tauri/src/commands/ai_proposals.rs`: pb-28: Avisar também no erro, com uma função testável como remove_and_notify de commands/inventory.rs.
- `apps/desktop/src-tauri/src/ai_tools/proposals.rs`: pb-28: Avisar também no erro, com uma função testável como remove_and_notify de commands/inventory.rs.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

redact_questions (commands/ai.rs) muda antes na onda3 (ia-conversa-antiga-com-nome-trocado e ia-endereco-depois-do-forge): parta do que eles deixaram. No achado do nome que só o log conhece, arquivo e link avulsos ficam de fora: diga isso no código. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/ai.rs:251-254 e 1897: a conversa sem pack não tem proposta.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): ai.rs depois de ia-conversa-antiga-com-nome-trocado, ia-endereco-depois-do-forge e antes de ia-leitura-completa, ia-motor-e-respostas; read.rs depois de ia-ids-sem-nomes e antes de diagnostico-relatorio-por-modo, ia-leitura-completa; proposals.rs depois de ia-ids-sem-nomes e antes de trocar-versao-e-previa.

## Achados

### pb-26: Resposta da IA lê a conversa antes de marcá-la como ocupada

- **Gravidade:** média · **Esforço:** P · **Categoria:** ia
- **Onde:** `apps/desktop/src-tauri/src/commands/ai.rs:1045-1054 e 1804-1813`

**Resumo.** Se você apaga uma conversa do Sensor Sculk no instante em que a resposta começa, ela pode reaparecer depois.

**O defeito.** Resposta da IA lê a conversa antes de marcá-la como ocupada. Onde: apps/desktop/src-tauri/src/commands/ai.rs:1045-1054 e 1804-1813. Avisos do pacote: redact_questions (commands/ai.rs) muda antes na onda3 (ia-conversa-antiga-com-nome-trocado e ia-endereco-depois-do-forge): parta do que eles deixaram. No achado do nome que só o log conhece, arquivo e link avulsos ficam de fora: diga isso no código. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/ai.rs:251-254 e 1897: a conversa sem pack não tem proposta.

**Quando acontece.** A pessoa apaga ou descarta a conversa no instante em que a resposta começa: a conversa volta quando a resposta é gravada.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li run_impl (ai.rs:1046 load, 1050 begin) e standalone_run_impl (1805 e 1809): a leitura vem antes da marca. No envio (send_impl) a ordem já é a certa. | LEVANTAMENTO: Sim, nas duas funções (run_impl e standalone_run_impl). O pacote pendente ia-ids-sem-nomes não cobre. | Outra fonte (registro-17): Lido: run_impl faz store.load (1046) e só depois state.ai.begin (1050); standalone_run_impl, 1805 e 1809. | Outra fonte (s1-9): Sim, conferido por outro leitor nestas linhas (pb-26 e pb-26). É o mesmo item: contar uma vez.

**Plano de conserto.** Mover state.ai.begin e a guarda para antes de store.load, mantendo a volta sem erro quando não há pergunta pendente.

**Teste que deve falhar antes do conserto.** Apagar a conversa entre a leitura e a marca (gancho de teste): hoje ela reaparece; deve dar ocupada ou não encontrada.

**Risco do conserto.** Garantir que a guarda solte a marca em todas as saídas.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-25 (&lt;registros da revisão&gt;/para-depois.md:40 e 64); registro-17 (docs/revisoes/2026-12-revisao-completa.md:205); s1-9 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:12 (acab-aviso-perdido-na-primeira-leitura)); s3-87 (pendentes/sobras-2612.md:1409-1410 e 1413)

### pb-27: Nome de jogador que só o log conhece vai à IA quando a pessoa o escreve numa pergunta de seguimento

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** ia
- **Onde:** `apps/desktop/src-tauri/src/commands/ai.rs:1239`

**Resumo.** O nome de um jogador que só aparece no log é escondido no log, mas vai à IA se você o escreve numa pergunta de seguimento.

**O defeito.** Nome de jogador que só o log conhece vai à IA quando a pessoa o escreve numa pergunta de seguimento. Onde: apps/desktop/src-tauri/src/commands/ai.rs:1239. Avisos do pacote: redact_questions (commands/ai.rs) muda antes na onda3 (ia-conversa-antiga-com-nome-trocado e ia-endereco-depois-do-forge): parta do que eles deixaram. No achado do nome que só o log conhece, arquivo e link avulsos ficam de fora: diga isso no código. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/ai.rs:251-254 e 1897: a conversa sem pack não tem proposta.

**Quando acontece.** O log do teste diz "Setting user: Fulano", e o nome nas Configurações é outro. O texto inicial sai com &lt;jogador&gt;, mas a pergunta "por que o Fulano cai?" vai com o nome ao provedor.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Metade resolvida: o texto inicial e a nota aprendem os nomes do log (43062cde; ai_tools/initial.rs:180-182 e 210). As perguntas de seguimento ainda usam só o redator das configurações (ai.rs:1239).

**Plano de conserto.** Em ai.rs, send_impl e standalone_send_impl (ai.rs:1885, redação na 1903) passam a usar redator.learning_from(log cru da sessão) quando a origem é uma sessão gravada (mesma leitura de read_log_text) e run_impl repete isso em redact_questions. Para arquivo ou link, em que só fica a cópia redigida, guardar os nomes em memória não resolve depois de reabrir: deixar dito no código que esse caso não é coberto. O pa-16 e o pa-17 (onda3) mexem antes na mesma função: parta do que eles deixaram.

**Teste que deve falhar antes do conserto.** commands/ai.rs: sessão com "Setting user: Fulano" e jogador configurado "Jogador"; enviar "o Fulano caiu". Hoje a pergunta gravada contém Fulano; depois contém &lt;jogador&gt;.

**Risco do conserto.** Lê o fim do log a cada pergunta (até o teto de read_log_text), fora da thread da janela, como já é hoje.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-32 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:668)

### pb-28: Proposta da IA que falha depois do ponto de segurança não atualiza o Histórico

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ia
- **Onde:** `apps/desktop/src-tauri/src/commands/ai_proposals.rs:55-63; apps/desktop/src-tauri/src/ai_tools/proposals.rs`
- **Também em:** `apps/desktop/src-tauri/src/ai_tools/proposals.rs`

**Resumo.** Quando uma proposta da IA falha depois de criar o ponto de segurança, o Histórico não mostra esse ponto na hora.

**O defeito.** Proposta da IA que falha depois do ponto de segurança não atualiza o Histórico. Onde: apps/desktop/src-tauri/src/commands/ai_proposals.rs:55-63; apps/desktop/src-tauri/src/ai_tools/proposals.rs. Avisos do pacote: redact_questions (commands/ai.rs) muda antes na onda3 (ia-conversa-antiga-com-nome-trocado e ia-endereco-depois-do-forge): parta do que eles deixaram. No achado do nome que só o log conhece, arquivo e link avulsos ficam de fora: diga isso no código. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/ai.rs:251-254 e 1897: a conversa sem pack não tem proposta.

**Quando acontece.** Aplicar uma proposta de adicionar mod e a internet cair: o ponto de segurança foi criado, mas o Histórico aberto não o mostra até recarregar.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. Só avisa a interface quando dá certo. Também citado nas sobras do pacote acab-dono-remover-e-lixeira. | Outra fonte (s1-23): Sim: só avisa quando dá certo. Mesmo item de pb-28: contar uma vez.

**Plano de conserto.** Avisar também no erro, com uma função testável como remove_and_notify de commands/inventory.rs.

**Teste que deve falhar antes do conserto.** Aplicar com falha forçada depois do ponto: hoje nenhum aviso é emitido; deve haver um do Histórico.

**Risco do conserto.** Mínimo: uma releitura a mais.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-11 (&lt;registros da revisão&gt;/para-depois.md:21); s1-23 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:179 (acab-dono-remover-e-lixeira))
