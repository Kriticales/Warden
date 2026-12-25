# ADR-0191: as ferramentas do cargo vêm prontas, com SHA-256 fixado

- **Status:** aceita · **Data:** 2026-12-25 · **Origem:** técnica

## Contexto

O `cargo xtask setup` compilava do código-fonte cada ferramenta do cargo. Sem cache, isso levava 10 minutos no Linux e 23 no Windows, em cada job da CI. O `cargo-about` nem no cache ficava: só o job do check o instalava, e o cache era gravado por quem terminasse primeiro. Por isso ele era compilado em quase todo check (1,5 minuto no Linux, 3 no Windows).

## Decisão

- `cargo-nextest`, `cargo-deny`, `cargo-llvm-cov`, `tauri-cli` e `cargo-about` são baixados prontos da página de versões de cada projeto no GitHub. **Endereço, versão e SHA-256 ficam fixados** em `xtask/src/setup.rs`, um pacote por sistema, como já era com o gitleaks e o actionlint. As versões não mudaram.
- **SHA-256 diferente é erro.** O setup para e nada é instalado; nunca cai na compilação, para não esconder um arquivo trocado.
- **Compilar (`cargo install --locked`) só sem pacote para a máquina.** É o caso do `tauri-driver`, que não tem executável publicado, e de sistemas fora Windows e Linux x64.
- O `setup` instala o `cargo-about`; o `cargo xtask notices` só confere e usa a mesma instalação.
- A versão instalada é a que o executável informa, não a do `cargo install --list`, que não vê arquivo copiado.
- O executável novo é gravado ao lado e troca de nome no fim. Se o antigo estiver em uso no Windows, o setup avisa e o mantém.

## Alternativas consideradas

- **`taiki-e/install-action`:** só serve na CI, e é mais uma ação de terceiros; o PC continuaria compilando.
- **`cargo binstall`:** mais uma ferramenta para fixar e conferir, e a escolha do que baixar sairia do repositório.
- **Só pôr o `cargo-about` no cache:** resolve o caso do cache cheio, não o do cache perdido, que é o mais caro.

## Consequências

- A confiança passa do código-fonte no crates.io, compilado aqui, para o executável que o mesmo projeto publica. O SHA-256 garante que é sempre o arquivo conferido em 25/12/2026, não que ele saiu daquele código.
- `cargo-deny`, `tauri-cli` e `cargo-about` não travam as versões publicadas no GitHub (o nextest e o `cargo-llvm-cov` travam). Se um arquivo for trocado, o setup falha até alguém olhar. Um teste de rede semanal (`rede_instala_os_pacotes_prontos`) avisa antes no Linux.
- Trocar uma versão pede também os endereços e os SHA-256 novos. Um teste falha se o endereço não tiver a versão.
