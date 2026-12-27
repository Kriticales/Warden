<!-- gerado por gera-pendentes.py -->

# Dois testes de tela esperam o app terminar de escrever antes de ler

- **Pacote:** `e2e-endereco-aberto-lido-inteiro`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/e2e/written-file.ts (novo)`: a leitura que espera o conteúdo
- `apps/desktop/e2e/written-file.test.ts (novo)`: os testes dela
- `apps/desktop/e2e/perf-profile.e2e.ts`: só a leitura do arquivo (perto da linha 226)
- `apps/desktop/e2e/relatar-problema.e2e.ts`: só a leitura do arquivo (perto da linha 116)

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

PEDIDO DO DONO (testes instáveis). O app não muda (commands/report/mod.rs é do pacote raio-x-e-relatar-sem-espera). Procure em e2e/ outros usos do mesmo par existsSync + readFileSync sobre arquivo que o APP escreve; se houver algum fora desta posse, diga no relatório.

## Achados

### pa-9: Testes de tela: o endereço "aberto no navegador" é lido antes de o app terminar de gravar o arquivo

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** teste-instavel
- **Onde:** `apps/desktop/e2e/perf-profile.e2e.ts:226`
- **Também em:** `apps/desktop/e2e/relatar-problema.e2e.ts:116`, `apps/desktop/src-tauri/src/commands/perf.rs:226`, `apps/desktop/src-tauri/src/commands/report/mod.rs:199`, `apps/desktop/e2e/written-file.ts (novo)`, `apps/desktop/e2e/written-file.test.ts (novo)`

**Resumo.** Dois testes de tela leem um arquivo antes de o app terminar de escrevê-lo e falham à toa. Passam a esperar o conteúdo.

**O defeito.** Testes de tela: o endereço "aberto no navegador" é lido antes de o app terminar de gravar o arquivo

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

VALE. 1 falha (51899481232.1): Received "". Causa certa pelo código: o gancho de teste do app usa std::fs::write, que cria o arquivo vazio e só depois escreve; o teste espera existsSync e lê logo em seguida. Corrida do teste (o gancho só existe em build de debug). O MESMO defeito está em relatar-problema.e2e.ts:120-123, que ainda não falhou.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Lido só pelo levantamento, com as linhas citadas; gravidade baixa.

**Quando acontece.** Entre criar e escrever, o Node vê o arquivo e lê vazio: o teste reprova com o app certo.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** Auxiliar e2e/written-file.ts: `readWritten(path, timeoutMs)` repete a LEITURA até o conteúdo não estar vazio e devolve o que leu; passado o limite, reprova. Usar nos dois testes no lugar de existsSync + readFileSync; a comparação exata do conteúdo continua igual. Não mexer no app: gravação atômica no gancho também resolveria, mas report/mod.rs é do pacote raio-x-e-relatar-sem-espera.

**Teste que deve falhar antes do conserto.** Vitest em e2e/written-file.test.ts: arquivo criado vazio e preenchido 100 ms depois; a versão com existsSync devolve '' e a nova devolve o conteúdo; arquivo que fica vazio reprova.

**Risco do conserto.** Nenhum para o app. Não toca em wdio.conf.ts nem nos quatro testes dos PRs da CI.

**De onde veio.** docs/revisoes/2026-12-revisao-completa.md:276; para-depois.md:194 (item instaveis-4 de pendentes/a/levantamento)
