# Código e dependências de terceiros

Registro das dependências diretas do Warden e de todo trecho copiado ou portado, com a licença (QUALITY §10). O Warden é privado e nunca distribuído ([ADR-0004](docs/decisions/0004-uso-privado-e-licencas.md)); mesmo assim, tudo fica registrado aqui.

Uma seção por origem (registro acréscimo-apenas, ROADMAP §1). As versões exatas ficam no `Cargo.lock` e no `pnpm-lock.yaml`; as listadas abaixo são as fixadas quando a dependência entrou. As dependências transitivas do Rust são conferidas pelo `cargo deny check` (licenças permitidas em [`deny.toml`](deny.toml)); os avisos completos de terceiros exibidos no app vêm da A-02.

## Crates Rust (crates.io)

| Crate | Versão | Licença | Usada em | Para quê |
|---|---|---|---|---|
| `tauri` | 2.12.1 | Apache-2.0 OR MIT | `warden-app` | App desktop (ADR-0002). |
| `tauri-build` | 2.7.1 | Apache-2.0 OR MIT | `warden-app` (build) | Contexto e recursos do app no build. |
| `specta` | =2.0.0-rc.25 | MIT | `warden-app` | Tipos Rust → TypeScript (ADR-0018). Versão RC, fixada com `=`. |
| `specta-typescript` | =0.0.12 | MIT | `warden-app` | Exportação do `bindings.ts`. |
| `tauri-specta` | =2.0.0-rc.25 | MIT | `warden-app` | Comandos tipados e geração do `bindings.ts` (ADR-0018). Versão RC, fixada com `=`. |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | `warden-app`, `xtask` | Serialização. |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | `warden-app`, `xtask` | JSON (`settings.json`, relatório do `llvm-cov`, testes do contrato). |
| `thiserror` | 2.0.21 | MIT OR Apache-2.0 | `warden-app` | Erros tipados (ADR-0024). |
| `anyhow` | 1.0.104 | MIT OR Apache-2.0 | `xtask` | Erros da ferramenta de desenvolvimento (QUALITY §2.1: só no xtask e em testes). |
| `cargo_metadata` | 0.23.1 | MIT | `xtask` | Grafo de dependências (`check-deps`), pasta `target`, crates do workspace. |
| `clap` | 4.6.7 | MIT OR Apache-2.0 | `xtask` | Argumentos de `cargo xtask`. |
| `pulldown-cmark` | 0.13.6 | MIT | `xtask` | Leitura de Markdown no `check-docs`. |
| `tempfile` | 3.27.0 | MIT OR Apache-2.0 | `xtask` | Pastas temporárias (`bindings --check` e testes). |
| `toml` | 1.1.6 | MIT OR Apache-2.0 | `xtask` | Leitura de `xtask/coverage.toml`. |
| `which` | 8.0.6 | MIT | `xtask` | Localizar `pnpm.cmd`/`node` no `PATH` do Windows. |
| `base64` | 0.23.1 | MIT OR Apache-2.0 | `xtask` | Decodificar a chave embutida do packwiz para provar que ela não está no sidecar (F0-03). |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 | `xtask`, `warden-packwiz` | SHA-256 dos patches e dos executáveis no registro do `build-packwiz` (F0-03). Mesma versão que o Tauri já usa. Na `warden-packwiz` (P1-01): hashes `sha256` (índice, links) e `sha512` (Modrinth). |
| `proptest` | 1.11.0 | MIT OR Apache-2.0 | `xtask`, `warden-core`, `warden-secrets`, `warden-packwiz`, `warden-configs`, `warden-jarmeta` (testes) | Testes de propriedade dos leitores de cabeçalho PE/ELF, do commit e da versão do Go (F0-03), do `resolve_inside` e do leitor de `.env` (F0-05), de ida e volta e entradas aleatórias do formato packwiz (P1-01) e dos parsers de config (C-01). |
| `ulid` | 3.0.0 | MIT | `warden-core` | `PackId` e `OperationId` ordenáveis (ARCHITECTURE §13). |
| `tokio-util` | 0.7.19 | MIT | `warden-core` | `CancellationToken` (ARCHITECTURE §15). |
| `junction` | 2.1.0 | MIT | `warden-core` (testes, Windows) | Criar junções do NTFS nos testes do `resolve_inside`, sem `cmd /c mklink`. |
| `secrecy` | 0.10.3 | MIT OR Apache-2.0 | `warden-secrets` | `SecretString`: o `Debug` não mostra o valor (QUALITY §9). |
| `keyring-core` | 1.0.0 | MIT OR Apache-2.0 | `warden-secrets` | Cofre do sistema (ADR-0025); sucessor mantido do `keyring` 3. |
| `windows-native-keyring-store` | 1.1.0 | MIT OR Apache-2.0 | `warden-secrets` (Windows) | Gerenciador de Credenciais do Windows para o `keyring-core`. |
| `zbus-secret-service-keyring-store` | 1.0.1 | MIT OR Apache-2.0 | `warden-secrets` (Linux) | Secret Service do Linux para o `keyring-core` (só compila na CI). |
| `tracing` | 0.1.44 | MIT | `warden-secrets`, `warden-app` | Registros com contexto (ARCHITECTURE §16). |
| `tracing-subscriber` | 0.3.23 | MIT | `warden-app` | Filtro recarregável, formato do arquivo e ponte da fachada `log` (`tracing-log`). |
| `tracing-appender` | 0.2.5 | MIT | `warden-app` | Arquivo diário com 14 dias de retenção, gravado fora da thread do app. |
| `tokio` | 1.53.2 | MIT | `warden-app` | Travas por pack (`RwLock` justo), cancelamento e testes de concorrência (ARCHITECTURE §15). |
| `trash` | 5.2.9 | MIT | `warden-project` | Mover a pasta do pack para a Lixeira do sistema (P1-07). |
| `async-trait` | 0.1.92 | MIT OR Apache-2.0 | `warden-app` | Trait `SecretTester` (testar chaves) como objeto dinâmico. |
| `tauri-plugin-single-instance` | 2.5.2 | Apache-2.0 OR MIT | `warden-app` | Instância única do app (ADR-0019). |
| `tauri-plugin-log` | 2.10.0 | Apache-2.0 OR MIT | `warden-app` | Registros do frontend no mesmo arquivo (ARCHITECTURE §16). |
| `tauri-plugin-opener` | 2.7.0 | Apache-2.0 OR MIT | `warden-app` | Abrir links `https:` no navegador (ARCHITECTURE §20). |
| `tauri-plugin-dialog` | 2.8.1 | Apache-2.0 OR MIT | `warden-app` | Aviso de erro interno no pânico; diálogos nativos acionados pelo Rust (ARCHITECTURE §4.1). |
| `tauri-plugin-clipboard-manager` | 2.4.2 | Apache-2.0 OR MIT | `warden-app` | Plugin oficial do Tauri: põe o print da janela na área de transferência no "Relatar problema" (UI-03), chamado só pelo Rust. Traz a `arboard` (MIT OR Apache-2.0, da 1Password) e, no Windows, a `clipboard-win` e a `error-code` (BSL-1.0, permitida no `deny.toml`). |
| `x11rb` | 0.13.2 | MIT OR Apache-2.0 | `warden-app` (Linux) | Print da janela do Warden no X11 (UI-03): acha a janela pelo `_NET_WM_PID` e lê o conteúdo com `GetImage`. Protocolo X11 em Rust, sem biblioteca C. A mesma versão já vem com a `arboard`. Escolhida no lugar da `xcap` (Apache-2.0), que ignora as janelas do próprio processo e exige a PipeWire (biblioteca C e `bindgen`) no Linux. |
| `toml_edit` | 0.25.15 | MIT OR Apache-2.0 | `warden-packwiz`, `warden-configs` | Leitura de TOML e edição mínima de `pack.toml`, `index.toml` e `.pw.toml` (ARCHITECTURE §6.2); nas configs, posição de cada valor para editar só os bytes dele (ADR-0013). |
| `regex` | 1.13.1 | MIT OR Apache-2.0 | `warden-packwiz`, `warden-perf` | Matcher do `.packwizignore` com a semântica do packwiz (expressões geradas como no go-gitignore). Na `warden-perf` (L-12): as linhas de tempo por mod do log do Forge e do NeoForge. |
| `sha1` | 0.10.7 | MIT OR Apache-2.0 | `warden-packwiz`; `warden-jarmeta`, `warden-mixin` (testes) | Hash `sha1` (CurseForge); confere os jars baixados nos testes de rede da `warden-jarmeta` e da `warden-mixin`. |
| `md-5` | 0.10.6 | MIT OR Apache-2.0 | `warden-packwiz` | Hash `md5` (CurseForge sem `sha1`). |
| `hex` | 0.4.3 | MIT OR Apache-2.0 | `warden-packwiz` | Hashes em hexadecimal minúsculo, como o packwiz grava. |
| `jsonc-parser` | 0.34.0 | MIT | `warden-configs` | Leitura de JSON, JSONC e JSON5 com posições e comentários (ADR-0013). |
| `zip` | 9.0.5 | MIT | `warden-jarmeta`, `warden-launcher` | Leitura de jars sem extrair (só `deflate`, via `flate2` + `zlib-rs`). Entrou na 8.6.0; passou para a 9.0.4 na FIX-ZIP (RUSTSEC-2026-0367, 0368 e 0369) e para a 9.0.5 na FIX-DEPS (RUSTSEC-2026-0548). O `portablemc` usa a mesma versão, pelo patch 0002 da cópia dele (ADR-0072). |
| `insta` | 1.49.0 | Apache-2.0 | `warden-jarmeta` (testes) | Dourados do corpus de jars (QUALITY §4.1). |
| `ureq` | 3.4.2 | MIT OR Apache-2.0 | `warden-jarmeta`, `warden-mixin` (testes) | Download dos jars reais nos testes de rede (`rede_*`). |
| `reqwest` | 0.13.5 | MIT OR Apache-2.0 | `warden-http` | Cliente HTTP (ARCHITECTURE §17), sem os recursos padrão: só `rustls-no-provider` (o TLS é montado pela `warden-http`). Mesma versão que o Tauri já usa. |
| `rustls` | 0.23.45 | Apache-2.0 OR ISC OR MIT | `warden-http` | TLS com o provedor `ring` (já usado pelo `ureq` do `xtask`), sem OpenSSL nem `aws-lc` no Windows. |
| `rustls-platform-verifier` | 0.7.1 | MIT OR Apache-2.0 | `warden-http` | Verificação de certificados pelo sistema (Windows e Linux), a mesma que o `reqwest` usa. |
| `governor` | 0.10.4 | MIT | `warden-http` | Limitador por servidor (GCRA), com o relógio injetado do cliente (ARCHITECTURE §17). |
| `httpdate` | 1.0.3 | MIT OR Apache-2.0 | `warden-http` | `Retry-After` em forma de data HTTP. |
| `bytes` | 1.12.1 | MIT | `warden-http` | Pedaços do corpo das respostas (tipo do `reqwest`). |
| `url` | 2.5.9 | MIT OR Apache-2.0 | `warden-http`, `warden-modrinth` | Links validados e montagem de consultas. |
| `wiremock` | 0.6.5 | MIT OR Apache-2.0 | `warden-http`, `warden-modrinth` (testes) | Servidor HTTP simulado: 429, retomada com `Range`, limitador por servidor (QUALITY §4.1). |
| `rusqlite` | 0.41.1 | MIT | `warden-modrinth` | Cache `metadata.sqlite` (ARCHITECTURE §13), com o SQLite embutido (`bundled`, domínio público). |
| `windows` | 0.62.2 | MIT OR Apache-2.0 | `warden-packwiz-cli` (Windows), `warden-app` (Windows) | Job Object com `KILL_ON_JOB_CLOSE`: cancelar o packwiz mata o processo e os filhos (ADR-0024). Na `warden-app` (UI-01): a janela nativa do menu de encaixe (Snap Layouts) sobre o botão maximizar da barra de título própria; (UI-03) o print da janela do Warden com `PrintWindow` (`PW_RENDERFULLCONTENT`, recurso `Win32_Storage_Xps`) no "Relatar problema". |
| `rustix` | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | `warden-packwiz-cli` (Linux) | `SIGKILL` no grupo de processos do packwiz, sem `unsafe`. |
| `git2` | 0.21.0 | MIT OR Apache-2.0 | `warden-versioning` | Git embutido (ADR-0015): histórico de versões, tags, pontos de segurança e restauração. Sem as features `https` e `ssh` na V-01. |
| `libgit2-sys` (`vendored-libgit2`; direta só no Windows, pela opção `GIT_OPT_SET_WINDOWS_SHAREMODE`) | 0.18.8+1.9.7 | MIT OR Apache-2.0 | `warden-versioning` | A crate é MIT OR Apache-2.0; a libgit2 1.9.7 compilada junto é GPL-2.0 com exceção de linkagem. A libgit2 é compilada com o compilador C do MSVC (o mesmo que o Rust já exige no Windows) e vai dentro do executável: o computador do usuário não precisa de git instalado. Inclui zlib (`libz-sys`, Zlib). |
| `semver` | 1.0.28 | MIT OR Apache-2.0 | `warden-versioning` | Números de versão `SemVer` do pack: validação, ordem e sugestão (SPEC T16). Mesma versão que o Tauri já usa. |
| `encoding_rs` | 0.8.42 | (Apache-2.0 OR MIT) AND BSD-3-Clause | `warden-diagnostics` | Recuo para Windows-1252 nas linhas de log que não são UTF-8 (ARCHITECTURE §7.4) e variantes de codificação dos nomes na redação (D-02). |
| `unicode-normalization` | 0.1.25 | MIT OR Apache-2.0 | `warden-diagnostics` | Formas NFC/NFD dos nomes com acento na redação de dados pessoais (D-02). |
| `quick-xml` | 0.42.0 | MIT | `warden-catalog` | Leitura do `maven-metadata.xml` do Forge (lista de versões). Mesma versão que já vinha pelo `plist` do Tauri. |
| `flate2` | 1.1.10 | MIT OR Apache-2.0 | `warden-java`, `warden-http` | Descompressão do `.tar.gz` do Temurin no Linux e das respostas gzip das APIs (já vinha como dependência do `zip`). |
| `tar` | 0.4.46 | MIT OR Apache-2.0 | `warden-java` | Leitura do `.tar.gz` do Temurin no Linux, sem os atributos estendidos (`xattr`). |
| `portablemc` | =5.0.5 | Apache-2.0 | `warden-launcher` | Motor do launcher: instala Minecraft, bibliotecas, assets e loaders (Fabric, Quilt, Forge, NeoForge) e devolve a linha de comando (S1; ADR-0057). Versão exata. |
| `notify` | 8.2.0 | CC0-1.0 | `warden-instance`, `warden-project`, `warden-configs` | Observar a pasta Downloads nos downloads manuais da CurseForge (L-06, P1) e vigiar a pasta do pack aberto para recarregar quando outro programa a altera (A-05). A espera entre eventos é a do próprio vigia (sem o `notify-debouncer-full`): só importa quando o arquivo para de mudar. Na `warden-configs` (C-05): observar a pasta da origem para o índice da busca em todas as configs se atualizar sozinho, com a espera do último aviso feita pelo próprio índice. |
| `nucleo-matcher` | 0.3.1 | MPL-2.0 | `warden-configs` | Busca em todas as configs (C-05; ARCHITECTURE §10.1): comparação aproximada sem diferenciar maiúsculas nem acentos, com pontuação e posições dos trechos que casaram. Usada sem modificação (MPL-2.0 só pede o código-fonte dos arquivos da biblioteca que forem alterados). |
| `cafebabe` | 0.9.0 | 0BSD | `warden-mixin`, `warden-security` | Leitura das classes de mixin dos jars (só o constant pool e as anotações, sem bytecode) no raio-x de mixins (D-10; ADR-0034 e ADR-0056) e das instruções das classes candidatas na segurança dos mods (W-01; ADR-0040). |
| `criterion` | 0.8.2 | Apache-2.0 OR MIT | `warden-packwiz`, `warden-project`, `warden-configs`, `warden-jarmeta`, `warden-diagnostics`, `warden-export` (benchmarks) | Medições de desempenho com o pack grande (A-04; SPEC §8), em `cargo bench`. Sem as funções padrão (`rayon`, `plotters`): só a medida e o relatório no terminal. Os benchmarks também usam `sha2` e `zip` (já registrados) como dependências de desenvolvimento, para gerar o pack e os jars sintéticos. |
| `prost` | 0.14.4 | Apache-2.0 | `warden-perf` | Leitura dos perfis do spark (`.sparkprofile`, `.sparkheap`; protobuf) no "Testar com perfil de desempenho" (L-12; ARCHITECTURE §7.7). O código das mensagens é gerado uma vez pelo `prost-build` a partir dos `.proto` do spark e fica no repositório (`crates/warden-perf/src/spark/generated.rs`), sem `protoc` no build. Traz o `prost-derive` (Apache-2.0) com `itertools` e `either` (MIT OR Apache-2.0). |
| `webview2-com` | 0.39.1 | MIT | `warden-app` (Windows) | O app se comporta como app, não como página (B1-C, ADR-0063): desliga os atalhos de navegador e o preenchimento automático do WebView2 e filtra o menu de contexto do Edge. A mesma versão que o `wry` do Tauri já usa. |
| `futures-util` | 0.3.34 | MIT OR Apache-2.0 | `warden-project`, `warden-export` | Consultas simultâneas e em ordem às fontes ao montar o plano de "Adicionar" e downloads simultâneos da instância do Prism (`StreamExt::buffered`), na mesma tarefa. Sem os recursos padrão (só `std`). Mesma versão que o Tauri e o `reqwest` já usam. |

