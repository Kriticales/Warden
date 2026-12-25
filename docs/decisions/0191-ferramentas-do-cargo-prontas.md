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
- Para dizer a versão, o executável baixado recebe só `PATH`, `HOME` e `SystemRoot`: o teste de rede roda com as chaves da CurseForge e da IA no ambiente, e elas não podem chegar a ele.
- O executável novo é gravado ao lado e troca de nome no fim. Se o antigo estiver em uso no Windows, o setup avisa e o mantém.

## Exceção: quem ainda recebe as chaves

Duas das ferramentas baixadas prontas ainda rodam com as chaves do `.env` no ambiente, porque são elas que as repassam ao que executam:

- **`cargo-nextest`**, na 2ª etapa do `cargo xtask test-network`, no PC e no job "Linux · testes de rede" do `testes-longos.yml`. Os testes de rede precisam das chaves. A 1ª etapa, que compila, roda sem elas.
- **`cargo-tauri`**, no `cargo xtask dev`, só no PC. O app em desenvolvimento usa a chave do ambiente quando o cofre de teste não tem nenhuma.

Isso já acontecia antes desta mudança. **O que mudou foi a origem do programa que as recebe:** antes, compilado aqui do código publicado no crates.io. Agora, o executável pronto que o projeto publica no GitHub. Se esse executável já saiu do projeto com código malicioso, ele pode ler as chaves.

A proteção é a versão e o SHA-256 fixados no xtask. O arquivo baixado é conferido antes de ser instalado e executado pela primeira vez. Depois disso, o setup só confere a versão do que já está instalado (ou veio do cache da CI), não o SHA-256 de novo.

Nos outros comandos e jobs, o xtask não põe as chaves no ambiente das ferramentas. Mas elas herdam o do terminal: quem exportar as chaves ali as entrega também ao `cargo-deny`, ao `cargo-llvm-cov` e ao `cargo-about`. Por isso, as chaves ficam só no `.env`.

Fora das ferramentas do cargo, o Java e o packwiz-installer baixados para os testes de rede também herdam as chaves, sem precisar delas. Já era assim e esta decisão não muda isso.

## Alternativas consideradas

- **`taiki-e/install-action`:** só serve na CI, e é mais uma ação de terceiros; o PC continuaria compilando.
- **`cargo binstall`:** mais uma ferramenta para fixar e conferir, e a escolha do que baixar sairia do repositório.
- **Só pôr o `cargo-about` no cache:** resolve o caso do cache cheio, não o do cache perdido, que é o mais caro.

## Consequências

- A confiança passa do código-fonte no crates.io, compilado aqui, para o executável que o mesmo projeto publica. O SHA-256 garante que é sempre o arquivo conferido em 25/12/2026, não que ele saiu daquele código.
- `cargo-deny`, `tauri-cli` e `cargo-about` não travam as versões publicadas no GitHub (o nextest e o `cargo-llvm-cov` travam). Se um arquivo for trocado ou sumir, o setup sem cache falha até alguém olhar. O teste de rede `rede_instala_os_pacotes_prontos` baixa e confere os do Linux toda semana e avisa antes. **Os do Windows não têm conferência semanal:** um problema neles só aparece num setup do Windows sem cache.
- **Um pacote do Linux trocado ou fora do ar trava a publicação de versão.** O mesmo teste roda no completo (`workflow_dispatch` do `testes-longos.yml`), que a Release exige verde ([ADR-0075](0075-testes-longos-por-necessidade.md)). É de propósito, como todo SHA-256 diferente. O que fazer:
  1. Se foi queda da rede ou do GitHub, repetir o completo.
  2. Se o arquivo sumiu ou mudou, ver na página do projeto o que houve. Não trocar só o SHA-256 para o teste passar: o mesmo endereço com outro conteúdo pode ser um ataque.
  3. Escolher uma versão publicada em que se confie, trocar versão, endereços e SHA-256 dos dois sistemas em `xtask/src/setup.rs` (e a versão em `THIRD_PARTY.md`), juntar na `main` e rodar o completo no commit novo.
- Trocar uma versão pede também os endereços e os SHA-256 novos. Um teste falha se o endereço não tiver a versão.
