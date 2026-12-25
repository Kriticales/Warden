# portablemc (cópia emendada do Warden)

O motor do launcher do Warden é o crate [`portablemc`](https://github.com/theorzr/portablemc) 5.0.5 (licença Apache-2.0, em [`LICENSE`](LICENSE)), escolhido no spike S1 ([ADR-0057](../../docs/decisions/0057-motor-do-launcher-portablemc.md)). Esta pasta é uma cópia do crate publicado no crates.io, com patches pequenos e versionados do Warden, no mesmo modelo da cópia do packwiz ([ADR-0049](../../docs/decisions/0049-copia-fixa-do-packwiz-e-patches.md); [`third_party/packwiz/README.md`](../packwiz/README.md)). O `Cargo.toml` da raiz do repositório troca o crate do crates.io por esta pasta (`[patch.crates-io]`), e a pasta fica fora do workspace (`exclude`), sem os lints e testes do Warden. Decisão: [ADR-0062](../../docs/decisions/0062-emenda-do-portablemc-java-sem-janela.md).

| Arquivo | O que é |
|---|---|
| `Cargo.toml`, `Cargo.toml.orig`, `README.md`, `src/`, `tests/`, `.cargo_vcs_info.json` | O crate como saiu do crates.io, com os patches já aplicados. O `Cargo.lock` do pacote foi deixado de fora (o do Warden vale). |
| [`patches/`](patches/) | Os patches do Warden, em ordem de nome, no formato do `git apply` (caminhos relativos a esta pasta). |
| [`ORIGINAL.sha256`](ORIGINAL.sha256) | SHA-256 de cada arquivo do crate original, antes dos patches. |
| [`LICENSE`](LICENSE) | Licença Apache-2.0 do portablemc, do repositório de origem no commit do pacote (o `.crate` publicado não traz o arquivo). |

## Versão de origem

- Crate `portablemc` 5.0.5 do crates.io, checksum do `.crate` `bd8558231180f57fefd5c1bc13561df68bae7d67080f43b52b2fa6f57f4fcd0f` (o que estava no `Cargo.lock` antes da cópia).
- Commit de origem no repositório `theorzr/portablemc`: `99fdead1eb974cdf29a5d16fb2c1554a8c159a9e` (pasta `portablemc/`, segundo o `.cargo_vcs_info.json`).

O teste `portablemc::tests::copia_e_o_crate_original_mais_os_patches` do xtask (roda no `cargo xtask check`) desfaz os patches numa pasta temporária e exige que cada arquivo volte ao SHA-256 de `ORIGINAL.sha256`, sem arquivo a mais ou a menos. Mudar qualquer coisa no crate sem um patch faz o teste falhar.

## Patches

### `0001-java-sem-janela-no-windows.patch`

O Warden é um app de janela, sem console. No Windows, todo programa de console aberto por ele sem a opção `CREATE_NO_WINDOW` ganha um console novo, com janela. O portablemc roda o `java.exe` que o Warden entrega (`JvmPolicy::Static`) em dois lugares sem essa opção: o `java -version` de `find_jvm_versions` (`src/base/mod.rs`), a cada instalação, ou seja, a cada teste do pack; e cada "processor" do instalador do Forge e do NeoForge (`try_install`, `src/forge/mod.rs`), na primeira instalação. Cada um piscava uma janela preta de terminal.

O patch só acrescenta `CREATE_NO_WINDOW` (`0x08000000`) a esses dois comandos, no Windows. O `Game::command` (`src/base/mod.rs`) não muda: ele só monta o comando do jogo, que o Warden não usa (o Warden monta e abre o processo do jogo em `warden_launcher::process`, já com a opção).

O teste `crates/warden-launcher/tests/java_sem_janela.rs` roda a instalação de uma versão mínima, sem rede, a partir de um processo sem console (como o Warden), com um Java falso (`crates/warden-launcher/src/bin/java_fake.rs`) que grava o `GetConsoleWindow()` dele. No Windows exige `0` (sem janela); sem o patch, o Java falso ganha um console com janela. Os processors do Forge não têm teste automático (exigem o instalador real do Forge e a rede); a mudança neles é a mesma linha.

Correção a propor ao autor do portablemc (o Warden não abriu a issue): usar `CREATE_NO_WINDOW` nesses comandos no Windows.

### `0002-zip-9-so-com-deflate.patch`

O portablemc 5.0.5 pede o `zip` 6 com as funções padrão, que têm avisos de segurança corrigidos só no `zip` 9 e trazem o `zstd` 0.13.3, com outros avisos. O patch pede o `zip` 9.0.5 só com `deflate` (o único método de compressão que o Java abre num jar), a mesma versão das crates do Warden, e acerta os dois pontos do código que mudam: `ZipFile::name()` passou a devolver `Result`, e o `unwrap()` de `by_index` na extração das nativas virou erro da instalação. Motivo de cada aviso: [ADR-0072](../../docs/decisions/0072-portablemc-com-zip-9.md). O `Cargo.toml.orig` fica como veio (o Cargo não o lê; a versão do `zip` nele é a do workspace do autor).

O teste `crates/warden-launcher/tests/nativas_do_motor.rs` cobre a extração das nativas e o jar com compressão desconhecida (sem o patch, pânico), sem rede. A leitura dos instaladores do Forge e do NeoForge é conferida pela matriz de rede, `crates/warden-launcher/tests/rede_matriz.rs`.

### `0003-download-com-nome-provisorio.patch`

O portablemc grava cada download direto no nome final. Fechar o Warden no meio da instalação deixava um arquivo pela metade com nome de pronto, e uma biblioteca sem tamanho nem SHA-1 (as do Fabric e do Forge antigo, que só têm `url`) é aceita só por existir: ela nunca mais era baixada, e o jogo caía ao abrir. O patch muda `download_entry` (`src/download.rs`): grava em `<arquivo>.part`, confere, e só então renomeia. Detalhes e motivo de cada escolha: [ADR-0140](../../docs/decisions/0140-download-do-motor-com-nome-provisorio.md).

O teste `crates/warden-launcher/tests/download_do_motor.rs` mata a instalação no meio do download, com um servidor local, e exige que a seguinte termine com a biblioteca inteira. Sem o patch, ela fica pela metade.

Correção a propor ao autor do portablemc (o Warden não abriu a issue): a mesma do patch.

### `0004-rede-com-tempo-limite.patch`

O cliente HTTP do portablemc não tem limite de tempo: um servidor que para de mandar dados sem fechar a conexão prendia a instalação para sempre, e com ela todas as seguintes. O patch dá 10 s para conectar e 30 s sem receber dados (`src/http.rs`), e faz o lote de downloads desistir do resto quando 40 arquivos seguidos esgotam o tempo (`src/download.rs`). `portablemc::shorten_read_timeout` encurta o limite só nos testes automáticos. Motivos: [ADR-0110](../../docs/decisions/0110-instalacao-do-motor-com-prazo.md).

O teste `crates/warden-launcher/tests/download_do_motor.rs` usa um servidor local que se cala. Sem o patch, o motor não volta.

### `0005-processor-do-forge-com-prazo.patch`

Cada processor do instalador do Forge e do NeoForge rodava sem prazo: um travado prendia a instalação e todas as seguintes. O patch dá 10 minutos a cada um; depois disso, encerra o processo e devolve `InstallerProcessorStuck` ([ADR-0110](../../docs/decisions/0110-instalacao-do-motor-com-prazo.md)). O texto desse erro não pode parecer erro de rede ("timed out"), porque o adaptador reconhece a falta de internet pelo texto. O patch também tira do processor as variáveis `_JAVA_OPTIONS`, `JAVA_TOOL_OPTIONS` e `JDK_JAVA_OPTIONS` do sistema.

O teste `crates/warden-launcher/tests/processor_do_motor.rs` roda a função do patch (`portablemc::process::output_with_limit`) com o Java falso. O processor dentro do instalador não tem teste automático, como no patch 0001.

### `0006-json-da-versao-inteiro.patch`

O JSON da versão do loader era gravado direto no nome final, e a falha da última escrita (disco cheio) era ignorada. Um cortado impedia aquele loader de abrir, porque o motor só pede de novo o que falta. O patch grava em `<arquivo>.part`, com `sync_all`, e só depois renomeia, com a mesma função do patch 0003 ([ADR-0110](../../docs/decisions/0110-instalacao-do-motor-com-prazo.md)).

O teste `crates/warden-launcher/tests/ficha_do_motor.rs` enche o disco (`/dev/full`, no Linux). Sem o patch, a falha é dada como sucesso.

Correção a propor ao autor do portablemc (o Warden não abriu as issues): as mesmas dos patches 0004 a 0006.

## Como atualizar o portablemc

Uma versão nova do portablemc passa pela matriz L-05 (ADR-0057). Para trocar a cópia: baixar o crate novo (`cargo fetch` com a versão nova no `Cargo.toml`, sem o `[patch]`), copiar os arquivos acima para esta pasta, regravar `ORIGINAL.sha256` a partir do crate baixado (`sha256sum` dos arquivos, caminhos relativos), aplicar cada patch com `git apply` (refazendo o que não aplicar) e atualizar esta página e o `THIRD_PARTY.md`. Se o autor corrigir o problema de um patch, o patch sai.