## Ferramentas instaladas por `cargo xtask setup`

Executáveis publicados por cada projeto no GitHub, com o endereço e o SHA-256 de cada arquivo fixados em `xtask/src/setup.rs` (ADR-0191). O `tauri-driver`, que não tem executável publicado, e qualquer ferramenta numa máquina sem pacote pronto são compilados do crates.io (`cargo install --locked`).

| Ferramenta | Versão | Licença | Para quê |
|---|---|---|---|
| `cargo-nextest` | 0.9.146 | Apache-2.0 OR MIT | Testes Rust (QUALITY §4). |
| `cargo-deny` | 0.20.2 | MIT OR Apache-2.0 | Licenças, avisos de segurança, fontes e duplicatas. |
| `cargo-llvm-cov` | 0.9.1 | Apache-2.0 OR MIT | Cobertura (QUALITY §4.2). |
| `tauri-cli` | 2.12.1 | Apache-2.0 OR MIT | `cargo tauri dev` e `cargo tauri build`. |
| `tauri-driver` | 2.1.0 | Apache-2.0 OR MIT | E2E com WebdriverIO (F0-06). |
| `cargo-about` | 0.9.2 | MIT OR Apache-2.0 | Avisos de terceiros das crates Rust em "Sobre o Warden" (A-02). O `cargo xtask notices` também o instala, se faltar. |

