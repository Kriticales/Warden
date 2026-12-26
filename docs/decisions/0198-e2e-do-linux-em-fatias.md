# ADR-0198: o E2E do Linux roda em 3 máquinas

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** técnica · **Muda:** na [ADR-0022](0022-testes-e-ci.md), só **como** o E2E do Linux se divide

## Contexto

O E2E era o job mais demorado da CI do Linux: os 46 arquivos rodam um de cada vez, porque dividem a pasta de dados e a porta do driver. São cerca de 10 minutos só de testes.

## Decisão

- **3 máquinas**, cada uma com o seu app compilado e o `--shard N/3` do WebdriverIO, que corta a lista em ordem alfabética em pedaços seguidos. Não há lista mantida à mão: um arquivo novo entra sozinho, e a soma das fatias é sempre a lista inteira.
- **Uma fatia vermelha não cancela as outras.**
- **Fatia que não roda nenhum arquivo é falha.** Com `--shard`, o WebdriverIO sai sem erro nesse caso; o `wdio.conf.ts` confere.
- **Sai o job que procurava o harness.** Se o script `e2e:run` sumir, o E2E falha em vez de ser pulado com um aviso.
- **Um arquivo de E2E novo prepara e limpa o próprio estado.** Os que contam com quem roda antes precisam ficar na mesma fatia:

| Arquivo | Conta com | Fatia (46 arquivos) |
|---|---|---|
| `app-nao-pagina`, `axe` | a tela em que os arquivos anteriores deixam o app | 1 |
| `smoke` | o app configurado pelo `settings` | 3 |

**Fraqueza que já existia, no `test`:** ele confere a primeira pasta de `instances/`, que nem sempre é a dele. Com a lista inteira, é a que o `console-grouped` deixou; na fatia 3, a do `server`. As duas têm o que ele procura, então a parte de disco do CA-T13-03 (o mod tirado sai da instância, o mundo fica) passa sem provar nada, com ou sem fatias. O conserto (achar a própria pasta pelo `packs.json`, como o `server` e o `scripts`) é do teste, não da CI, e vem em mudança separada. Que o `test` passa na fatia 3 é conclusão da leitura do código: quem confirma são as execuções da CI.

As fatias mudam de lugar quando entram arquivos. Ao mudar o número de fatias ou acrescentar muitos arquivos, confira a tabela.

## Alternativas consideradas

- **Fatias equilibradas pelo tempo:** quebrariam a ordem e exigiriam uma lista mantida à mão.
- **Compilar uma vez e passar o app para as outras máquinas:** todas esperariam a primeira; compilar leva menos de 2 minutos com o cache.
- **4 fatias:** a primeira continua a mais longa, e o tempo total passa a ser o dos testes do Rust.

## Consequências

- O E2E termina mais cedo, mas gasta mais minutos de máquina: a preparação e a compilação se repetem em cada fatia.
- Um push de branch passa de 7 para 8 jobs, e os pesados, de 4 para 5: entram duas fatias do E2E, e o job da interface, que no mesmo conjunto de mudanças deixou de preparar o Rust, sai da conta. A conta tem limite de 20 ao mesmo tempo: em dia de muitas branches, a fila cresce.
