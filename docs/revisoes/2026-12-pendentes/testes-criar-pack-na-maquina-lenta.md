<!-- gerado por gera-pendentes.py -->

# O teste da criação de um pack Forge deixa de reprovar sempre na máquina de desenvolvimento, com a causa descoberta

- **Pacote:** `testes-criar-pack-na-maquina-lenta`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** `app-abre-e-limpa-sobras` (já entrou)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `apps/desktop/src/features/packs/components/CreatePackWizard.test.tsx`: só o caso "cria um pack Forge 1.20.1 com as versões do catálogo e abre o pack"

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

PEDIDO DO DONO (testes instáveis). Investigação curta: no máximo umas 2 h de máquina e nenhuma mudança no app. Não aumente a espera de todos os testes (test/setup.ts) nem enfraqueça a exigência. Rode só esse arquivo, com um timeout na frente e a máquina sem outra carga pesada (anote o uptime). Se a causa for do app, pare e descreva: CreatePackWizard.tsx é do pacote abrir-e-criar-pack, da onda 4.

## Achados

### pa-42: O teste "cria um pack Forge 1.20.1…" reprova sempre na VPS, sem causa conhecida

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** teste-instavel
- **Onde:** `apps/desktop/src/features/packs/components/CreatePackWizard.test.tsx:248`
- **Também em:** `apps/desktop/src/test/setup.ts:17`, `apps/desktop/vitest.config.ts:11`

**Resumo.** Um teste da criação de pack falha toda vez na máquina de desenvolvimento e nunca no GitHub. Ninguém descobriu por quê. O pacote descobre e conserta o teste; se houver defeito no app, ele fica registrado.

**O defeito.** O teste não acha o título "Vale Sereno" do pack aberto, no fim da criação.

COMO ESTÁ HOJE (levantamento de 26/12/2026): falhou em 3 de 3 rodadas na VPS (duas com o conserto daquele pacote, uma sem ele) e em 0 de 343 na CI. A causa não foi investigada.

SEGUNDA PASSADA DO PLANEJADOR (por leitura; nada foi executado):

O relatório falava em "espera de 1 s", mas test/setup.ts já põe a espera em 5 s desde outubro (0bfbc0b1) e o limite do teste é 15 s (vitest.config.ts). Então lentidão pura precisa ser medida, não suposta: ou a tela do pack passa de 5 s, ou o teste inteiro passa de 15 s, ou há defeito (do teste ou do app).

**Quando acontece.** Rodar CreatePackWizard.test.tsx na VPS: a última espera, pelo título do pack aberto, reprova.

**Prova.** consertos2/ui-packs-iniciais-e-importar.md, linhas 19 e 24. Nada foi executado nesta passada.

**Plano de conserto.** 1) Rodar só esse arquivo no tronco, 3 vezes, guardando a saída e o tempo de cada etapa. 2) Rodar com a espera do título e o limite daquele teste bem maiores, só para medir. 3) Passou com folga: é lentidão; ajustar o prazo DAQUELA espera (ou daquele teste), com o número medido num comentário. Não passou: ler o que está na tela na hora da falha e achar a causa; se for do teste, consertar; se for do app, NÃO consertar aqui: descrever no relatório (arquivo, linha, cenário) para virar registro. Se não falhar mais em nenhuma rodada, dizer isso com os números e não mexer.

**Teste que deve falhar antes do conserto.** O próprio teste: falha hoje na VPS e tem de passar 10 vezes seguidas, com a mesma exigência (o título do pack aberto).

**Risco do conserto.** Esconder um defeito do app aumentando prazo: por isso a medida vem antes.

**De onde veio.** consertos2/ui-packs-iniciais-e-importar.md:24 (item instaveis-8 de pendentes/a/levantamento)