## Pacotes npm (`apps/desktop`)

| Pacote | Versão | Licença | Para quê |
|---|---|---|---|
| `react`, `react-dom` | 19.3.0 | MIT | Interface (ADR-0002). |
| `@tanstack/react-router` | 1.170.41 | MIT | Rotas por arquivo (ADR-0020). |
| `@tanstack/react-query` | 5.104.1 | MIT | Dados do backend (ADR-0020). |
| `@tanstack/react-virtual` | 3.14.12 | MIT | Lista de Mods virtualizada (SPEC T06: fluida com 500 itens). |
| `i18next` | 26.4.2 | MIT | Catálogo de textos pt-BR (ADR-0016). |
| `react-i18next` | 17.0.15 | MIT | i18next no React. |
| `@tauri-apps/api` | 2.12.1 | Apache-2.0 OR MIT | IPC com o Rust; `mocks` nos testes. Mesma versão menor do `tauri`. |
| `vite` | 8.3.2 | MIT | Servidor de desenvolvimento e build. |
| `@vitejs/plugin-react` | 6.1.1 | MIT | React no Vite. |
| `@tanstack/router-plugin` | 1.168.42 | MIT | Gera `routeTree.gen.ts` no Vite. |
| `@tanstack/router-cli` | 1.167.40 | MIT | Gera `routeTree.gen.ts` antes de typecheck, lint e testes (`tsr generate`). |
| `typescript` | 6.0.3 | Apache-2.0 | Tipos. Fica no 6.0 porque o `typescript-eslint` 8.71 aceita só TypeScript < 6.1. |
| `eslint` | 9.39.5 | MIT | Lint. Fica no 9 porque `eslint-plugin-jsx-a11y` e `eslint-plugin-react` declaram suporte só até o ESLint 9. |
| `@eslint/js` | 9.39.5 | MIT | Regras recomendadas do ESLint. |
| `typescript-eslint` | 8.71.0 | MIT | `strictTypeChecked` e `stylisticTypeChecked` (QUALITY §2.2). |
| `eslint-plugin-react` | 7.37.5 | MIT | `react/no-danger` e regras do React. |
| `eslint-plugin-react-hooks` | 7.1.1 | MIT | Regras dos hooks. |
| `eslint-plugin-jsx-a11y` | 6.10.2 | MIT | Acessibilidade (strict). |
| `eslint-plugin-i18next` | 6.1.5 | ISC | Proíbe texto solto em JSX. |
| `globals` | 17.13.0 | MIT | Globais do navegador e do Node no ESLint. |
| `prettier` | 3.9.9 | MIT | Formatação. |
| `vitest` | 5.0.3 | MIT | Testes de componente. |
| `@vitest/coverage-v8` | 5.0.3 | MIT | Cobertura do frontend. |
| `@testing-library/react` | 16.3.3 | MIT | Testes de componente. |
| `@testing-library/dom` | 10.4.2 | MIT | Dependência par do Testing Library. |
| `jsdom` | 30.1.1 | MIT | DOM nos testes. |
| `@types/node` | 24.19.1 | MIT | Tipos do Node 24 (arquivos de configuração). |
| `@types/react`, `@types/react-dom` | 19.3.0 | MIT | Tipos do React. |
| `@radix-ui/react-dropdown-menu` | 2.1.17 | MIT | Menu ⋯ dos packs (shadcn `DropdownMenu`; HANDOFF §3). |
| `@codemirror/state`, `@codemirror/view`, `@codemirror/commands`, `@codemirror/language`, `@codemirror/search` | 6.7.6, 6.43.13, 6.11.1, 6.12.4, 6.7.2 | MIT | Editor de texto das configs (C-01/C-02): estado, vista, atalhos, realce e busca. Registradas na A-02, que passou a conferir as dependências diretas contra este arquivo. |
| `@codemirror/lang-javascript`, `@codemirror/lang-json`, `@codemirror/lang-yaml`, `@codemirror/legacy-modes` | 6.2.5, 6.0.2, 6.1.3, 6.5.4 | MIT | Linguagens do editor de configs: JSON, YAML, JavaScript e TypeScript; TOML e `.properties` pelos modos antigos. |
| `@lezer/highlight` | 1.2.5 | MIT | Etiquetas de realce do editor de configs, com as cores do tema. |
| `@radix-ui/react-dialog`, `@radix-ui/react-alert-dialog` | 1.1.23 | MIT | Diálogos e confirmações (shadcn `Dialog`/`AlertDialog`; HANDOFF §3). |
| `@radix-ui/react-progress` | 1.1.16 | MIT | Barra de progresso acessível (`ProgressBar`). |
| `@radix-ui/react-slot` | 1.3.3 | MIT | `asChild` dos botões (shadcn `Button`). |
| `@radix-ui/react-toast` | 1.2.23 | MIT | Avisos passageiros (shadcn `Toast`). |
| `@radix-ui/react-tooltip` | 1.2.16 | MIT | Dicas dos botões (shadcn `Tooltip`). |
| `class-variance-authority` | 0.7.1 | Apache-2.0 | Variantes dos componentes (shadcn). |
| `clsx` | 2.1.1 | MIT | Montagem de classes CSS. |
| `lucide-react` | 1.51.0 | ISC | Ícones da interface. |
| `zustand` | 5.0.15 | MIT | Estado local da interface (avisos, tarefas, relatório de problema). |
| `react-markdown`, `remark-gfm`, `rehype-raw`, `rehype-sanitize` | 10.1.0, 4.0.1, 7.0.0, 6.0.0 | MIT | Markdown seguro (`SafeMarkdown`: descrições de mods, changelogs e respostas da IA), com HTML higienizado. |
| `dompurify` | 3.4.16 | MPL-2.0 OR Apache-2.0 | Higiene de HTML vindo das APIs (`sanitize-html.ts`). |
| `@tauri-apps/plugin-opener` | 2.7.0 | MIT OR Apache-2.0 | Abrir links `https:` no navegador (lado JavaScript do `tauri-plugin-opener`). |
| `tailwindcss`, `@tailwindcss/vite` | 4.3.3 | MIT | Utilitários CSS do tema shadcn (`design/system/tailwind-theme.css`) no build. |
| `cytoscape` | 3.34.3 | MIT | "Ver o pack inteiro" em Mods: o desenho de todos os mods em canvas (D-11; ARCHITECTURE §19.2). Carregado só quando o desenho abre. |
| `cytoscape-dagre` | 4.0.1 | MIT | Layout em camadas do "Ver o pack inteiro" (D-11). Traz embutido o `@dagrejs/dagre` 3 (MIT) com o `@dagrejs/graphlib` (MIT); sem dependências próprias no lockfile. |
| `@codemirror/autocomplete` | 6.20.3 | MIT | Autocompletar de IDs e trechos prontos do editor de scripts (C-07; ARCHITECTURE §10.2). |

