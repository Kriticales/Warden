# ADR-0190: só a `main` grava o cache de compilação da CI

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** técnica (pedido do dono de uma CI mais rápida) · **Complementa:** a [ADR-0022](0022-testes-e-ci.md)

## Contexto

O GitHub guarda até 10 GB de cache por repositório e, ao passar disso, apaga primeiro o que ficou mais tempo sem uso. Uma branch lê os caches dela e os da `main`, nunca os de outra branch.

Cada branch que mudava o `Cargo.lock` ou um `Cargo.toml` gravava a sua cópia do cache de compilação (rust-cache), cerca de 2,8 GB. Em 24/12/2026, com muitas branches ao mesmo tempo, essas cópias expulsaram os caches da `main`. Sem eles, toda branch passou a gravar os seus, o que expulsava os seguintes.

| CI sem o Windows (mediana) | Execuções | Do primeiro job ao último |
|---|---|---|
| Com os caches | 25 | 16,0 min |
| Sem o rust-cache, com os outros caches | 12 | 17,9 min |
| Sem cache nenhum | 44 | 33,0 min |

A maior parte da perda é das ferramentas do `cargo install`, expulsas junto pelo volume do rust-cache.

O rust-cache também não regrava uma chave que já existe. A chave só muda com o Rust, os `Cargo.toml`, o `Cargo.lock`, o `.cargo/config.toml` e algumas variáveis do workflow (`CARGO*`, `RUST*` e as do compilador C). Quando o job dos testes do Rust passou a compilar também os testes da documentação, o cache da `main` continuou sem eles, e essa etapa levava 3,2 min em vez de 1,0.

## Decisão

- **Só a `main` grava o rust-cache** (`save-if` no `comum.yml` e no `smoke-game.yml`). As outras branches e os pull requests só leem o da `main`.
- **Os dois jobs só manuais do `testes-longos.yml` não gravam** (`save-cache: false`): desempenho em release e memória da JVM, no Windows. Eram 1,5 GB usados poucas vezes, e o GitHub apaga em 7 dias o cache que ninguém lê. O `smoke-game.yml` também é só manual, mas ainda grava quando disparado na `main`: é um cache só, lido pelas quatro máquinas da matriz, e o jogo real costuma ser repetido várias vezes seguidas.
- **Um ponto único renova todos os caches do `comum.yml`:** o número no `prefix-key`. Quem muda o que os jobs compilam sem mudar o `Cargo.lock`, um `Cargo.toml` ou o Rust sobe o número no mesmo pull request; se a mudança é de um job só, basta trocar o `cache-key` dele. O valor inicial, `v0-rust`, é o padrão da ação: os caches que a `main` já tinha continuam valendo, e nada recomeça do zero com esta decisão. *Nota:* no mesmo conjunto de mudanças o número subiu para `v1-rust`, porque o xtask deixou de passar ao cargo as variáveis do `cargo run`. Por isso, a primeira CI da `main` com as duas mudanças recomeça estes caches, uma vez.
- **O `cache-on-failure` fica desligado:** guardaria uma pasta pela metade numa chave que não é regravada.
- Os caches pequenos (pnpm, Go, packwiz, instalador e ferramentas) ficam como estavam: com os da `main` presentes, a chave bate e a branch não grava.

Nenhum teste, plataforma ou mínimo de cobertura muda. O cache só poupa compilação.

## Alternativas consideradas

- **Só apagar os caches das branches de tempos em tempos:** trata o efeito, depende de um programa ligado fora da CI e deixa cada execução gastar tempo gravando o que será apagado.
- **Pagar por mais espaço de cache:** custa todo mês e só adia o problema.
- **Chave que inclua os arquivos de workflow e do xtask:** renovaria sozinha, mas a cada mudança de comentário, e deixaria todas as branches sem cache até a `main` terminar.

## Consequências

- Uma branch que muda dependências usa o cache da `main` em parte e compila só a diferença, a cada push. Medido: 2,66 min contra 2,65 com o cache exato, na etapa de compilar a cobertura.
- Um job só grava quando passa. Se ele falha na `main` logo depois de a chave mudar, as branches compilam com o cache anterior, ou sem nenhum, até a `main` passar.
- Subir o número deixa as branches com o número novo sem rust-cache até a CI da `main` terminar. Os caches do número antigo ficam na `main`, ocupando espaço, enquanto alguma branch antiga os ler: apague-os quando nenhuma precisar mais.
- O completo de antes de publicar fica mais lento quando o cache ainda existiria: o desempenho no Windows levou 36,3 min sem cache e 22,8 com (22/12/2026), e a memória da JVM, 7,3 e 5,9.
- Um pull request de fora nunca gravou no espaço da `main`, e continua sem conseguir. Agora também não grava rust-cache no espaço dele, a menos que mude o próprio workflow.
- **A proteção só vale para as branches que já têm esta mudança**, porque cada push usa os workflows da própria branch. Enquanto houver branches antigas, a limpeza de caches do orquestrador continua ligada.
