<!-- gerado por gera-pendentes.py -->

# O Sensor Sculk sabe quando leu só uma parte do arquivo e lê o log de qualquer jogador

- **Pacote:** `ia-leitura-completa`
- **Gravidade mais alta:** média · **Achados:** 6 (gravidade: 2 médias, 4 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** `ia-ids-sem-nomes` (já entrou), `ia-senha-de-config-some-inteira` (já entrou), `ia-conversa-antiga-com-nome-trocado` (já entrou), `ia-endereco-depois-do-forge` (já entrou), [`ia-conversa-ocupada`](ia-conversa-ocupada.md) (pendente)
- **Vem antes de:** [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md), [`ia-motor-e-respostas`](ia-motor-e-respostas.md), [`publicar-aviso-nao-testada`](publicar-aviso-nao-testada.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/ai_tools/read.rs`: pb-29: Acrescentar ao fim o aviso de que o arquivo segue da linha 401, como limit_lines (linha 322) já faz. Depois de ia-ids-sem-nomes.; pb-31: Levar leitura e redação para spawn_blocking. A redação continua antes do corte, para não vazar um dado partido ao meio. Depois de ia-ids-sem-nomes…; pb-32: Em read.rs (249-254 e 268), mod.rs (155, 159, 176) e standalone.rs (451, 455), trocar redact/redact_keeping_versions pelas versões que respeitam…
- `apps/desktop/src-tauri/src/ai_tools/tests.rs`: pb-29: teste: ai_tools/tests.rs: arquivo de 401 linhas traz o aviso, de 400 não traz; hoje nunca traz.; pb-30: teste: Em ai_tools/tests.rs, log com jogador "link": o texto inicial deve conter session_id "link" e não mostrar o nome no trecho do log.; pb-31: teste: ai_tools/tests.rs: num runtime de uma thread, outra tarefa avança durante a leitura; hoje não avança.; pb-32: teste: ai_tools/tests.rs: jogador "Jogador", sessão com "Setting user: Jogador"; read_log deve devolver &lt;jogador&gt; e não &lt;&lt;jogador&gt;&gt;.
- `apps/desktop/src-tauri/src/ai_tools/standalone.rs`: pb-30: Montar a frase com o session_id depois da redação, juntando-a ao fim do texto já redigido, nas duas funções. É constante do Warden, sem dado pessoal.; pb-32: Em read.rs (249-254 e 268), mod.rs (155, 159, 176) e standalone.rs (451, 455), trocar redact/redact_keeping_versions pelas versões que respeitam…
- `apps/desktop/src-tauri/src/ai_tools/initial.rs`: pb-30: Montar a frase com o session_id depois da redação, juntando-a ao fim do texto já redigido, nas duas funções. É constante do Warden, sem dado pessoal.; pb-33: snapshot devolve erro ou nada quando o pack não pode ser lido, e a comparação com o retrato da conversa não é feita nesse caso.
- `crates/warden-diagnostics/src/redact.rs`: pb-32: Em warden-diagnostics/redact.rs, criar a variante de redact_again que mantém versões.; pb-34: UNC_SERVER passa a aceitar o prefixo \\?\UNC\, inclusive com as barras dobradas do JSON.
- `apps/desktop/src-tauri/src/ai_tools/mod.rs`: pb-32: Em read.rs (249-254 e 268), mod.rs (155, 159, 176) e standalone.rs (451, 455), trocar redact/redact_keeping_versions pelas versões que respeitam…
- `apps/desktop/src-tauri/src/commands/ai.rs`: pb-33: snapshot devolve erro ou nada quando o pack não pode ser lido, e a comparação com o retrato da conversa não é feita nesse caso.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Privacidade: a redação continua ANTES do corte, para um dado partido ao meio não escapar. O texto do consentimento é o mesmo que vai à IA: mantenha a ordem das frases.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): read.rs depois de ia-ids-sem-nomes, ia-conversa-ocupada e antes de diagnostico-relatorio-por-modo; ai_tools/tests.rs depois de ia-ids-sem-nomes, ia-endereco-depois-do-forge e antes de ia-motor-e-respostas; standalone.rs depois de ia-ids-sem-nomes, ia-endereco-depois-do-forge e antes de ia-motor-e-respostas; initial.rs depois de ia-ids-sem-nomes, ia-endereco-depois-do-forge e antes de publicar-aviso-nao-testada; redact.rs depois de ia-senha-de-config-some-inteira, ia-endereco-depois-do-forge; ai_tools/mod.rs depois de ia-ids-sem-nomes, ia-endereco-depois-do-forge e antes de ia-motor-e-respostas; ai.rs depois de ia-conversa-antiga-com-nome-trocado, ia-endereco-depois-do-forge, ia-conversa-ocupada e antes de ia-motor-e-respostas.

## Achados

### pb-29: A IA recebe só 400 linhas de uma config ou relatório sem saber que há mais

- **Gravidade:** média · **Esforço:** P · **Categoria:** ia
- **Onde:** `apps/desktop/src-tauri/src/ai_tools/read.rs:689-712,846-867`

**Resumo.** Num arquivo longo, a IA recebe só as primeiras 400 linhas e ninguém avisa a ela que há mais. Ela pode concluir que algo não existe.

**O defeito.** A IA recebe só 400 linhas de uma config ou relatório sem saber que há mais. Onde: apps/desktop/src-tauri/src/ai_tools/read.rs:689-712,846-867. Avisos do pacote: Privacidade: a redação continua ANTES do corte, para um dado partido ao meio não escapar. O texto do consentimento é o mesmo que vai à IA: mantenha a ordem das frases.

**Quando acontece.** Relatório de travamento com 900 linhas: get_crash_report devolve 400 e nada diz que continua. A IA pode concluir que um mod não aparece no arquivo, e o usuário recebe diagnóstico errado.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li crash_report e read_config (read.rs:705 e 860): .take(FILE_LIMIT) sem aviso; limit_lines só avisa quando passa do limite de bytes. | LEVANTAMENTO: Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Acrescentar ao fim o aviso de que o arquivo segue da linha 401, como limit_lines (linha 322) já faz. Depois de ia-ids-sem-nomes.

**Teste que deve falhar antes do conserto.** ai_tools/tests.rs: arquivo de 401 linhas traz o aviso, de 400 não traz; hoje nunca traz.

**Risco do conserto.** Poucos caracteres a mais por envio.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-46 (&lt;registros da revisão&gt;/para-depois.md:166); s3-93 (pendentes/sobras-2612.md:1447)

### pb-30: Um jogador chamado "Link" ou "Arquivo" impede a IA de ler o log

- **Gravidade:** média · **Esforço:** P · **Categoria:** ia
- **Onde:** `apps/desktop/src-tauri/src/ai_tools/standalone.rs:317 e 354-358; apps/desktop/src-tauri/src/ai_tools/initial.rs:273-278 e 130-141; apps/desktop/src-tauri/src/ai_tools/mod.rs:65-67`
- **Também em:** `apps/desktop/src-tauri/src/ai_tools/initial.rs:273-278 e 130-141`, `apps/desktop/src-tauri/src/ai_tools/mod.rs:65-67`

**Resumo.** Se o jogador se chama "Link" ou "Arquivo", o Warden esconde também o código que a IA usa para abrir o log, e ela não consegue lê-lo.

**O defeito.** Um jogador chamado "Link" ou "Arquivo" impede a IA de ler o log. Onde: apps/desktop/src-tauri/src/ai_tools/standalone.rs:317 e 354-358; apps/desktop/src-tauri/src/ai_tools/initial.rs:273-278 e 130-141; apps/desktop/src-tauri/src/ai_tools/mod.rs:65-67. Avisos do pacote: Privacidade: a redação continua ANTES do corte, para um dado partido ao meio não escapar. O texto do consentimento é o mesmo que vai à IA: mantenha a ordem das frases.

**Quando acontece.** Log colado por link em que um jogador se chama Link: a instrução vira session_id "&lt;jogador&gt;", que as ferramentas não aceitam, e a IA responde sem conseguir ler o log.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li build_initial (standalone.rs:354-362) e redact_whole (initial.rs:130): o session_id entra no texto antes da redação final, com os nomes aprendidos do log. | LEVANTAMENTO: Sim. O session_id é escrito no texto e só depois o texto inteiro é redigido com os nomes aprendidos no log.

**Plano de conserto.** Montar a frase com o session_id depois da redação, juntando-a ao fim do texto já redigido, nas duas funções. É constante do Warden, sem dado pessoal.

**Teste que deve falhar antes do conserto.** Em ai_tools/tests.rs, log com jogador "link": o texto inicial deve conter session_id "link" e não mostrar o nome no trecho do log. O mesmo com "arquivo".

**Risco do conserto.** O consentimento mostra esse mesmo texto: manter a ordem das frases. O pacote ia-ids-sem-nomes mexe nos mesmos arquivos e não cobre este caso.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-8 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:444 (acab-sculk-redacao))

### pb-31: Ler arquivo enorme para a IA ocupa uma thread compartilhada

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ia
- **Onde:** `apps/desktop/src-tauri/src/ai_tools/read.rs:246-255`

**Resumo.** Ler um arquivo enorme para a IA pode deixar outras partes do app esperando.

**O defeito.** Ler arquivo enorme para a IA ocupa uma thread compartilhada. Onde: apps/desktop/src-tauri/src/ai_tools/read.rs:246-255. Avisos do pacote: Privacidade: a redação continua ANTES do corte, para um dado partido ao meio não escapar. O texto do consentimento é o mesmo que vai à IA: mantenha a ordem das frases.

**Quando acontece.** A IA pede um log de centenas de MB: a leitura e a troca de dados pessoais do arquivo inteiro rodam na thread assíncrona, e outras tarefas esperam.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Levar leitura e redação para spawn_blocking. A redação continua antes do corte, para não vazar um dado partido ao meio. Depois de ia-ids-sem-nomes (mesmo arquivo).

**Teste que deve falhar antes do conserto.** ai_tools/tests.rs: num runtime de uma thread, outra tarefa avança durante a leitura; hoje não avança.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-45 (&lt;registros da revisão&gt;/para-depois.md:165); s3-92 (pendentes/sobras-2612.md:1446)

### pb-32: Com o nome padrão "Jogador", o Sculk recebe o marcador dobrado &lt;&lt;jogador&gt;&gt; nas linhas do log

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ia
- **Onde:** `apps/desktop/src-tauri/src/ai_tools/read.rs:249`

**Resumo.** Com o nome padrão "Jogador", a IA recebe a marca de nome escondido escrita duas vezes, uma dentro da outra.

**O defeito.** Com o nome padrão "Jogador", o Sculk recebe o marcador dobrado &lt;&lt;jogador&gt;&gt; nas linhas do log. Onde: apps/desktop/src-tauri/src/ai_tools/read.rs:249. Avisos do pacote: Privacidade: a redação continua ANTES do corte, para um dado partido ao meio não escapar. O texto do consentimento é o mesmo que vai à IA: mantenha a ordem das frases.

**Quando acontece.** Quem nunca trocou o nome de jogador (a maioria) manda ao Sculk linhas do log com &lt;&lt;jogador&gt;&gt;. Não vaza nada; suja a evidência que a pessoa e a IA leem.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Vale, por leitura: log_lines já redige (read.rs:755) e read::call redige de novo com redact (read.rs:252); mod.rs:155 e standalone.rs:451 fazem igual. O comentário de redact_again (redact.rs:1328) descreve exatamente esse efeito. O texto inicial já usa redact_again. "Jogador" é o nome padrão (settings.rs:91).

**Plano de conserto.** Em warden-diagnostics/redact.rs, criar a variante de redact_again que mantém versões. Em read.rs (249-254 e 268), mod.rs (155, 159, 176) e standalone.rs (451, 455), trocar redact/redact_keeping_versions pelas versões que respeitam marcadores.

**Teste que deve falhar antes do conserto.** ai_tools/tests.rs: jogador "Jogador", sessão com "Setting user: Jogador"; read_log deve devolver &lt;jogador&gt; e não &lt;&lt;jogador&gt;&gt;.

**Risco do conserto.** Um log que já trouxesse literalmente &lt;jogador&gt; fica como está, o que é o certo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-13 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:587)

### pb-33: Com o pack.toml ilegível, a conversa diz que todos os mods foram removidos

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ia
- **Onde:** `apps/desktop/src-tauri/src/ai_tools/initial.rs:290-315; apps/desktop/src-tauri/src/commands/ai.rs:1465`
- **Também em:** `apps/desktop/src-tauri/src/commands/ai.rs:1465`

**Resumo.** Se o arquivo principal do pack não puder ser lido por um instante, a conversa diz à IA que todos os mods foram removidos.

**O defeito.** Com o pack.toml ilegível, a conversa diz que todos os mods foram removidos. Onde: apps/desktop/src-tauri/src/ai_tools/initial.rs:290-315; apps/desktop/src-tauri/src/commands/ai.rs:1465. Avisos do pacote: Privacidade: a redação continua ANTES do corte, para um dado partido ao meio não escapar. O texto do consentimento é o mesmo que vai à IA: mantenha a ordem das frases.

**Quando acontece.** A pessoa abre uma conversa antiga com o pack.toml estragado no momento. O retrato sai vazio e a gaveta de detalhes lista todos os mods como removidos.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** snapshot devolve erro ou nada quando o pack não pode ser lido, e a comparação com o retrato da conversa não é feita nesse caso.

**Teste que deve falhar antes do conserto.** Conversa com retrato de mods e pack.toml inválido: nenhuma mudança listada. Hoje lista tudo como removido.

**Risco do conserto.** Conferir com ia-ids-sem-nomes, que mexe na mesma área.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-37 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1757)

### pb-34: Caminho de rede \\?\UNC\servidor\pasta não é escondido

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ia
- **Onde:** `crates/warden-diagnostics/src/redact.rs:399-404`

**Resumo.** Um tipo raro de caminho de rede do Windows não é escondido antes de ir à IA.

**O defeito.** Caminho de rede \\?\UNC\servidor\pasta não é escondido. Onde: crates/warden-diagnostics/src/redact.rs:399-404. Avisos do pacote: Privacidade: a redação continua ANTES do corte, para um dado partido ao meio não escapar. O texto do consentimento é o mesmo que vai à IA: mantenha a ordem das frases.

**Quando acontece.** Um log do Windows com o pack numa pasta de rede traz o nome do servidor nesse formato; ele vai à IA e ao relatório.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. | Outra fonte (registro-6): Lido: UNC_SERVER exige duas barras seguidas do nome; em \\?\UNC\servidor o nome depois das barras é "?" e a expressão não casa. O teste servidor_de_rede_so_no_comeco_do_caminho não tem esse caso.

**Plano de conserto.** UNC_SERVER passa a aceitar o prefixo \\?\UNC\, inclusive com as barras dobradas do JSON.

**Teste que deve falhar antes do conserto.** Caso novo em servidor_de_rede_so_no_comeco_do_caminho.

**Risco do conserto.** Baixo: não esconder \\?\C:\ comum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-41 (&lt;registros da revisão&gt;/para-depois.md:61); registro-6 (docs/revisoes/2026-12-revisao-completa.md:193); s3-34 (pendentes/sobras-2612.md:1186 e 1190)