## Trechos copiados

| Arquivo | Origem | Licença | O quê |
|---|---|---|---|
| `apps/desktop/src-tauri/windows-app-manifest.xml` | `tauri-build` 2.7.1, `src/windows-app-manifest.xml` ([tauri-apps/tauri](https://github.com/tauri-apps/tauri)) | Apache-2.0 OR MIT | Manifesto do Windows que pede o Common Controls v6, embutido pelo linker em todos os alvos da `warden-app` (inclusive testes). |
| `crates/warden-packwiz/src/encode.rs` | `github.com/BurntSushi/toml` v1.5.0, `encode.go` | MIT | Regras de escrita de TOML que o packwiz usa (ordem das chaves, linhas em branco, aspas, escapes, decimais), portadas para gravar arquivos idênticos aos do packwiz. |
| `crates/warden-packwiz/src/ignore.rs` | `github.com/sabhiram/go-gitignore` commit `525f6e181f06`, `ignore.go`; padrões embutidos de `packwiz/packwiz` `ef87d96`, `core/index.go` | MIT | Tradução de cada linha do `.packwizignore` em expressão regular, portada linha a linha. |
| `crates/warden-packwiz/src/hash.rs` | `github.com/aviddiviner/go-murmur` `b9740d71e571`, `murmur2.go`; `packwiz/packwiz` `ef87d96`, `curseforge/murmur2` e `core/hash.go` | MIT | MurmurHash2 de 32 bits e a variante da CurseForge (sem espaços em branco, semente 1). |
| `crates/warden-packwiz/src/naming.rs`, `metafile.rs`, `pack.rs`, `index.rs` | `packwiz/packwiz` `ef87d96`: `core/mod.go` (`SlugifyName`), `core/pack.go`, `core/indexfiles.go`, `modrinth/modrinth.go` (`getSide`), `url/install.go` | MIT | Regras do formato portadas: slug de nome, migração de `pack-format`, normalização do índice, nome do arquivo de um link. |
| `crates/warden-jarmeta/tests/data/flexver_test_vectors.txt` | `test/test_vectors.txt` de [unascribed/FlexVer](https://github.com/unascribed/FlexVer) (branch `trunk`, baixado em 2026-10-04) | CC0-1.0 | Vetores oficiais de comparação do FlexVer, sem alteração. |
| `crates/warden-diagnostics/tests/corpus/codex-*/` | `test/data/` de [aternosorg/codex-minecraft](https://github.com/aternosorg/codex-minecraft), commit `d7fb6a30b8dbe9d9f73c97e4ad7927a45c3173e9` (Copyright (c) 2019-2025 Aternos GmbH) | MIT | Logs públicos do mclo.gs usados no corpus da análise pós-crash; nomes de pessoas trocados por fictícios (`tests/corpus/FIXTURES.md`); licença em `tests/corpus/LICENSE-codex-minecraft.txt`. |
| `crates/warden-diagnostics/tests/corpus/github-*/` | logs citados em issues públicas do GitHub (links em `tests/corpus/FIXTURES.md`) | sem licença declarada; trechos curtos de log usados só como dado de teste | Queda nativa no driver de vídeo e jar Fabric no NeoForge. |
| `crates/warden-import/tests/corpus/create-plus/` | `modrinth.index.json` (recorte de 9 dos 144 itens, sem alteração) e `xmcl.json` do modpack [Create+](https://modrinth.com/modpack/create_plus) 6.0.0 Alpha D, de Sshmoob (versão `Tg9n3zcA` do Modrinth, baixada em 2026-10-13) | LGPL-3.0-only ([texto](https://www.gnu.org/licenses/lgpl-3.0.txt)) | Corpus real da importação de `.mrpack` (CA-T24-01): `env: "unknown"`, jar de `mods/.connector/temp/` em `files[]` e o arquivo de outro launcher; origem detalhada em `tests/corpus/README.md`. |
| `crates/warden-perf/proto/spark/*.proto` e o código gerado deles, `crates/warden-perf/src/spark/generated.rs` | `spark-common/src/main/proto/spark/` do [lucko/spark](https://github.com/lucko/spark), commit `3e8745a76eaabe9a4f70aad6283876fb518d2ae8` (Copyright (c) lucko (Luck) e colaboradores) | GPL-3.0-or-later | Formato dos `.sparkprofile` e `.sparkheap` (`spark.proto`, `spark_sampler.proto`, `spark_heap.proto`), copiado sem alteração para ler os perfis salvos no jogo (L-12; ARCHITECTURE §7.7). Licença em `crates/warden-perf/proto/LICENSE.txt`; o app é privado e nunca distribuído (ADR-0004). |

## Java baixado pelo app na máquina do usuário (não redistribuído)

| Origem | Licença | Para quê |
|---|---|---|
| Eclipse Temurin JRE 8, 17, 21 e 25 ([api.adoptium.net](https://api.adoptium.net/v3/), pacotes nos releases `adoptium/temurin*-binaries` do GitHub) | GPL-2.0 com Classpath Exception | Fonte padrão do Java do teste (ADR-0012), baixada pela `warden-java` e conferida pelo SHA-256 da API. |
| Runtime Java oficial da Mojang (`piston-meta.mojang.com`, índice `java-runtime`) | Oracle Binary Code License (o `jre-legacy` 8u51 do Windows); GPL-2.0 com Classpath Exception (os demais) | Alternativa quando o Adoptium falha (ADR-0012), baixada arquivo a arquivo e conferida pelo SHA-1 do manifesto, como faz o launcher oficial. |

## Programas Java baixados pelo app na máquina do usuário (não redistribuídos)

| Origem | Versão | Licença | Para quê |
|---|---|---|---|
| [packwiz/packwiz-installer-bootstrap](https://github.com/packwiz/packwiz-installer-bootstrap) | 0.0.3 | MIT | "Testar como o jogador recebe" (L-07): roda com `--bootstrap-no-update`. Baixado da URL de download do Release (sem a API do GitHub) para `cache/installer/` e conferido pelo SHA-256 fixado em `crates/warden-instance/src/installer_cache.rs`; o mesmo jar dos testes de conformidade (`cargo xtask installer`, L-03). |
| [packwiz/packwiz-installer](https://github.com/packwiz/packwiz-installer) | 0.5.14 | MIT | Instalador que o bootstrap abre (`--bootstrap-main-jar`) no "Testar como o jogador recebe", do mesmo jeito e com o mesmo cache e conferência do bootstrap. |

## Sidecar do packwiz

| Origem | Versão | Licença | Para quê |
|---|---|---|---|
| [packwiz/packwiz](https://github.com/packwiz/packwiz) | commit em [`third_party/packwiz/COMMIT`](third_party/packwiz/COMMIT) (`ef87d96`, 2026-09-06) | MIT ([`third_party/packwiz/LICENSE`](third_party/packwiz/LICENSE)) | Refresh, validação e exportação do pack ([ADR-0007](docs/decisions/0007-sidecar-packwiz.md)). Compilado por `cargo xtask build-packwiz` com os patches de [`third_party/packwiz/patches/`](third_party/packwiz/patches/) e embutido como sidecar do Tauri. As dependências Go do packwiz vêm do `go.sum` do commit. |

## Crates Rust emendadas (`third_party/`)

| Origem | Versão | Licença | Para quê |
|---|---|---|---|
| [theorzr/portablemc](https://github.com/theorzr/portablemc) | 5.0.5 do crates.io (commit `99fdead`), cópia em [`third_party/portablemc/`](third_party/portablemc/WARDEN.md) | Apache-2.0 ([`third_party/portablemc/LICENSE`](third_party/portablemc/LICENSE)) | O mesmo motor do launcher da seção "Crates Rust", trocado pela cópia no `[patch.crates-io]` do `Cargo.toml` com os patches de [`third_party/portablemc/patches/`](third_party/portablemc/patches/): o Java da instalação roda sem janela de console no Windows ([ADR-0062](docs/decisions/0062-emenda-do-portablemc-java-sem-janela.md)), os jars são lidos com o `zip` 9 ([ADR-0072](docs/decisions/0072-portablemc-com-zip-9.md)), o download só dá o nome final ao arquivo inteiro ([ADR-0140](docs/decisions/0140-download-do-motor-com-nome-provisorio.md)) e a instalação tem prazos e grava o JSON do loader por inteiro ([ADR-0110](docs/decisions/0110-instalacao-do-motor-com-prazo.md)). |

## Comportamento portado (reescrito em Rust a partir da leitura, sem cópia literal)

| Arquivo | Origem | Licença | O quê |
|---|---|---|---|
| `crates/warden-jarmeta/src/version/flexver.rs` | `FlexVerComparator.java` de [unascribed/FlexVer](https://github.com/unascribed/FlexVer) | CC0-1.0 | Algoritmo FlexVer. |
| `crates/warden-jarmeta/src/version/fabric.rs` | `SemanticVersionImpl`, `VersionParser`, `VersionPredicateParser`, `VersionComparisonOperator` e os casos de `VersionParsingTests.java` do [fabric-loader](https://github.com/FabricMC/fabric-loader), commit `c75cac1` | Apache-2.0 | Versões e predicados do Fabric; os casos de teste foram portados como testes Rust. |
| `crates/warden-jarmeta/src/version/maven.rs` | `ComparableVersion`, `VersionRange`, `Restriction` e os casos de `ComparableVersionTest`/`VersionRangeTest` do [maven-artifact](https://github.com/apache/maven) 3.6.0, 3.6.3, 3.8.5, 3.8.8 e 3.9.9 (tags `maven-*`); cópia antiga das mesmas classes no FML do [MinecraftForge](https://github.com/MinecraftForge/MinecraftForge) (branches `1.7.10` e `1.12.x`) | Apache-2.0; LGPL-2.1-only (FML) | Versões e faixas Maven em cada variante que o Forge e o NeoForge usam; os casos de teste foram portados. |
| `crates/warden-jarmeta/src/version/mod_annotation.rs` | `DependencyParser.java` do [MinecraftForge](https://github.com/MinecraftForge/MinecraftForge), branch `1.12.x` | LGPL-2.1-only | Gramática de `@Mod.dependencies`. |
| `crates/warden-diagnostics/data/log-patterns.toml` | classes de problema de `src/Analysis/Problem/` (CrashReport, Fabric, Forge, Vanilla) do [aternosorg/codex-minecraft](https://github.com/aternosorg/codex-minecraft), commit `d7fb6a30b8dbe9d9f73c97e4ad7927a45c3173e9` (Copyright (c) 2019-2025 Aternos GmbH) | MIT | Padrões de log da análise pós-crash: as expressões foram reescritas para a crate `regex` e para linhas limpas; a origem de cada padrão está no campo `origin`. Os demais padrões vêm da pesquisa R2 §6.3 (mensagens-fonte dos loaders) e do spike S-R5-3. |
| `apps/desktop/src/features/configs/scripts/zenscript.ts` | `language/syntaxes/zenscript.tmLanguage.json` de [Yesterday17/ZenScript](https://github.com/Yesterday17/ZenScript) (commit `9d5e6b7`, lido em 2026-10-13; Copyright (c) 2018 Yesterday17) | MIT | Palavras-chave, tipos, diretivas de pré-processador, comentários e colchetes de ID do ZenScript, reescritos como `StreamLanguage` do CodeMirror 6 (C-07). |
| `apps/desktop/src-tauri/src/window_chrome/windows.rs` | `src/snap.rs` do [clarifei/tauri-plugin-frame](https://github.com/clarifei/tauri-plugin-frame) 1.1.8 | MIT | Técnica do menu de encaixe numa barra de título própria: janela filha transparente sobre o maximizar que responde `HTMAXBUTTON` e devolve hover e clique à interface. Reescrita com a crate `windows`, sem o plugin (ele injeta botões e scripts próprios na página). |

## Lista de sinais (`warden-security`)

Os padrões de `crates/warden-security/data/signatures.toml` foram reescritos no formato do Warden (ADR-0300) a partir das fontes abaixo; o campo `fonte` de cada regra diz de qual. São ordens de chamadas, textos e hashes: nenhum arquivo malicioso foi baixado nem copiado.

| Origem | Commit | Licença | O quê |
|---|---|---|---|
| [MCRcortex/nekodetector](https://github.com/MCRcortex/nekodetector), `Detector.java` (Copyright (c) 2023 MCRcortex) | `164630cb02938fa712b331e13ac7246526e674ea` | MIT | As sequências de chamadas do estágio 0 do fractureiser e da variante com o comando em Base64 (`SIG1` e `SIG2`). |
| [KosmX/jneedle](https://github.com/KosmX/jneedle), base de padrões em Kotlin (Copyright (c) 2023 KosmX) | `b8d3ed169a9d9cdee4bcebea015a27b1f6740f84` | MIT | Sequências e endereços do Skyrage, do YoinkRat, do SessionLogger e do WeirdUtils. |
| [overwolf/jar-infection-scanner](https://github.com/overwolf/jar-infection-scanner), `Form1.cs` (Copyright (c) 2023 Overwolf Ltd.) | `4d2774f142746a150c62eedb3c5fdbb4f07541e8` | MIT | O terceiro padrão: o `-jar` montado em bytes. |
| [0xresetti/JarMalwareScanner](https://github.com/0xresetti/JarMalwareScanner), `KnownHashes.json` e as assinaturas em C# (Copyright (c) 2026 0xresetti) | `8fefc9edb8b8b30de2f51f54fc4a35ab00e140ea` | MIT | SHA-256 de classes e textos das famílias de 2025 e 2026. |
| [Mackery6969/Minecraft-Malware-Scanner](https://github.com/Mackery6969/Minecraft-Malware-Scanner), `signatures.json` (Copyright (c) 2026 Mackery) | `8ddffdb3a1483fdee2ee8019afe00c05dcf1c6f3` | MIT | Ideias dos pontos de atenção: rede com `defineClass`, dados de navegador e de contas, início com o sistema. |
| [fractureiser-investigation/fractureiser](https://github.com/fractureiser-investigation/fractureiser), `docs/tech.md` | `7caf019e0f51d3bebc534d5a23211e8a745c1af4` | CC-BY-SA-4.0 (o texto; aqui só fatos: hashes e endereços) | Hashes dos arquivos, endereços e nomes do fractureiser. |
| [Check Point Research](https://research.checkpoint.com/2025/minecraft-mod-malware-stargazers/) e [Modrinth](https://modrinth.com/news/article/windows-borderless-malware-disclosure/) | — | só fatos: hashes publicados | Arquivos da rede Stargazers e do Windows Borderless. |
| Concoction, da MMPA (modelos JSON) | — | MIT | Só a ideia: regra declarativa com nível de risco e evidência. |

## Fontes embutidas (`design/system/fonts/`)

| Fonte | Licença | Para quê |
|---|---|---|
| `IBM Plex Mono` | OFL-1.1 ([`OFL-IBMPlexMono.txt`](design/system/fonts/OFL-IBMPlexMono.txt)) | Console, versões, caminhos, configs e diff (DESIGN-SYSTEM §3). |
| `Manrope` | OFL-1.1 ([`OFL-Manrope.txt`](design/system/fonts/OFL-Manrope.txt)) | Texto de leitura, botões, campos e tabelas (DESIGN-SYSTEM §3). |
| `Pixelify Sans` | OFL-1.1 ([`OFL-PixelifySans.txt`](design/system/fonts/OFL-PixelifySans.txt)) | Títulos curtos, menu de seções e Testar (DESIGN-SYSTEM §3). |

## Programas distribuídos dentro de arquivos gerados pelo app

| Origem | Versão | Licença | Para quê |
|---|---|---|---|
| [packwiz/packwiz-installer-bootstrap](https://github.com/packwiz/packwiz-installer-bootstrap) | 0.0.3 | MIT | "Pacote para servidor" pelo link (E-03): vai dentro do zip como `packwiz-installer-bootstrap.jar`, sem alterações, o mesmo jar do "Testar como o jogador recebe" (seção acima), conferido pelo SHA-256 fixado antes de entrar no zip e acompanhado do aviso da licença MIT (`LICENCAS-DE-TERCEIROS.txt`). |
| [packwiz/packwiz-installer](https://github.com/packwiz/packwiz-installer) | 0.5.14 | MIT | "Pacote para servidor" pelo link (E-03): vai dentro do zip como `packwiz-installer.jar`, do mesmo jeito que o bootstrap. |
