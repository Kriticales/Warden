# ADR-0076: a VPS do dono compila e confere; os testes ficam no GitHub

- **Status:** aceita · **Data:** 2026-12-22 · **Origem:** decisão do dono · **Muda:** na [ADR-0022](0022-testes-e-ci.md), só **onde** roda o check do Linux e como ele se divide

> **Situação em 22/12/2026, à noite:** o dono abriu o repositório de novo, para usar as máquinas de 4 núcleos do GitHub sem gastar a cota. O runner foi desconectado da VPS **antes** disso e a variável `RUNNER_LINUX` foi apagada, então o check também roda no GitHub. A divisão dos jobs continua valendo. Se o repositório voltar a ser privado: registre o runner outra vez (`~/actions-runner`, `config.sh` com o rótulo `warden-vps`, `svc.sh install`) e crie a variável.

## Contexto

O repositório voltou a ser privado em 22/12/2026. Num repositório privado, os minutos das máquinas do GitHub são contados, elas têm 2 núcleos em vez de 4 e o disco de 14 GB não coube a cobertura do Rust ("No space left on device"). O dono tem uma VPS (Ubuntu 24.04, 6 núcleos, 12 GB de memória, 162 GB livres) e instalou nela o programa do GitHub que recebe os trabalhos (o *runner*).

Tempos do mesmo código:

| | GitHub, repositório público (4 núcleos) | VPS (6 núcleos) |
|---|---|---|
| Testes do Rust, com a compilação | cerca de 8,5 min | cerca de 9 min |
| Testes da interface | 3 min 40 s, 1.287 de 1.287 | 17 min, 25 falhas por espera estourada |

Os 6 núcleos da VPS são lentos (uma conta em um núcleo só leva cerca do dobro do tempo do PC do dono) e o disco varia muito: a mesma gravação foi de 82 a 473 MB/s em minutos. Compilar aguenta isso; teste com tempo de espera, não. Com esses números, o dono decidiu: testes no GitHub, "compilação e afins" na VPS.

## Decisão

- **Na VPS:** `Linux · check`, que passa a ser `cargo xtask check --skip-tests`: formatação, clippy, `cargo deny`, bindings, documentos, avisos de terceiros, lint e typecheck. A compilação que os agentes fazem durante o trabalho também vai para lá.
- **No GitHub, todos os testes:** `Linux · testes do Rust` e `Linux · testes da interface`, já com a cobertura; o E2E; os testes longos. Também ficam lá o job com chaves, a publicação e tudo do Windows.
- `cargo xtask check` ganha `--skip-tests` e `cargo xtask coverage` ganha `--only rust|frontend`. **Nenhum teste deixa de rodar:** os do Rust e os da interface, que rodavam no check e de novo na cobertura, passam a rodar uma vez por push. Os do xtask e os da documentação, que a cobertura não inclui, rodam no mesmo job dos testes do Rust. Sem essas opções, os dois comandos fazem o mesmo de antes; é assim que rodam no PC e na CI do Windows.
- **Disco no GitHub:** o job dos testes do Rust apaga antes o Android, o .NET e o Haskell da imagem, que o Warden não usa.
  - *Nota de 25/12/2026:* isso agora só acontece com o repositório privado, que é onde o disco não coube. No público, a máquina tem 145 GB e sobravam cerca de 100 GB depois da limpeza, que levava 1,4 min por execução (mediana de 115). O job mostra sempre o espaço livre antes de compilar. Com o repositório privado de novo, a limpeza volta sozinha no push seguinte; repetir uma execução antiga não basta, porque ela guarda a visibilidade da época.
- **Escolha da máquina:** a variável de repositório `RUNNER_LINUX` (`warden-vps`). Apagar a variável devolve o check ao GitHub, sem commit: é o que fazer se a VPS sair do ar.
- **Só com o repositório privado.** Num repositório público, qualquer pessoa poderia rodar código na VPS por um pull request. O `ci.yml` confere isso sozinho e volta para o GitHub se o repositório deixar de ser privado. Mesmo assim, antes de torná-lo público, tire o runner.
- **O disco é o cache.** Na VPS, a pasta `target`, o sidecar do packwiz e o `node_modules` ficam de uma execução para a outra; o resto é apagado antes de cada uma, e a `target` recomeça do zero ao passar de 60 GB. Nenhum passo de cache do GitHub roda lá.

## Alternativas consideradas

- **Testes do Rust também na VPS:** o tempo empata e gastaria menos minutos, mas o dono preferiu todos os testes no mesmo lugar.
- **Tudo do Linux na VPS, com esperas maiores nos testes da interface:** muitos testes têm a sua própria espera, e aumentar todas esconderia uma lentidão de verdade.
- **Compilar os testes na VPS e só rodá-los no GitHub:** passar gigabytes de uma máquina para a outra custaria mais que compilar.

## Consequências

- Os testes gastam os minutos do GitHub. Se a cota apertar, os do Rust são os primeiros candidatos a ir para a VPS.
- O runner usa a conta `thomas`, que tem `sudo` sem senha: quem consegue gravar no repositório consegue rodar o que quiser na VPS. Por isso o job com chaves não vai para lá.
- Quem usar a VPS à mão disputa a máquina com o runner. Confira antes se há job rodando.
