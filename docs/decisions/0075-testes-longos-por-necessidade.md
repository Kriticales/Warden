# ADR-0075: os testes longos rodam por necessidade, não toda noite

- **Status:** aceita · **Data:** 2026-12-22 · **Origem:** pedido do dono (tarefa FIX-NOTURNO, parte 6) · **Muda:** a D9 da [SPEC §10](../SPEC.md#10-decisões-do-dono) e, na [ADR-0022](0022-testes-e-ci.md), só **quando** rodam os testes de rede e os do Windows

## Contexto

O workflow "Noturno" rodava tudo toda noite, com ou sem código novo. Médias de 14 noites na `main`:

| Job | Minutos |
|---|---|
| Windows: check, cofre real e instalador | 34 |
| Windows: desempenho em release | 30 |
| Windows: E2E | 22 |
| Windows: conformidade | 10 |
| Linux: testes de rede | 8 |
| Windows: memória da JVM | 5 |
| **Total por noite** | **109** |

Foram 56 noites seguidas no mesmo commit. O primeiro job repetia o `windows.yml`, que a CI já roda em todo push na `main`. O resultado também não ajudava: com alguma coisa vermelha toda noite, uma falha nova passava despercebida.

## Decisão

O "Noturno" (`nightly.yml`) vira **"Testes longos"** (`testes-longos.yml`), com três tipos de execução:

1. **Toda semana, sempre** (segunda-feira, no Linux): só o que muda sem o nosso código mudar. Testes de rede e `cargo deny check` (avisos de segurança novos).
2. **Toda noite, só com código novo na `main`:** E2E e conformidade no Windows. Um job leve no Linux vê se o commit atual já foi testado e, se foi, pula os dois.
3. **À mão, antes de publicar uma versão:** o completo. E2E, conformidade, desempenho em release, memória da JVM e rede.

O check, o cofre e o instalador do Windows saem daqui e continuam na CI da `main` e no `release.yml`.

**"Já testado"** (`cargo xtask testes-longos codigo-novo`): o commit tem uma execução em que o passo dos testes terminou, **passando ou falhando**. Cancelada ou quebrada na preparação da máquina não conta. Depois de 3 execuções assim no mesmo commit, o agendamento desiste dele e diz isso no resumo; sem esse limite, um problema permanente na preparação repetiria toda noite.

**A falha não some nas noites puladas.** Enquanto o último resultado do commit for falha, cada noite pulada mostra o aviso "Teste longo com falha" na página da execução, com o endereço da falha. O teste não roda de novo sozinho: tira o aviso um resultado verde no mesmo commit (completo disparado à mão ou a execução repetida) ou código novo.

**A versão final exige o completo verde** (`cargo xtask testes-longos conferir-completo`, no `release.yml`): vale o completo mais novo disparado no `main` naquele commit, sem contar os cancelados. Se não estiver verde, a Release para e diz qual teste falta, o endereço dele e como disparar. O Gemini "sem conclusão" ([ADR-0074](0074-espera-total-do-modelo-forte.md)) não bloqueia, mas aparece no resumo da Release. A pré-versão de fim de marco não muda: continua pedindo só a CI verde.

### Quando cada teste roda

| Teste | Antes | Agora |
|---|---|---|
| Check completo no Linux, cobertura e E2E no Linux | todo push | igual |
| Check no Windows, cofre real e instalador | push na `main`, sob pedido, versão e toda noite | push na `main`, sob pedido e versão |
| E2E no Windows, sem `e2e/perf/` | toda noite | noites com código novo e completo |
| `e2e/perf/` no Windows, build de debug | toda noite | não roda mais |
| `e2e/perf/` no Windows, build de release | toda noite | completo |
| `e2e/perf/` no Linux, build de debug | todo push | igual |
| Benchmarks do pack grande no Windows | toda noite | completo |
| Conformidade no Windows | toda noite | noites com código novo e completo |
| Memória da JVM contra o `jstat` (Java 8, 17, 21 e 25) | toda noite | completo |
| Testes de rede (`rede_*`) | toda noite | toda semana e completo |
| `cargo deny` | todo push (dentro do check) e toda noite | todo push e toda semana |
| Kits; jogo real | toda semana; à mão | igual |

**O E2E de desempenho roda uma vez só.** Os dois jobs rodavam os mesmos dois arquivos, com as mesmas conferências de tela. Mudavam o build e o limite: em release, a meta exata da SPEC §8; em debug, a meta com 50% de folga. O de release mede o app como a pessoa usa. O de debug só acrescentava um aviso mais cedo, com folga e tempos que variam muito nessa máquina; as conferências de tela dele continuam no mesmo teste do Linux, a cada push. O que deixa de existir é a medida de debug no Windows.

### Minutos por semana

Contas com as médias acima; os jobs novos são estimativa (o primeiro uso real confirma).

| Semana | Antes | Agora |
|---|---|---|
| Sem código novo | 763 (7 × 109) | cerca de 25: 7 conferências de 1 a 2 min e a semanal de cerca de 15 |
| Código novo em 3 dias | 763 | cerca de 120 (mais 3 × 32) |
| Código novo todo dia | 763 | cerca de 250 (mais 7 × 32) |
| Cada versão publicada | nada a mais | mais cerca de 77 do completo |

### Chaves fora da compilação e do cache

O job de rede é o único que recebe chaves. O `cargo xtask test-network` passou a compilar sem elas e a rodar os testes, sem compilar, só depois. Além disso, um job com `env-file` não usa mais o cache da pasta `target`: nas execuções medidas, compilar com o cache levou de 2 a 3,5 min e, sem ele, de 4 a 6,5 min. São cerca de 2 minutos a mais por semana para a pasta que viu chaves nunca ser guardada.

## O que se perde

- **Novidade na máquina do GitHub sem código nosso** (WebView2 novo, programa que some da imagem, como o `unzip` sumiu): antes aparecia na noite seguinte; agora, no próximo código novo ou no completo.
- **Mudança numa API de fora:** até 7 dias para aparecer, em vez de 1.
- **Piora de desempenho ou da leitura da memória da JVM:** só no completo, com vários commits para investigar. Quem mexer nisso pode disparar o completo na própria branch.
- **Teste que falha às vezes:** um commit é testado uma vez, então a falha rara demora mais a aparecer, e um E2E vermelho por acaso só roda de novo com código novo ou à mão.
- **Dias com vários commits:** só o último é testado à noite, como já era.

## Alternativas consideradas

- **Um arquivo por tipo de execução:** repetiria a definição do E2E, da conformidade e da rede em dois lugares.
- **Rodar os testes longos em todo push na `main`:** pega antes, mas gasta mais nos dias de muitas junções.
- **Pular pelo resultado da execução inteira:** uma execução "verde" com tudo pulado contaria como testada.
- **Conferir no `release.yml` só se a execução passou:** a sequência do Gemini e um job pulado mudam esse resultado; por isso a conferência é job por job.

## Consequências

- Os nomes dos jobs passam a ter função. Um teste do `xtask` confere que os do código existem no YAML.
- **O completo precisa ficar verde para sair uma versão.** Nas 30 últimas noites, o job de desempenho passou em 3: o CA-T06-05 (ritmo da rolagem de 500 itens) reprovava na máquina do GitHub, sem placa de vídeo, no mesmo código que passou nas outras 3. A 1.1.1 corrigiu a causa (FIX-ROLAGEM) e passou a medir 3 rolagens; causa e números estão no [DESEMPENHO.md](../DESEMPENHO.md#ca-t06-05-rolar-a-lista-de-500-itens). Se voltar a reprovar no completo, é para investigar: a Release para de propósito.
- O agendamento só vale depois que o arquivo novo chegar à `main`, e a contagem começa do zero: o histórico do "Noturno" não é lido.
