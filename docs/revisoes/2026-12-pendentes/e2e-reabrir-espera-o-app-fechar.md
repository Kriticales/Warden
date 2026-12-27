<!-- gerado por gera-pendentes.py -->

# Os testes que fecham e reabrem o app esperam a cópia antiga sair

- **Pacote:** `e2e-reabrir-espera-o-app-fechar`
- **Gravidade mais alta:** média · **Achados:** 1 (gravidade: 1 média)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** nada
- **Vem antes de:** [`e2e-depois-dos-prs`](e2e-depois-dos-prs.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/e2e/reopen-app.ts (novo)`: a espera e a reabertura
- `apps/desktop/e2e/reopen-app.test.ts (novo)`: os testes da espera
- `apps/desktop/wdio.conf.ts`: só ligar a função no gancho `before`
- `docs/QUALITY.md`: uma frase na seção dos testes de tela

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

SÓ DEPOIS DO TREM DOS PRS

PEDIDO DO DONO (testes instáveis). apps/desktop/wdio.conf.ts é mexido pelo PR 9: parta do tronco já com ele. Confira EXECUTANDO se o browser.overwriteCommand('reloadSession', ...) continua valendo depois da primeira troca de sessão; se não valer, importe a função nova nos arquivos de teste (nesse caso smoke, settings, axe e app-nao-pagina também já terão entrado pelo trem). Não mate a cópia antiga às escondidas: passado o prazo, reprove dizendo o número do processo. No Windows a consulta dos processos só se prova na CI. Meça quanto a espera soma ao tempo total.

## Achados

### pa-8: Testes de tela: reabrir o app logo depois de fechar às vezes não abre nada e estoura em 60 s (reloadSession)

- **Gravidade:** média · **Esforço:** M · **Categoria:** teste-instavel
- **Onde:** `apps/desktop/e2e/full-flow.e2e.ts:231`
- **Também em:** `apps/desktop/src-tauri/src/lib.rs:78`, `apps/desktop/e2e/reopen-app.ts (novo)`, `apps/desktop/e2e/reopen-app.test.ts (novo)`, `apps/desktop/wdio.conf.ts`, `docs/QUALITY.md`

**Resumo.** Alguns testes de tela fecham e reabrem o app tão depressa que a cópia nova encontra a antiga ainda aberta e sai calada; o teste espera 60 segundos e falha. Os testes passam a esperar a antiga fechar.

**O defeito.** Testes de tela: reabrir o app logo depois de fechar às vezes não abre nada e estoura em 60 s (reloadSession)

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

VALE. São 2 casos, não 1: full-flow (51869359831.1) e perf/meus-packs (51804767929.4), que estava anotado só como estouro de 60 s. Contei nos 82 logs baixados: em 4.752 aberturas do app, só essas 2 chegam ao aviso do GTK (dbind-WARNING) e nunca escrevem 'Warden abrindo'. O código explica: a instância única é o primeiro plugin e, quando o nome no D-Bus ainda é da cópia antiga, faz `process::exit(0)` antes do setup, que é onde sai o 'Warden abrindo' (tauri-plugin-single-instance 2.5.2, platform_impl/linux.rs). O WebDriver não sabe que o app saiu e espera. É INFERÊNCIA forte: nenhum log grava o motivo da saída; o comentário em meus-packs.e2e.ts:88-96 culpava 'o GTK no Xvfb'. É corrida do teste: quem fecha e reabre em menos de 1 s é o WebDriver.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Só começa depois do trem dos PRs: apps/desktop/wdio.conf.ts é mexido pelo PR 9. São 46 chamadas de reloadSession em e2e/ (contadas agora).

**Quando acontece.** Qualquer spec: reloadSession fecha a sessão e abre outra na hora; se a cópia antiga ainda segura o nome da instância única, a nova sai calada e o gancho ou o teste estoura em 60 s. Cerca de 1 em 160 execuções do E2E.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** Um lugar só. Arquivo novo e2e/reopen-app.ts com: (a) `runningCopies(application)`, que lista os processos cujo executável é o do teste (Linux: /proc/*/exe, ignorando zumbi; Windows: consulta por ExecutablePath); (b) `waitForExit(...)`: laço curto que termina quando não há cópia viva e, passado o limite de 15 s, reprova dizendo o pid (não mata nada às escondidas); (c) `reopenApp(original)`: encerra a sessão, espera a saída e então chama o reloadSession original (a segunda tentativa de encerrar a sessão ele mesmo já ignora). Ligar em wdio.conf.ts, no gancho `before`, com browser.overwriteCommand('reloadSession', reopenApp): as 46 chamadas passam a usar sem editar 43 arquivos, e uma chamada nova já nasce certa. O caminho do executável vem de APPLICATION, que já está ali. Conferir executando que o overwriteCommand continua valendo depois da troca de sessão; se não, trocar as chamadas por um auxiliar importado e proibir a chamada direta no ESLint.

**Teste que deve falhar antes do conserto.** Vitest em e2e/reopen-app.test.ts (a configuração já inclui e2e/**/*.test.ts): waitForExit só termina depois de a cópia falsa sair, e reprova com o pid quando ela não sai. Prova no app real: abrir uma segunda cópia com a mesma WARDEN_DATA_ROOT, encerrá-la 3 s depois e chamar reloadSession nesse meio tempo; hoje estoura em 60 s, depois passa.

**Risco do conserto.** Baixo para o app (não muda). TOCA EM apps/desktop/wdio.conf.ts, que o PR 9 também muda (gancho onComplete): entrar depois do PR 9. settings.e2e.ts:40 chama reloadSession, mas não precisa ser editado neste plano. Medir o tempo total: a espera é paga em toda reabertura (hoje a mediana entre as duas aberturas é de cerca de 0,8 s).

**De onde veio.** docs/revisoes/2026-12-revisao-completa.md:275; para-depois.md:42-46 (item instaveis-3 de pendentes/a/levantamento)
