# ADR-0072 — O portablemc lê os jars com o `zip` 9, só com `deflate`

- **Status:** aceita · **Data:** 2026-12-21 · **Origem:** decisão técnica (tarefa FIX-DEPS, Warden 1.1.1) · **Complementa:** [ADR-0057](0057-motor-do-launcher-portablemc.md) e [ADR-0062](0062-emenda-do-portablemc-java-sem-janela.md)

## Contexto

O `portablemc` 5.0.5 pede o `zip` 6 com as funções padrão. O `deny.toml` tinha exceção para três avisos desse `zip` (RUSTSEC-2026-0367, 0368 e 0369), e o Noturno de 21/12/2026 apontou mais quatro nele e quatro no `zstd` 0.13.3, que só entrava por ele.

O motor abre zips em três lugares: o instalador do Forge e do NeoForge e o manifesto dos jars dos "processors" (`src/forge/mod.rs`: `try_install`, `extract_installer_file` e `find_jar_main_class`, com `by_name`) e as bibliotecas nativas (`src/base/mod.rs`: `finalize_libraries`, com `by_index` e `enclosed_name`). Aviso por aviso, no Warden 1.1.0, **por leitura do código** do motor, do `zip` 6.0.0 e do texto de cada aviso (nenhum ataque foi tentado contra o motor):

| Aviso | Onde está a falha | Alcançável? |
|---|---|---|
| RUSTSEC-2026-0367, 0368, 0369 e 0429 (`zip`) | `ZipArchive::extract` e `ZipStreamReader::extract` (links simbólicos e permissões) | Não: o motor nunca chama `extract`. |
| RUSTSEC-2026-0545 (`zip`) | Leitura de entradas AES com senha (`by_name_decrypt`) | Não: o motor nunca passa senha. |
| RUSTSEC-2026-0547 (`zip`) | Função `legacy-zip` | Não: ela não é padrão e ninguém a liga (`cargo tree -e features`). |
| RUSTSEC-2026-0548 (`zip`) | `ZipStreamReader` | Não: o motor só usa `ZipArchive`. |
| RUSTSEC-2026-0391 (`zstd`) | `with_context`, contexto reaproveitado | Não: o `zip` 6 lê com `Decoder::with_buffer`. |
| RUSTSEC-2026-0398 (`zstd-safe`) | Função `seekable` | Não: desligada. |
| RUSTSEC-2026-0403 (`zstd-safe`) | `zstd::stream::write::Decoder` | Não: o `zip` 6 usa o `Decoder` de leitura, que o aviso exclui. |
| RUSTSEC-2026-0410 (`zstd-sys`) | Só em `wasm32` | Não: o Warden não compila para `wasm32`. |

## Decisão

- O patch `third_party/portablemc/patches/0002-zip-9-so-com-deflate.patch` leva o motor ao `zip` 9.0.5, a mesma versão das crates do Warden, sem as funções padrão e só com `deflate-flate2-zlib-rs`.
- As três exceções do `zip` saem do `deny.toml`, e a lista de exceções fica vazia. A licença `bzip2-1.0.6`, que só o `zip` 6 trazia, sai da lista de permitidas.
- Na extração das nativas, uma entrada que o `zip` não sabe ler (compressão desconhecida, senha) vira erro da instalação. Antes, um `unwrap()` derrubava a thread do motor, e com menos métodos de compressão ligados esse caso ficaria mais fácil de acontecer.

## Alternativas consideradas

- **Exceções no `deny.toml`:** seriam justas, porque pela leitura nenhum aviso é alcançável, mas somariam onze, cada uma a reconferir a cada mudança do motor. O patch muda três linhas de código e uma dependência.
- **`zip` 9 com as funções padrão:** manteria `zstd`, `bzip2`, `lzma` e AES no app sem uso. Um jar só tem entradas `stored` ou `deflate`: o `java.util.zip` do Java não lê outro método, então um jar assim já não rodaria no jogo (comportamento conhecido do Java, não testado aqui).

## O que foi executado

Em 21/12/2026, no Windows:

- **Instalação real, com rede,** das 11 combinações de Forge e NeoForge da matriz (`tests/rede_matriz.rs`), uma vez com o `zip` 9.0.5 e o patch e outra com o código da 1.1.0 (`zip` 6.0.0), em pastas separadas. Os planos de abertura saíram iguais, e os 825 arquivos de `libraries`, `natives` e `versions` também. A exceção é um jar que o instalador do Forge 1.16.5 gera na hora: as entradas são as mesmas e só mudam as datas internas. O jogo não foi aberto.
- **`tests/nativas_do_motor.rs`:** passa com o patch. Com o código da 1.1.0, o jar de compressão desconhecida termina em pânico no `unwrap()` de `by_index`.
- **Testes do próprio portablemc** com o patch: 17 passam; o de rede (`tests/mojang.rs`) não foi rodado.

O Linux não foi testado.

## Consequências

- O app deixa de levar o `zip` 6, `zstd`, `bzip2`, `lzma-rust2`, `ppmd-rust`, `deflate64`, `zopfli` e o AES antigo.
- `crates/warden-launcher/tests/nativas_do_motor.rs` cobre a extração sem rede. Os instaladores do Forge e do NeoForge só são exercitados pela matriz de rede (`tests/rede_matriz.rs`).
- Quando o autor do portablemc passar para o `zip` 9, o patch 0002 sai na atualização (`third_party/portablemc/WARDEN.md`).
