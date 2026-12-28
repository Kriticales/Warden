# Warden — Arquitetura técnica

> Versão do documento: 1.5 (2026-10-04). Tarefa A1; atualizada na tarefa D2 com as decisões do dono (ADR-0025 a ADR-0029): segredos, busca combinada, Java, IA e publicação no GitHub; na tarefa D4 com as funções avançadas (ADR-0030 a ADR-0038): busca do culpado, IA com ferramentas, raio-x de mixins, grafo, nota de saúde, desempenho, servidor local, descoberta, importação, scripts e pacote para servidor; e na tarefa D5 com o **Warden 1.2 "Profissional"** (ADR-0039 a ADR-0047): crate `warden-security`, módulos novos e os ganchos que a v1 deixa prontos (§21); e na tarefa D6 com o **desenvolvimento direto no Windows** (ADR-0048): toolchain, `.gitattributes`, `xtask`, pastas de desenvolvimento e cofre de teste; e na tarefa D7 com **o que as ondas 0 e 1 descobriram** (ADR-0049 a ADR-0056): contratos da F0-05 (§4, §5), chamada do packwiz (§6.3), memória da JVM (§7.7), IA (§9.5), raio-x próprio (§9.6), busca do culpado (§9.7), configs JSON (§10), instância pronta para o Prism (§12.3), cofre (§14) e rede (§17).
> Público: agentes de implementação e orquestrador. O dono pode ler a §1 para ter a visão geral.
> Fonte de verdade das decisões: `docs/decisions/` (ADRs citados como ADR-00NN). O que é produto está em `SPEC.md`; padrões obrigatórios em `QUALITY.md`; ordem de construção em `ROADMAP.md`.

## Sumário

1. [Visão geral](#1-visão-geral)
2. [Estrutura do monorepo](#2-estrutura-do-monorepo)
3. [Crates Rust e dependências](#3-crates-rust-e-dependências)
4. [Fronteira com a interface: comandos, eventos e canais](#4-fronteira-com-a-interface-comandos-eventos-e-canais)
5. [Modelo de erros](#5-modelo-de-erros)
6. [Pack e packwiz](#6-pack-e-packwiz)
7. [Launcher e Java](#7-launcher-e-java)
8. [Instância de teste: materialização e captura](#8-instância-de-teste-materialização-e-captura)
9. [Diagnóstico](#9-diagnóstico)
10. [Configs](#10-configs)
11. [Versionamento](#11-versionamento)
12. [Exportação](#12-exportação)
13. [Layout em disco](#13-layout-em-disco)
14. [Segredos](#14-segredos)
15. [Concorrência, travas e cancelamento](#15-concorrência-travas-e-cancelamento)
16. [Registros (logging)](#16-registros-logging)
17. [Rede e APIs externas](#17-rede-e-apis-externas)
18. [Frontend](#18-frontend)
19. [Bibliotecas escolhidas](#19-bibliotecas-escolhidas)
20. [Segurança do app Tauri](#20-segurança-do-app-tauri)
21. [Warden 1.2 "Profissional": módulos e ganchos na v1](#21-warden-12-profissional-módulos-e-ganchos-na-v1)

---

## 1. Visão geral

```
┌──────────────────────────── Warden (um processo Tauri) ────────────────────────────┐
│  Interface React (WebView2 no Windows)                                             │
│    rotas → features → hooks TanStack Query → bindings gerados (tauri-specta)       │
│                       ▲ eventos globais / canais por operação                      │
│ ──────────────────────┼──────────────── IPC Tauri ──────────────────────────────── │
│  warden-app (única crate que conhece o Tauri)                                      │
│    comandos finos → serviços de domínio (crates warden-*) → resultados tipados     │
│    estado: registro de operações, travas por pack, configurações, cofre            │
└─────────┬───────────────┬──────────────────┬────────────────┬─────────────────────┘
          │               │                  │                │
   sidecar packwiz   processos java     HTTPS (Mojang, Modrinth,   git (libgit2,
   (refresh/export/  (o jogo de teste;  CurseForge, Adoptium,      embutida)
   curseforge        servidor local     Fabric/Forge/NeoForge,
   import)           sob demanda, só    GitHub, Gemini)
                     em 127.0.0.1)
```

Princípios:
- **Domínio sem Tauri.** Toda regra de negócio vive em crates `warden-*` testáveis com `cargo test`, sem janela. `warden-app` só traduz entre IPC e domínio (ADR-0002).
- **Estado no disco.** O pack é a fonte da verdade; o Warden relê arquivos, nunca confia em saída de texto do packwiz (R3 §1.4).
- **Pack explícito.** Todo comando que atua num pack recebe o `PackId`; não existe "pack atual" no backend (R4 §4.1 item 4; ADR-0019).
- **Contratos gerados.** Tipos e comandos do IPC são gerados do Rust para TypeScript; não há tipos escritos à mão dos dois lados (ADR-0018).
- **Fatias verticais.** Uma funcionalidade só está pronta com domínio + comando + tela + teste ponta a ponta (QUALITY §5).

## 2. Estrutura do monorepo

```
Warden/
├── Cargo.toml                    # workspace: membros, [workspace.dependencies], [workspace.lints]
├── Cargo.lock
├── rust-toolchain.toml           # canal fixo (1.98.1), componentes rustfmt/clippy; alvo nativo (Windows MSVC; Linux na CI)
├── rustfmt.toml  clippy.toml  deny.toml  .config/nextest.toml
├── package.json  pnpm-workspace.yaml  pnpm-lock.yaml  .npmrc  .nvmrc   # Node 24, pnpm 12
├── .editorconfig  .gitattributes  .gitignore
├── apps/
│   └── desktop/
│       ├── package.json  vite.config.ts  tsconfig.json  eslint.config.js  index.html
│       ├── wdio.conf.ts                       # E2E (WebdriverIO + tauri-driver)
│       ├── src/
│       │   ├── main.tsx
│       │   ├── app/                           # providers, roteador, layout, navigation.ts
│       │   ├── routes/                        # rotas por arquivo (TanStack Router)
│       │   ├── features/<feature>/            # components/, hooks/, lib/, *.test.ts(x)
│       │   ├── components/ui/                 # primitivos shadcn/ui
│       │   ├── components/common/             # EmptyState, ErrorPanel, ConfirmDialog, ProgressBar…
│       │   ├── lib/ipc/bindings.ts            # GERADO por tauri-specta (versionado; CI confere)
│       │   ├── lib/ipc/                       # wrappers de query/mutation, assinatura de eventos
│       │   ├── i18n/                          # index.ts, pt-BR/<área>.ts, errors/<domínio>.ts
│       │   └── styles/
│       ├── e2e/                               # specs ponta a ponta
│       └── src-tauri/                         # crate warden-app
│           ├── Cargo.toml  build.rs  tauri.conf.json
│           ├── capabilities/default.json
│           ├── binaries/                      # sidecar packwiz gerado (ignorado pelo git)
│           └── src/
│               ├── main.rs  lib.rs  state.rs  error.rs  events.rs
│               └── commands/{mod.rs, <domínio>.rs}   # mod.rs só inclui o registro gerado pelo build.rs
├── crates/                                    # domínio (§3)
├── third_party/
│   └── packwiz/                               # COMMIT, patches/, LICENSE, README.md (ADR-0007)
├── xtask/                                     # automação de dev: `cargo xtask <tarefa>`
├── docs/
└── .github/workflows/
```

Regras do monorepo:
- Uma crate por domínio; crates não dependem de `tauri` (verificado por `cargo xtask check-deps`, que falha se alguma crate fora de `warden-app` tiver `tauri` na árvore de dependências).
- Dependências e versões declaradas uma vez em `[workspace.dependencies]`; crates usam `dep.workspace = true`.
- Lints declarados em `[workspace.lints]` (QUALITY §2); toda crate de domínio e a `warden-app` têm `[lints] workspace = true`. O `xtask` declara lints próprios (permite `println!` e `anyhow`).
- `.gitattributes` da raiz: `* text=auto eol=lf`, exceto `*.cmd` e `*.bat` (`eol=crlf`), fixtures de packwiz (`crates/warden-packwiz/tests/fixtures/** -text`) e binários. O git do repositório usa `core.autocrlf=false` (QUALITY §13.2).
- O desenvolvimento é no Windows nativo e a CI roda também em Linux (ADR-0048): o `xtask` é o único ponto de automação e funciona nas duas plataformas, sem bash; a pasta `target` de cada worktree fica com até 100 caracteres de caminho (QUALITY §13.3).
- **Registros sem conflito** (INFRA-01): comandos e eventos do IPC (`src-tauri/build.rs`), namespaces de i18n (`import.meta.glob`), subcomandos do xtask (`xtask/build.rs`) e as pendências da guarda de contrato são **descobertos pelos arquivos**: criar o arquivo basta, nenhuma lista central para editar (§4.1). Os registros que sobraram, **acréscimo-apenas** (uma linha por entrada), como `apps/desktop/src/app/navigation.ts`, estão em ROADMAP §1; conflitos neles são resolvidos pelo orquestrador. `cargo xtask check-integration` (também no `check`) prova que duas branches independentes integram sem conflito.

## 3. Crates Rust e dependências

| Crate | Responsabilidade | Depende de (internas) |
|---|---|---|
| `warden-core` | Tipos comuns: `PackId`, `OperationId`, `Progress`/`ProgressSink`, `CancellationToken` (reexport de `tokio-util`), `AppPaths`, escrita atômica, `resolve_inside` (anti path traversal), trait `DomainError`, versão do Minecraft como identificador opaco. | — |
| `warden-packwiz` | Formato packwiz: modelo de `pack.toml`, `index.toml`, `*.pw.toml`; leitura tolerante; escrita idêntica à do packwiz para arquivos novos e edição mínima (`toml_edit`) para existentes; `.packwizignore` (semântica gitignore + padrões embutidos do packwiz); hashes (sha1, sha256, sha512, md5, murmur2 da CurseForge); regras de higiene. | core |
| `warden-packwiz-cli` | Execução do sidecar: construtores de argv puros, execução com tempo-limite e cancelamento, sem janela, decodificação de linhas, remoção de ANSI, cópia de *staging*, verificação de conformidade. | core, packwiz |
| `warden-http` | Cliente HTTP único: User-Agent, limitador por host, novas tentativas com espera, download em streaming com hash e `.part`. | core |
| `warden-modrinth` | Cliente da API v2 do Modrinth e cache persistente de metadados (SQLite). | core, http |
| `warden-curseforge` | Cliente da API da CurseForge (chave injetada), detecção de distribuição bloqueada, impressão digital murmur2. Sem persistência (termos da CurseForge). | core, http, packwiz (murmur2) |
| `warden-catalog` | Catálogo de versões: manifesto da Mojang (ordem oficial), Fabric meta, Forge (maven-metadata + promotions, sufixos legados), NeoForge (API maven, `net.neoforged:forge` para 1.20.1), denylist de versões quebradas, cache. | core, http |
| `warden-jarmeta` | Leitura de metadados de jars sem extrair: `fabric.mod.json` (com `jars[]`), `quilt.mod.json` (só leitura, para identificar), `META-INF/mods.toml`, `META-INF/neoforge.mods.toml`, `META-INF/jarjar/metadata.json`, `mcmod.info` tolerante, `MANIFEST.MF` (coremods), versão de classe Java; dialetos de faixa (Fabric, Maven, `@Mod`), FlexVer. D4: **índices** pacote → jar → modid e config de mixin → mod, descendo em jars aninhados, com cache por hash (§9.6); leitura de arquivos de idioma (`assets/<modid>/lang/*.json`) e da lista de itens, blocos e tags (`assets/*/models/item`, `data/*/tags`) para os rótulos de config e os IDs dos scripts. | core |
| `warden-project` | Serviço de domínio do pack: registro de packs, criar/abrir, inventário guiado pelo índice, busca combinada Modrinth + CurseForge (§17), adicionar/remover/atualizar (inclusive vários itens de uma vez), dependências, deduplicação, lado, opcionais, fixar, higiene, transação de escrita (§6.5); D4: mods iniciais, kits de desempenho e ferramentas do jogador (dados versionados em `crates/warden-project/data/`). | core, packwiz, packwiz-cli, modrinth, curseforge, catalog, jarmeta, http |
| `warden-configs` | Formatos de config com preservação: TOML, JSON/JSONC, JSON5, `.properties`, `.cfg` do Forge antigo, `options.txt`; modelo em árvore; edições mínimas; comparação semântica. D4: metadados em camadas para o formulário (§10.1), padrões da camada A, índice de busca em todas as configs. | core, jarmeta |
| `warden-java` | Runtimes Java: descoberta, download (Adoptium; fallback Mojang), validação, política de seleção "mais novo que funciona" com motivo e atualização dos Javas instalados (§7.3). | core, http |
| `warden-launcher` | Interface `LauncherEngine`, adaptador do motor escolhido no spike S1, perfil offline, supervisão do processo, leitura de logs do jogo (log4j XML e texto). D4: Quick Play (entrar direto num mundo ou no servidor local) e propriedades de sistema por teste (§7.1). | core, java, catalog |
| `warden-instance` | Instância de teste: materialização pack → instância, manifesto de estado, linha de base, captura instância → pack, comparação de três vias. D4: filtro das ferramentas do jogador, materialização de subconjuntos com links físicos para a busca do culpado, instância limpa pelo link do pack com o bootstrap em cache (§8.5). | core, packwiz, configs, modrinth, curseforge, http, launcher (só o processo auxiliar, §7.4) |
| `warden-diagnostics` | Regras pré-teste, análise pós-crash, dados curados, redação de dados pessoais, montagem do relatório. D4: grafo de dependências e consultas, assinatura de travamento e histórico de travamentos, nota de saúde, console agrupado (normalização e atribuição), achados de faixa de config e de memória (§9.6, §9.8). | core, packwiz, jarmeta, catalog, modrinth, curseforge |
| `warden-ai` | Cliente Gemini com *function calling*: laço de ferramentas sem estado, registro de ferramentas de leitura e de proposta, conferência de evidências, consentimento por conversa, conversas por pack (§9.5, ADR-0030). As ferramentas leem por traits implementados pela `warden-app` (sem depender das crates de cima). | core, http, diagnostics |
| `warden-mixin` | Raio-x de mixins: configs de mixin, refmaps e anotações das classes (`cafebabe`), inventário por mod, sobreposições por ponto de aplicação e regras de risco com rebaixadores e elevadores (§9.6, ADR-0034); implementação própria, sem o intermed (ADR-0056). | core, jarmeta |
| `warden-bisect` | Busca do culpado: ordem topológica, prefixos, busca binária, minimização para pares, comparação de assinaturas, estado persistente e pausável; algoritmo puro, testado com um executor simulado (§9.7, ADR-0031). | core, diagnostics |
| `warden-server` | Servidor local sob demanda: instaladores de servidor por loader, `server.properties` controlado, EULA, ciclo de vida, comandos pelo stdin, detecção de "Done" (§7.6, ADR-0032). | core, http, java, catalog, instance |
| `warden-perf` | Desempenho do jogo: RAM do processo, leitor de `hsperfdata`, tempos de carregamento (total e por mod a partir dos logs), leitura de `.sparkprofile` (protobuf), achados de memória (§7.7, ADR-0038). | core |
| `warden-discovery` | Página de descoberta: início (populares, atualizados, kits), mapeamento curado de categorias, mescla por números, modpacks (lista de mods pela API do Modrinth e leitura por partes de `.mrpack`/`manifest.json`), compatibilidade com o pack (§17.1); P1-16: galeria, notas de versão, dependências da pré-visualização e proxy de imagens `warden-img://`. | core, http, modrinth, curseforge, project (tipos da busca combinada; `project` não depende de `discovery`) |
| `warden-import` | Importar `.mrpack`, zip da CurseForge (via sidecar em staging) e instâncias do Prism/MultiMC e do app da CurseForge para o formato packwiz, com higiene obrigatória (§12.2, ADR-0035). | core, packwiz, packwiz-cli, modrinth, curseforge, http, jarmeta |
| `warden-scripts` | Scripts KubeJS e CraftTweaker: detecção de versão, trechos prontos, índice de IDs, leitura de erros dos logs, cliente do servidor web local do KubeJS 7, comando de recarga certo por versão (§10.2, ADR-0037). | core, jarmeta, http |
| `warden-versioning` | Git embutido (`git2`): repositório, ponto inicial, salvar versão, versão final, tags, pontos de segurança, restauração transacional, diffs, changelog e notas de publicação, publicação no GitHub (linha de publicação, push, Release pela API REST; §11.1). Nomes legíveis de versões vêm de um trait `VersionNameResolver` implementado pela `warden-app` (com Modrinth e CurseForge). | core, packwiz, http |
| `warden-security` (1.2) | Segurança dos mods: leitura dos jars sem executar (leitores próprios do zip, da compressão e das classes), descida em jars embutidos, sinais conhecidos e pontos de atenção a partir de `data/signatures.toml`, conferência com o arquivo oficial a partir dos resultados das APIs (recebidos por trait, sem depender dos clientes), confiança por hash (`.warden/trust.toml`), cache por hash (§21.1, ADR-0040, ADR-0041, ADR-0300, ADR-0301). Criada pela W-01 (leitura e lista); a conferência e a confiança são da W-02. | core, jarmeta, packwiz (murmur2) |
| `warden-export` | Pré-visualização e exportação nativa (pasta/zip), conformidade; P1 (v1, decisão D1): `.mrpack`/CurseForge via sidecar em staging, com validação; P1 (D4): pacote para servidor nas duas variantes (§12.1); P1 (D7): instância pronta para o Prism, `.mrpack` gerado pelo Warden (§12.3, ADR-0050). | core, packwiz, packwiz-cli, project |
| `warden-secrets` | Armazenamento de segredos: sempre o cofre do sistema (`keyring-core` com o armazenamento de cada sistema; ADR-0052 e ADR-0069), a migração única do `.env` antigo para o cofre, o final da chave para a tela, `SecretString`, fallback de desenvolvimento por variável de ambiente só em build de debug. | core |
| `warden-app` (`apps/desktop/src-tauri`) | Comandos, eventos, estado do app, configurações (`settings.json`), registro de operações, ligação de tudo. | todas |
| `xtask` | `setup`, `dev`, `check` (e `check --fast`), `check-deps`, `check-docs`, `bindings`, `coverage`, `test-network` (F0-01); `build-packwiz` (F0-03); `preview` (F0-04: gera ou baixa da CI o instalador, instala e abre a versão de teste); `e2e-driver` (F0-06: `msedgedriver` da versão do WebView2); `fixtures-packwiz` (P1-01); `installer` (L-03: bootstrap do packwiz-installer e JRE de testes; L-07 acrescenta o `packwiz-installer.jar`); `notices` (A-02); `check-signatures` e `fixtures-security` (W-01: a lista de sinais contra jars sintéticos, §21.1); `check-kits` (P1-18, em `xtask/src/tasks/check_kits.rs`: valida kits e mods iniciais contra a API do Modrinth). | — (ferramenta) |

Na 1.2 (§21), crescem também: `warden-diagnostics` (manutenção, lista de mods e versão do jogador, itens repetidos, categorias novas da saúde), `warden-jarmeta` (materiais, tags e geração de minério), `warden-perf` (histórico de desempenho), `warden-project` (notas e grupos, troca por substituto), `warden-discovery` (busca de parecidos) e `warden-versioning` (notas no resumo, checagens do Publicar).

Grafo sem ciclos; `warden-core` não depende de ninguém. Nenhuma crate de domínio chama outra "para cima" (ex.: `warden-instance` não depende de `warden-project`; quem orquestra é `warden-app`). A busca do culpado, o servidor local, a validação do pacote para servidor e as ferramentas da IA são orquestrados pela `warden-app` (`bisect_session.rs`, `server_session.rs`, `ai_tools/`), que liga instância, launcher, servidor e diagnóstico.

## 4. Fronteira com a interface: comandos, eventos e canais

### 4.1 Comandos

- Declarados em `apps/desktop/src-tauri/src/commands/<domínio>.rs` com `#[tauri::command]` + `#[specta::specta]`. **Não há lista para editar.** O `build.rs` (`build_registry.rs`) lê todos os `commands/*.rs` (ou `commands/<domínio>/mod.rs`), declara cada módulo e registra cada `fn` que tem `#[tauri::command]` escrito na coluna 0 num único `collect_commands![…]` (ordem: módulos em ordem alfabética, funções na ordem do arquivo). Eventos: toda `struct` com `#[tauri_specta(event_name = …)]` em `events.rs` ou em `commands/*.rs` entra em `collect_events![…]`. O formato é rígido: a linha exata `#[tauri::command]` (sem argumentos, sozinha, na coluna 0) e a `fn` no nível do arquivo; `#[tauri::command(…)]`, atributo indentado (dentro de `mod`/`impl`) ou na mesma linha da `fn` fazem o build falhar com o arquivo, a linha e o formato exigido, em vez de deixar o comando de fora. Comando novo = escrever a função no arquivo do domínio (ou criar o arquivo); duas branches que fazem isso não se tocam.
  - *Por que build.rs e não listas por domínio:* o `tauri-specta` rc.25 não deixa mesclar `Commands` (os campos são privados e `Builder::commands` substitui o anterior), então várias `collect_commands!` não se concatenam; macros encadeadas voltariam a ter um ponto central. A descoberta por arquivo tira a lista do código.
  - *Guarda de contrato* (`contract.node.test.ts`): lê os mesmos arquivos. Comando ainda sem tela leva, na linha logo acima de `#[tauri::command]`, `// pendente-na-ui: <TAREFA> <motivo>`; a nota fica no comando e só pode sair (comando usado com a nota também falha).
  - *`bindings.ts`* continua **versionado** (o frontend, o typecheck e a guarda de contrato dependem dele sem compilar o Rust/WebKit) e conferido por `cargo xtask bindings --check` na CI. A ordem do arquivo é estável (por módulo), então duas branches raramente tocam o mesmo trecho; se tocarem, o `.gitattributes` (`merge=bindings`) aciona o driver instalado por `cargo xtask setup` (`git merge-file --ours`): o git fica com o texto de quem recebe o merge e **o `bindings --check` falha até alguém rodar `cargo xtask bindings` e incluir o arquivo no commit do merge**. Sem o driver (clone sem `setup`), o conflito aparece só nesse arquivo: `git checkout --ours <arquivo> && cargo xtask bindings`. Alternativa descartada: não versionar; obrigaria toda CI de frontend a compilar o Rust com as bibliotecas do WebKit.
  - *i18n:* `src/i18n/index.ts` carrega `pt-BR/*.ts` por `import.meta.glob`; cada arquivo exporta `export const <nome>` (camelCase do arquivo) e termina com `declare module '../catalogo' { interface Catalogo { <nome>: typeof <nome> } }`, que mantém as chaves tipadas. `src/i18n/catalogo.node.test.ts` falha se um arquivo esquecer essa parte.
  - *xtask:* `xtask/src/tasks/<nome_com_underscore>.rs` vira `cargo xtask <nome-com-hifen>` (`xtask/build.rs`): primeira linha `//!` = descrição, `pub struct Args` com `#[derive(clap::Args)]`, `pub fn run(args: &Args) -> anyhow::Result<()>`. Os subcomandos antigos continuam em `main.rs`.
  - *Verificação:* `cargo xtask check-integration [--compile]` faz, num worktree descartável de nome único e em `HEAD` destacado (sem criar branch no repositório, então roda em paralelo em vários worktrees), dois commits de exemplo (comando, namespace, subcomando e mexida no mesmo trecho do `bindings.ts`), faz `git merge` de um no outro e falha se houver conflito; com `--compile`, regenera o bindings e confere os dois acréscimos. Tipos, guarda de contrato e `bindings --check` seguem valendo.
  - Os tipos e funções TypeScript saem em `apps/desktop/src/lib/ipc/bindings.ts` por `tauri-specta` (`cargo xtask bindings`; a CI falha se o arquivo estiver desatualizado).
- Nome: `<domínio>_<verbo>` em snake_case no Rust (`pack_create`); o TypeScript recebe `commands.packCreate(...)`.
- Todo comando retorna `Result<T, AppError>`. Nada lança exceção pelo IPC.
- Todo comando que atua num pack recebe `pack_id: PackId` como primeiro argumento.
- Caminhos vindos da interface são **relativos** ao pack ou à instância e passam por `resolve_inside`. Caminhos absolutos escolhidos pelo usuário (abrir/criar/realocar pack, arquivo local, arquivo baixado manualmente, destino de exportação) **não vêm da interface**: o próprio comando abre o diálogo nativo pela API Rust do plugin `dialog` (ou recebe o evento de arrastar e soltar da janela, tratado no Rust) e valida o resultado (existência, tipo, sem link simbólico).
- Comandos são finos: validam entrada, chamam o serviço de domínio, convertem erro. Nenhuma regra de negócio no comando.
- Comandos longos recebem um `Channel<OperationEvent>` e retornam o resultado final; o progresso vai pelo canal (§4.3).

Contrato inicial (nomes estáveis; parâmetros detalhados pelas tarefas donas de cada domínio):

| Domínio | Comandos |
|---|---|
| app | `app_info`, `settings_get`, `settings_update`, `settings_choose_packs_dir` (P1-13: abre o diálogo nativo de pasta; `packsDir` não muda por `settings_update`), `operations_list`, `operation_cancel`, `storage_usage` (P1), `storage_clear_cache` (P1) |
| secrets | `secrets_status`, `secrets_overview` (o final `••••xxxx`, o último teste de cada chave e o aviso da migração do `.env`), `secrets_set`, `secrets_test` (grava funcionando/recusada em `key-checks.json`), `secrets_remove` (não existe "ler segredo"), `secrets_migration_retry` (ADR-0069) |
| catalog | `catalog_minecraft_versions`, `catalog_loader_versions` |
| packs | `packs_list`, `packs_list_recovery` (o que houve com o `packs.json` estragado ao abrir o app; `null` se foi lido por inteiro), `pack_create`, `pack_import`, `pack_relocate`, `pack_reveal_folder`, `pack_forget`, `pack_trash` (P1), `pack_get`, `pack_update_meta`, `pack_hygiene_scan`, `pack_hygiene_fix` |
| inventory | `inventory_list`, `item_details`, `items_set_side`, `items_remove_plan`, `items_remove`, `item_set_optional` (P1), `item_set_pin` (P1), `item_change_version_plan` (P1), `pack_change_loader_version_plan` (P1), `instance_set_optional_choices` (P1) |
| curseforge | `curseforge_icons` (os endereços `warden-img://` das imagens dos projetos, para a lista de Mods; recebe só os IDs, não o pack, e é pedido depois que a lista abre; sem chave ou com chave recusada, devolve vazio sem pedido; T06) |
| search/add | `search_projects` (busca combinada; as fontes são internas), `project_details`, `project_versions`, `project_gallery` (P1), `project_changelog` (P1), `add_plan` (aceita vários itens), `add_apply`, `add_from_link_plan`, `add_local_files_plan` |
| initial-mods/kits | `initial_mods_offer` (etapa "Mods iniciais" do Criar pack: spark, Crash Assistant e a Fabric API no Fabric, com a versão de cada um; não precisa de pack; item da CurseForge vem com o motivo em `unavailable` quando ela está desligada, `curseforgeOff`, ou não atende, `sourceUnavailable`, e os do Modrinth seguem; o erro `SEARCH_SOURCE_UNAVAILABLE` fica para o Modrinth), `initial_mods_apply` (depois do "Pack criado": `add_plan` + `add_apply` num ponto único, config inicial do Crash Assistant e `[player-tools]`), `kits_list` (kits de desempenho do loader e da versão, dados embutidos, sem rede) |
| updates | `updates_report` (último relatório do pack, só memória), `updates_check` (`trigger`: `auto` respeita o intervalo das Configurações; `manual` sempre consulta), `updates_plan` (a revisão, sem as novidades), `updates_changelog` (as novidades de um item, pedidas ao abrir a linha), `updates_apply` (P1-12: um ponto de segurança com mais de um item) |
| configs | `config_tree`, `config_read`, `config_write`, `config_search` (P0), `config_structured_read` (P1, com metadados em camadas), `config_structured_apply` (P1), `config_restore_default` (P1), `config_set_preserve` (P1), `config_overview` (as três origens juntas, com a comparação entre o teste e o pack; ADR-0067; `packOnly` marca o que só a lista do pack mostra, que não vira pessoal e, se já era, volta ao pack em `config_unmark_personal`; ADR-0171), `config_personal_in_pack` (só as configs pessoais que ainda estão no pack, para o aviso ao abrir o pack, sem ler as outras configs), `config_bring_many` (traz vários arquivos do teste numa transação só), `config_take_out` (tira arquivos do pack e os deixa no teste local; só os que a lista marca com `removable`) e `config_kept_in_versions` (quais das configs do pack uma versão salva guarda como estão), os três da ADR-0172 |
| test | `test_start` (com o perfil e o modo: normal, como o jogador recebe, com perfil de desempenho, como servidor), `test_stop`, `test_session_get`, `test_sessions_list`, `instance_reveal_folder`, `instance_worlds_list` (nome e origem de cada mundo de teste: do jogo ou do teste com servidor), `instance_delete_worlds`, `instance_recreate`, `cf_blocked_list`, `cf_blocked_provide_file`, `cf_blocked_open_page` (L-06: o diálogo de arquivo e o endereço da página ficam no backend) |
| quit | `quit_force` ("Fechar mesmo assim", com uma gravação em curso), `quit_hold` (a pergunta das configs não salvas vem antes: a espera acaba sem fechar) |
| capture | `capture_changes`, `capture_apply`, `capture_discard` |
| diagnostics | `diagnostics_run`, `diagnostics_report_get`, `diagnostics_ignore` (P1) |
| console | `console_grouped` (grupos por mod ou "Só problemas" de uma sessão do Testar, com os itens dos grupos abertos até um limite), `console_grouped_lines` (linhas originais de um item ou grupo: "Copiar" e o stack trace aberto) (P1, D-09; §9.8) |
| ai | `ai_sources_list` (P1: último travamento, outras sessões), `ai_conversation_preview` (P1: texto inicial e o que a IA poderá consultar; aceita sessão ou arquivo escolhido pelo diálogo nativo), `ai_conversation_start` (P1, com as permissões escolhidas), `ai_conversation_send` (P1), `ai_conversations_list`, `ai_conversation_get`, `ai_conversation_delete` (P1), `ai_proposal_apply`, `ai_proposal_discard` (P1) |
| graph | `graph_dependents` (P0: transitivos), `graph_why_in_pack` (P0), `graph_orphans` (P0), `graph_focus` (P1: nós e ligações em volta de um item) |
| xray | `xray_mod` (P1: inventário e sobreposições de um mod), `xray_overlaps` (P1: todas as sobreposições do pack) |
| health | `health_get` (P1: nota, faixa e o que tirou pontos), `crashes_list` (P0: travamentos agrupados por assinatura), `crash_get` (P0) |
| bisect | `bisect_plan` (P1: estimativa, sempre ligados, desligados), `bisect_start`, `bisect_pause`, `bisect_resume`, `bisect_cancel`, `bisect_answer` (modo assistido), `bisect_get` (P1) |
| perf | eventos de amostra pelo canal do teste; `perf_report_get` (P1: tempos por mod e resumo do spark de uma sessão), `perf_open_spark_viewer` (P1: abre o arquivo local no navegador) |
| profiles | `test_profiles_list`, `test_profile_save`, `test_profile_delete`, `test_profile_select` (P1) |
| server | `server_plan` (P1: memória, mods de fora, EULA), `server_start`, `server_command`, `server_stop` (P1), `eula_status`, `eula_accept`, `eula_revoke` (P1) |
| discover | `discover_home` (P0: populares, atualizados, categorias; P1: kits), `discover_categories` (P0), `modpack_contents` (P1), `kits_list` (P1), `initial_mods_plan` (P0) |
| import | `import_detect` (P1), `import_plan` (P1: o que vira referência, arquivo local, revisão e lixo), `import_run` (P1) |
| scripts | `scripts_info` (P1: KubeJS/CraftTweaker e versão), `scripts_snippets`, `scripts_ids` (P1: IDs dos jars, e do servidor web com o jogo aberto), `scripts_errors` (P1), `scripts_reload` (P1), `scripts_open_vscode` (P1) |
| versioning | `versions_status`, `version_suggest`, `version_save` (com "versão final" opcional), `version_mark_final`, `version_unmark_final`, `history_list`, `history_diff`, `history_restore`, `safety_points_list` (P1), `safety_point_restore` (P1) |
| github | `github_status` (repositório, visibilidade, versão publicada, link do pack), `github_setup` (criar público/privado ou vincular existente), `publish_plan` (avisos e notas da versão), `publish_run` (devolve o id da Release), `publish_prism_instance` (P1, E-04: gera a instância pronta da versão publicada e anexa à Release) |
| export | `export_preview`, `export_run` (com versão salva opcional, P1; formato pacote para servidor com a variante, P1; formato instância pronta para o Prism, P1, §12.3) |
| java | `java_runtimes_list` (com os packs que usam cada um e o motivo), `java_runtime_remove`, `java_runtimes_check_updates`, `java_choice` (Java automático de um pack, com motivo) |
| security (1.2) | `security_scan` (todos os arquivos ou uma lista; canal de progresso), `security_report_get`, `security_trust` (por hash, com o nome digitado), `security_replace_with_official` |
| maintenance (1.2) | `maintenance_check` (com ou sem cache), `maintenance_report_get`, `replacements_find` (item), `item_replace_plan`, `item_replace_apply` |
| player reports (1.2) | `player_report_from_link`, `player_report_from_files` (diálogo nativo), `player_report_from_text`, `player_reports_list`, `player_report_get`, `player_report_delete` |
| annotations (1.2) | `annotations_get`, `annotation_set_note`, `groups_create`, `groups_rename`, `groups_delete`, `items_set_groups` |
| duplicates (1.2) | `duplicates_report_get` |
| perf history (1.2) | `perf_history_get` (perfil; devolve versões, medianas, exclusões e o veredito "mais pesada") |

**Contratos já integrados (F0-05, registrados na D7).** Nomes e formas estáveis; mudanças são de contrato:
- `app_info` → `AppInfo { version, commit: Option<String>, platform: "windows" | "linux" | "other", debugBuild }`. `platform` é o que a F0-04 confere (WebView2 no Windows); `debugBuild` diz se o app aceita as variáveis de desenvolvimento (ADR-0048, ADR-0053).
- `OperationKind` é **texto** (`"pack.create"`, `"test.start"`…; `specta` o exporta como `string`), para cada tarefa criar o seu tipo de operação sem mexer num enum central. `OperationSnapshot { id, kind, packId?, state, stage?, progress?, cancellable, startedAtMs, finishedAtMs?, error?, revision }` é a carga de `operation-updated` e o item de `operations_list`. `revision` cresce a cada mudança de qualquer operação do registro; o aviso sai fora da trava e a lista pode chegar depois de um aviso mais novo, então a interface fica, para cada operação, com o retrato de `revision` maior (`apps/desktop/src/app/tasks/operations.ts`).
- `settings_update` recebe `SettingsPatch` (campos opcionais; campo ausente = não muda; campo desconhecido = erro): `playerName` (3 a 16 caracteres, letras sem acento, números e `_`), `logLevel`, `configDiffBeforeSave`, `showPrereleaseVersions`, `updateCheckIntervalHours` (0 a 720), `testMemory` (512 a 65536 MB quando fixa). `secretsBackend` muda só por `secrets_backend_set`, `packsDir` só por `settings_choose_packs_dir` e `eulaAcceptedAt` só pelos comandos da EULA. O `settings.json` preserva campos desconhecidos (de uma versão mais nova) ao gravar.
- `loader_version_set` → `LoaderVersionSet { changed, check: LoaderCheck | null }`. Gravada a versão, o comando deu certo: se a releitura do pack ou a conferência dos itens falhar depois, `check` vem `null` e o motivo fica no registro. A interface avisa que os mods não foram conferidos, nunca que está tudo certo.
- `secrets_test` devolve `SecretTestResult`: `{ status: "valid" }` ou `{ status: "notTestable" }` (ainda não há testador para aquela chave); chave recusada é erro do domínio da API (ex.: `curseforge.KEY_INVALID`). Os testadores são registrados por chave em `SecretTesters` pelas tarefas das APIs (P1-04, V-03, D-04).
- `apps/desktop/src-tauri/src/events.rs` guarda os eventos globais (descobertos pelo `build.rs`, §4.1; um evento novo pode também ficar no `commands/<domínio>.rs`) e as variantes de `OperationEvent` (**só acréscimo**) e para as variantes de `OperationEvent` (as da §4.3 que ainda não existem entram com as tarefas donas).

### 4.2 Eventos globais

Emitidos com `app.emit` para quem estiver ouvindo; tipados com `tauri-specta` (`#[derive(Event)]`):

| Evento | Carga | Uso |
|---|---|---|
| `pack-changed` | `{ packId, areas: ("inventory" \| "configs" \| "meta" \| "history")[], external }` | Invalida queries do TanStack Query. Emitido após qualquer escrita do Warden e após mudança externa detectada (P1); `external` vale `true` só no segundo caso e faz a interface avisar o usuário. |
| `operation-updated` | `OperationSnapshot` | Painel Tarefas (T22). |
| `game-state` | `{ packId, state: "preparing" \| "running" \| "bisecting" \| "exited", sessionId, profile }` | Cabeçalho do pack ("Buscando o culpado: ver progresso" no estado `bisecting`), bloqueio de "um jogo por vez" (a busca do culpado e o servidor local contam como jogo). |
| `quit-waiting` | `{ phase: "stopping" \| "writing" \| "overdue" \| "done" }` | Pediram para fechar o Warden com uma gravação ou tarefa em curso (ADR-0122): a interface mostra a situação e, em `overdue`, pergunta se é para fechar mesmo assim. |
| `server-state` | `{ packId, phase: "preparing" \| "starting" \| "ready" \| "stopping" \| "exited", port, startedAtMs, readyMs, serverOnly }` | Tela do teste com servidor (T27) e editor de scripts (T26); `serverOnly` diz que é "Só o servidor", sem o jogo. |
| `ai-conversation-updated` | `{ packId, conversationId }` | Lista de conversas e a conversa aberta. |
| `manual-downloads-changed` | `{ packId }` | A lista de downloads manuais da CurseForge do teste mudou (T20, L-06): a tela do teste relê `cf_blocked_list`. |

### 4.3 Canais por operação

`tauri::ipc::Channel<OperationEvent>` passado ao comando:

```rust
#[derive(Serialize, specta::Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum OperationEvent {
    Started { operation_id: OperationId, kind: OperationKind },
    Stage { stage: StageId, label_key: String },           // ex.: "test.stage.prepareMinecraft"
    Progress { current: u64, total: Option<u64>, unit: ProgressUnit },
    Log { lines: Vec<LogLine> },                             // console do jogo, saída do packwiz (lotes)
    PerfSample { rss_mb: u32, heap_used_mb: Option<u32>, heap_max_mb: Option<u32>,
                 gc_count: Option<u32>, gc_ms: Option<u32> },  // a cada 1 s durante o teste (§7.7)
    Round { index: u32, total_estimate: (u32, u32), enabled: u32, suspects: u32,
            result: Option<RoundResult> },                   // busca do culpado (§9.7)
    ToolCall { conversation_id: Ulid, sent_bytes: u64, label_key: String },  // IA (§9.5)
    Warning { error: AppError },
    Finished,                                                // o resultado vem no retorno do comando
}
```

O console do jogo usa o mesmo canal (`Log`). O backend agrega linhas em lotes de até 50 ms para não inundar o IPC. Com servidor local, as linhas levam a origem (`source: game | server`) e a interface filtra pelo seletor "Mostrando".

## 5. Modelo de erros

- Cada crate define seu `enum Error` com `thiserror` e implementa `warden_core::DomainError`, que expõe `code()`, `params()`, `detail()` e `retryable()`.
- Cada crate define também o seu `enum <Domínio>ErrorCode` (`#[serde(rename_all = "SCREAMING_SNAKE_CASE")]`, `specta::Type`). O código é estável: renomear um código é mudança de contrato.
- `warden-app` compõe tudo em `AppError`:

```rust
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,                    // { domain: "packwiz", code: "REFRESH_FAILED" }
    pub params: BTreeMap<String, String>,   // valores para a frase traduzida (nome do mod, versão…)
    pub detail: Option<String>,             // evidência técnica: saída do packwiz, status HTTP, caminho
    pub retryable: bool,
    pub operation_id: Option<OperationId>,
}

#[derive(Debug, Serialize, specta::Type)]
#[serde(tag = "domain", content = "code", rename_all = "camelCase")]
pub enum ErrorCode {
    App(AppErrorCode), Core(CoreErrorCode), Packwiz(PackwizErrorCode), PackwizCli(PackwizCliErrorCode),
    Project(ProjectErrorCode), Jarmeta(JarmetaErrorCode),
    Modrinth(ModrinthErrorCode), Curseforge(CurseforgeErrorCode), Catalog(CatalogErrorCode),
    Configs(ConfigsErrorCode), Java(JavaErrorCode), Launcher(LauncherErrorCode),
    Instance(InstanceErrorCode), Diagnostics(DiagnosticsErrorCode), Ai(AiErrorCode),
    Versioning(VersioningErrorCode), Export(ExportErrorCode), Secrets(SecretsErrorCode),
    Http(HttpErrorCode),
    // D4
    Mixin(MixinErrorCode), Bisect(BisectErrorCode), Server(ServerErrorCode), Perf(PerfErrorCode),
    Discovery(DiscoveryErrorCode), Import(ImportErrorCode), Scripts(ScriptsErrorCode),
    // D5 (Warden 1.2), acrescentado pela W-01
    Security(SecurityErrorCode),
}
```

- Códigos já integrados (F0-05): `app` = `INTERNAL`, `OPERATION_NOT_FOUND`, `OPERATION_NOT_CANCELLABLE`, `SETTINGS_INVALID` (`params.field` diz qual), `SETTINGS_NEWER_VERSION` (o `settings.json` é de uma versão mais nova e não é alterado); `secrets` = `INTERNAL`, `INVALID_VALUE`, `NOT_CONFIGURED`, `VAULT_UNAVAILABLE`, `VAULT_FAILED`, `ENV_FILE_UNREADABLE`, `VERIFY_FAILED`, `BACKEND_SWITCH_FAILED`.
- `CoreErrorCode` (de `warden-core`) reúne o que é comum a todos: `CANCELLED`, `TIMEOUT`, `IO`, `PATH_OUTSIDE_ROOT`, `NETWORK_UNAVAILABLE`. `PACK_CHANGED_EXTERNALLY` e `PACK_CHANGED_MEANWHILE` (algo que a operação usou mudou durante as consultas dela, ADR-0078) pertencem a `Project`.
- A F0-05 cria todos os domínios acima, exceto o `Security` da 1.2 (acrescentado pela W-01), já com um código `INTERNAL` (os domínios da D4 também, para que as tarefas novas só acrescentem códigos); tarefas posteriores só acrescentam códigos no enum da própria crate e as frases no arquivo `apps/desktop/src/i18n/errors/<domínio>.ts`, tipado como `Record<<Domínio>ErrorCode, string>` (o TypeScript falha se faltar tradução).
- Frontend: `ErrorPanel` mostra a frase traduzida, a sugestão de ação, e "Detalhes técnicos" com `domain.code`, `detail` e `operationId`, com botão Copiar.
- `detail` nunca contém segredo (§14) e é truncado em 16 KB.
- `INTERNAL` existe para bugs: todo `INTERNAL` visto em teste ou uso vira tarefa para criar um código específico.

## 6. Pack e packwiz

### 6.1 Divisão de responsabilidades (integração híbrida, ADR-0006)

| Operação | Quem faz |
|---|---|
| Ler `pack.toml`, `index.toml`, `*.pw.toml` | Warden (`warden-packwiz`), sempre do disco. |
| Criar `pack.toml` | Warden (catálogo próprio de versões; contorna o bug do `packwiz init` com Forge antigo, R3 §1.5.1), seguido de `packwiz refresh`. |
| Adicionar do Modrinth / da CurseForge pela busca | Warden escreve o `.pw.toml` com os dados da API (versão escolhida pelo usuário, arquivo `primary`, hash `sha512` no Modrinth; `sha1` e `mode = "metadata:curseforge"` na CurseForge), depois `refresh`. |
| Adicionar da CurseForge por link | Link de **arquivo**: `packwiz curseforge add <url>`. Link de **projeto**: o Warden mostra a pré-visualização com seletor de versão (padrão: a mais nova compatível do canal configurado) e chama `packwiz curseforge add --addon-id <projeto> --file-id <arquivo>`, para o packwiz nunca escolher a versão sozinho. Em ambos os casos o comando roda numa **cópia de staging** do pack, só com o que ele lê (`pack.toml`, o índice e os metafiles do índice; o pack inteiro se o Warden não entender um dos dois primeiros), com stdin respondendo `n` à pergunta de dependências; o Warden lê o `.pw.toml` gerado e o importa pelo caminho normal de escrita (colisão de nomes, lado, deduplicação, dependências pela API). Nunca roda direto na pasta do pack (o packwiz sobrescreve arquivos em silêncio, R3 §1.7). |
| Link direto | Warden baixa, calcula `sha256` e escreve o `.pw.toml` como o `packwiz url add` escreveria. |
| Arquivo local | Warden copia o arquivo para a pasta do tipo e roda `refresh`. |
| Remover | Warden apaga o `.pw.toml`/arquivo e roda `refresh`; o arquivo que a pessoa colocou e que nenhuma versão salva guarda como está vai para a Lixeira do sistema (§11, ADR-0081) (não usa `packwiz remove`: nome ambíguo e não determinístico, R4 §2.3). `items_remove_plan` diz em `recovery` como cada item volta: `history`, `trash` ou `addAgain`. |
| Lado, opcional, fixar, atualizar | Warden edita/escreve o `.pw.toml` e roda `refresh`. |
| `preserve` | Warden edita a entrada no `index.toml` e roda `refresh` (o packwiz mantém o campo e recalcula o hash do índice no `pack.toml`). |
| `[options]` (`acceptable-game-versions`, `datapack-folder`…) | Warden escreve na tabela `[options]` do `pack.toml` (único lugar que o packwiz lê, R4 §2.3). |
| Validação | `packwiz refresh` numa cópia de staging; o pack é válido se o resultado for idêntico ao original (zero diferença). |
| Exportação nativa | Staging + `packwiz refresh --build` + cópia só dos arquivos indexados (§12). |
| `.mrpack` e zip da CurseForge (P1, v1) | `packwiz modrinth export` / `packwiz curseforge export` em staging, com validação do arquivo gerado. |
| Instância pronta para o Prism (P1, D7) | Warden (gerador próprio de `.mrpack` sobre a mesma staging, §12.3): o `packwiz modrinth export` embute os mods da CurseForge como jars, e aqui eles vão como endereço de download. |
| **Nunca usados** | `init`, `modrinth add`, `curseforge add` por busca ou com `-y`, `update`, `migrate`, `serve`, `remove`, `pin`/`unpin`, `curseforge detect`, `curseforge import`. |

Equivalência obrigatória: para cada tipo de `.pw.toml` que o Warden escreve, existe teste dourado comparando com o arquivo que o packwiz real escreve para o mesmo item (fixtures em `crates/warden-packwiz/tests/fixtures/packwiz-output/`, geradas por `cargo xtask fixtures-packwiz` e versionadas com `-text`).

### 6.2 Regras do formato

- **Escrita de arquivo novo:** mesma ordem de chaves e mesmo estilo do packwiz (sem indentação, `[update]` seguido de `[update.<fonte>]`, aspas duplas), para que um `refresh` posterior não gere diferença.
- **Edição de arquivo existente:** `toml_edit`, alterando só a chave tocada.
- **Sem comentários** nos arquivos que o packwiz reescreve (`pack.toml`, `index.toml`): o `refresh` os apaga (issue #167). Metadados do Warden vão para `.warden/`.
- **Nomes únicos:** o nome base do `.pw.toml` é único no pack inteiro (o `FindMod` do packwiz é não determinístico com nomes repetidos). Padrão `<slug>.pw.toml`; se existir outro projeto com o mesmo nome base, `<slug>-<fonte>.pw.toml`, depois `-2`, `-3`.
- **Sem subpastas em `filename`** e sem `alias` (issues #52 e #228). Sem links simbólicos na pasta do pack (#191).
- **Pastas:** mods em `mods/`, resource packs em `resourcepacks/`, shaders em `shaderpacks/`. O inventário classifica pelo diretório do arquivo e respeita a opção `meta-folder`/`mods-folder` se existir.
- **Lado a partir do Modrinth** (corrige o caso vazio do packwiz, R3 §1.7):

| `environment` (Modrinth) | `side` gravado | Observação na interface |
|---|---|---|
| `client_only`, `singleplayer_only` | `client` | — |
| `dedicated_server_only` | `server` | — |
| `client_and_server`, `server_only`, `client_or_server_prefers_both`, `client_only_server_optional`, `server_only_client_optional` | `both` | — |
| `client_or_server` | `both` | "Funciona em qualquer um dos lados" |
| `unknown` ou ausente | `both` | "Lado desconhecido — confira" |

- **Lado a partir do jar** (local, link, CurseForge): Fabric `environment: "client"` → sugere `client`; Forge `clientSideOnly = true` ou `displayTest = "IGNORE_ALL_VERSION"` → sugere `client`. Sugestão aparece no diálogo de adição; o padrão é `both`.
- **Hashes:** índice em `sha256`; download Modrinth `sha512`; CurseForge `sha1` (ou `md5`/`murmur2` quando a API não der `sha1`); link direto `sha256`.
- **Loaders compatíveis (estritos, ADR-0061):** ao adicionar, atualizar e trocar de versão, o mod tem de ser para a versão do Minecraft e para o loader do pack (a versão do loader não importa), e entra a versão mais nova que atende às duas condições. Pack NeoForge aceita mods `neoforge`; mods `forge` só no NeoForge 1.20.1, e depois dos `neoforge`. Pack Forge aceita `forge`; Fabric, `fabric`; Quilt, `quilt` e `fabric`. As candidatas são ordenadas pela posição do loader nessa lista e, no mesmo loader, pela data (a mais nova primeiro); um arquivo com as tags `forge` e `neoforge` conta como `neoforge`. Sem versão para o Minecraft e o loader do pack, o mod vai para "Sem versão compatível": nunca entra o de outro loader. A lista do packwiz (`compatible_loaders`, que aceita `forge` em qualquer NeoForge) fica só para paridade com o binário. No diagnóstico, um mod marcado só como `forge` na API num NeoForge ≥ 1.20.2 é **erro** (`E_LOADER`), como o jar sem `META-INF/neoforge.mods.toml` na passagem completa; os dois viram um achado só, com as correções "Trocar pela versão certa" e "Remover". Packs com mais de um loader não são abertos.

### 6.3 Sidecar do packwiz (ADR-0007)

- Código: `packwiz/packwiz` (MIT) no commit registrado em `third_party/packwiz/COMMIT` (inicialmente o `ef87d96` analisado em R3; a F0-03 grava o hash completo).
- **Política (ADR-0049, decisão D37):** cópia fixa + patches nossos. Todo defeito do packwiz que o Warden encontrar vira registro em `third_party/packwiz/`: contorno documentado na seção "Cuidado ao chamar o packwiz" do `README.md` da pasta (e aqui), ou patch novo e mínimo com teste que falha sem ele.
- Patches em `third_party/packwiz/patches/`, aplicados em ordem:
  - `0001-chave-curseforge-em-tempo-de-execucao.patch`: em `curseforge/request.go`, a chave passa a vir da variável de ambiente `WARDEN_CURSEFORGE_API_KEY`; sem ela (ou só com espaços), toda requisição à CurseForge falha antes de sair da máquina com uma mensagem que **começa por `WARDEN_CURSEFORGE_API_KEY ausente`** (constante `MISSING_KEY_MESSAGE` do `xtask/src/packwiz.rs`), e é por esse começo que a `warden-packwiz-cli` reconhece a falta da chave (`CURSEFORGE_KEY_MISSING`). **Remove o uso da chave embutida do packwiz** (pedido explícito do autor do packwiz a projetos derivados; R3 §1.12).
- Build (`cargo xtask build-packwiz`, chamado também pelo `cargo xtask setup`): clona o commit (clone raso, cache por worktree), aplica os patches, compila com `CGO_ENABLED=0 go build -trimpath -ldflags "-s -w"` para `x86_64-unknown-linux-gnu` e `x86_64-pc-windows-msvc` (via `GOOS=windows GOARCH=amd64`), grava em `apps/desktop/src-tauri/binaries/packwiz-<triplo>[.exe]` e registra o commit em `binaries/packwiz.commit`. Requer Go ≥ 1.24. Desde a F0-03, **todo worktree e a CI precisam do sidecar antes do `cargo xtask check`** (`cargo xtask setup` ou `cargo xtask build-packwiz`); o primeiro build precisa de rede (packwiz e módulos Go), e o `xtask` e a CI tentam de novo quando o GitHub ou o proxy do Go não respondem (F0-02). Detalhes em `third_party/packwiz/README.md`.
- Empacotamento: `bundle.externalBin: ["binaries/packwiz"]` no `tauri.conf.json`. O Tauri copia o binário para junto do executável sem o sufixo do triplo.
- Execução: pelo Rust com `tokio::process::Command` (sem o plugin `shell`, que não é exposto à interface). Localização: variável `WARDEN_PACKWIZ_BIN` (testes) ou a pasta do executável.
- Toda chamada:
  - `--pack-file pack.toml` **relativo**, com o diretório de trabalho = pasta do pack (ou da cópia de staging); `--cache <cache>/packwiz`, `--config <dados>/packwiz/packwiz.toml` (arquivo vazio criado pelo Warden, isolando de configurações globais do usuário). Motivo (achado da F0-03 e da P1-01, defeito do packwiz original, ADR-0049): com `--pack-file` absoluto, o packwiz deixa de aplicar os padrões ancorados do `.packwizignore` (`/local/`…) e todo `add` falha depois de gravar o metadado da primeira dependência (`Rel: can't make mods\<nome>.pw.toml relative to …`), deixando um `.pw.toml` fora do índice, a menos que `--meta-folder-base` também seja absoluto. Se um caminho absoluto for inevitável, passe `--meta-folder-base` com a pasta absoluta do pack;
  - ambiente limpo (só `PATH`, `SYSTEMROOT`, `TEMP`, `TMP`, `HOME`/`USERPROFILE`, `LOCALAPPDATA`, `APPDATA`); `WARDEN_CURSEFORGE_API_KEY` só nos comandos que precisam;
  - stdin fechado (ou com as respostas definidas, no `curseforge add`);
  - Windows: `CREATE_NO_WINDOW`;
  - tempo-limite: `refresh` 120 s; `curseforge add` 120 s; exportações 600 s; cancelável;
  - saída lida em bytes, cortada em linhas completas, decodificada como UTF-8 com substituição, sem sequências ANSI e sem linhas de barra de progresso; vai para o log em nível `debug` e as últimas 200 linhas viram `detail` em caso de erro.
- Sucesso = código 0 **e** pós-condição verificada relendo os arquivos (o packwiz escreve erros no stdout e às vezes sai com 0 em falhas, R3 §1.4).
- Versão do packwiz exibida em Sobre: commit lido de `binaries/packwiz.commit`, embutido no build.

### 6.4 Higiene e arquivos de controle

Arquivos criados no pack pelo Warden:

`.gitattributes`
```gitattributes
* -text
```

`.packwizignore` (o packwiz já ignora `.git/**`, `.gitattributes`, `.gitignore`, `.DS_Store`, `/*.zip`, `*.mrpack`, `packwiz.exe`, `packwiz`). Pastas de dados de execução são **ancoradas na raiz** (`/logs/`, não `logs/`), porque na semântica gitignore um padrão sem `/` inicial casa em qualquer profundidade e excluiria conteúdo legítimo como `kubejs/assets/` ou `config/<mod>/debug/`:
```gitignore
# Gerado pelo Warden. Nada abaixo deve chegar a quem joga o pack.
# Bloco obrigatório (o Warden sempre garante estas linhas):
/.warden/
/CHANGELOG.md
/README.md
*.warden-tmp
# Dados de execução do jogo e do launcher:
/logs/
/crash-reports/
/saves/
/screenshots/
/debug/
/stats/
/natives/
/libraries/
/versions/
/assets/
/resources/
/.mixin.out/
/.fabric/
/.quilt/
/.cache/
/mods/.connector/
/modernfix/
/journeymap/data/
/XaeroWaypoints/
/XaeroWorldMap/
/xaero/
/kubejs/probe/
/kubejs/exported/
# Segredos e arquivos de ferramentas (decisão D21; R5A §2.1, R5B §11):
/kubejs/config/web_server.json
/.probe/
/.vscode/
/local/kubejs/
/config/spark/*.sparkprofile
/config/spark/*.sparkheap
/config/spark/tmp*
# Só para o pacote para servidor (§12.1); nunca vai para o jogador:
/server-overrides/
/usercache.json
/usernamecache.json
/launcher_profiles*.json
/servers.dat_old
/command_history.txt
/packwiz.json
/packwiz-installer*.jar
/.packwiz.toml
# Em qualquer profundidade:
jsconfig.json
*.log
*.log.gz
hs_err_pid*.log
replay_pid*.log
*.heapdump
Thumbs.db
desktop.ini
*.tmp
*.bak
*.old
*.disabled
```

Por que lista de bloqueio e não lista de permissão (`/*` + `!/config/`…, como Craftoria, R1 §1.A): packs usam pastas de mods variadas (`kubejs/`, `openloader/`, `paxi/`, `global_packs/`, `schematics/`…); numa lista de permissão, uma pasta nova seria excluída em silêncio. Aqui ela entra no índice e a verificação de higiene (abaixo) aponta qualquer item desconhecido na raiz para o usuário decidir. `local/` não é ignorada por padrão (alguns packs, como o ATM10, a usam como conteúdo); a higiene a sinaliza para revisão.

`.gitignore`: os mesmos padrões, **exceto** `/.warden/`, `/CHANGELOG.md`, `/README.md` e `/server-overrides/` (que são versionados).

O token do servidor web do KubeJS 7 (`kubejs/config/web_server.json`) é aleatório e a varredura de segredos por padrão (§11.1) não o reconheceria; por isso ele fica ignorado no pack e na captura, e a publicação recusa o arquivo pelo nome se ele aparecer no índice por qualquer motivo.

**Bloco obrigatório:** antes de qualquer `packwiz refresh`, a `PackTransaction` confere que o `.packwizignore` contém as quatro linhas do bloco obrigatório e, se faltar alguma, acrescenta (avisando na interface). Isso vale também para packs importados cujo usuário recusou os arquivos de controle padrão: o resto do `.packwizignore` dele é respeitado, mas `.warden/` e `CHANGELOG.md` nunca entram no índice.

**Codificação dos arquivos de ignorar:** o Warden lê o `.packwizignore` e o `.gitignore` como o packwiz e o git, sem exigir UTF-8 (um editor antigo do Windows grava em Windows-1252). O texto convertido serve só para avaliar as regras: quem completa o arquivo acrescenta linhas aos **bytes originais** e nunca regrava o texto convertido (`warden_packwiz::ignore_text` e `appended_lines`). Em UTF-16 nenhuma regra valeria: o `.packwizignore` é recusado com um erro que diz o arquivo e a codificação, e o `.gitignore` e o `.gitattributes` ficam como estão, sem impedir abrir o pack.

Verificação de higiene (`pack_hygiene_scan`): procura entradas do índice e arquivos na pasta que casam com os padrões acima ou com as regras extras abaixo, e devolve itens com motivo:
- itens na raiz que não sejam `pack.toml`, `index.toml`, `options.txt`, `optionsof.txt`, `optionsshaders.txt`, `servers.dat`, arquivos de controle ou pastas de conteúdo conhecidas (`mods/`, `resourcepacks/`, `shaderpacks/`, `config/`, `defaultconfigs/`, `kubejs/`, `scripts/`, `datapacks/`, `openloader/`, `global_packs/`, `paxi/`, `server-overrides/`) — inclusive `local/`;
- arquivos de ferramentas e segredos listados no bloco "Segredos e arquivos de ferramentas" acima, mesmo que estejam fora do índice;
- arquivos acima de 20 MB que não sejam jars de mods;
- pastas desconhecidas (fora da lista acima) com mais de 1.000 arquivos (sinal de cache).

A correção (`pack_hygiene_fix`) cria ponto de segurança, tira da pasta os itens escolhidos, acrescenta padrões faltantes ao `.packwizignore`/`.gitignore` e roda `refresh`. Nada some de vez (ADR-0081): os arquivos que o ponto de segurança guarda são apagados pela `PackTransaction`; os que ele não guarda (os que o `.gitignore` exclui, como mundos, capturas de tela e `*.disabled`) vão para a **Lixeira do sistema** depois da transação, seguidos de outro `refresh`. O que a Lixeira recusa fica no disco, e o comando devolve `TRASH_FAILED` com o caminho; repetir a mesma lista vale, porque o que já saiu do disco não conta como erro. De um atalho (link simbólico ou junção) sai só o próprio atalho, antes do ponto de segurança e da transação; o destino nunca é tocado e o atalho não volta pelo Histórico nem pela Lixeira.

### 6.5 Transação de escrita no pack

Toda mutação do pack segue o mesmo caminho (`warden-project::PackTransaction`):

1. Adquire a trava de escrita do pack (§15) e garante o bloco obrigatório do `.packwizignore` (§6.4).
2. Relê do disco os arquivos que vai alterar e confere que não mudaram desde que a operação foi planejada (hash); se mudaram, aborta com `PACK_CHANGED_EXTERNALLY`.
3. Guarda em memória (ou em `cache/tmp/<operação>/`, nunca no pack) o conteúdo anterior de cada arquivo tocado, numa cópia só. A exceção é o arquivo acima de 1 MiB que vai ser apagado: o plano guarda o tamanho e a data (é por eles que o item 2 vê se mudou) e a gravação o renomeia para um vizinho `.warden-delete-<pid>-<n>.warden-tmp`, fora do índice, apagado só depois do `refresh`.
4. Escreve cada arquivo de forma atômica: `<nome>.warden-tmp` na mesma pasta → `fsync` → renomeia sobre o destino (no Windows, a renomeação e a remoção toleram por instantes um arquivo aberto por outro programa; §15, "Arquivos abertos no Windows").
5. Roda `packwiz refresh` e relê `index.toml`/`pack.toml`, conferindo que os arquivos esperados estão indexados.
6. Em qualquer falha: restaura o conteúdo anterior, roda `refresh` de novo e devolve o erro original. A falha do packwiz chega à interface com o código, os parâmetros e o "vale tentar de novo" dela (`packwizCli`, ou `core` no cancelamento, no tempo esgotado e na falha de disco), e as últimas linhas da saída ficam nos detalhes técnicos; a conversão é uma só, em `AppError::from_domain`. Se algum arquivo não puder ser restaurado (outro programa o mantém aberto), os demais voltam mesmo assim, o motivo vai para o registro do app e o detalhe do erro começa com "não foi possível desfazer:" e os caminhos relativos ao pack que não voltaram; do arquivo grande que ficou renomeado (item 3), diz também em qual temporário o conteúdo está. Se algo ficou sem restaurar, o cancelamento sai como `project.INTERNAL`, e não como `CANCELLED`, que várias telas não mostram.
7. Libera a trava e emite `pack-changed`.

Quem adiciona um item (`add_apply`, `add_local_apply`, os mods iniciais e a proposta da IA) confere **antes** do item 4 se alguma regra do `.packwizignore` deixaria o arquivo novo fora do índice. Se deixaria, nada é gravado e o erro é `INVALID_INPUT` com `reason` `ignored`, o nome do item em `name` e a linha culpada em `rule`. A conferência não fica na transação porque há configs e arquivos de controle excluídos de propósito.

Sobras `*.warden-tmp` (encerramento à força) são apagadas em dois momentos: ao importar a pasta (nela toda, menos no `.git`) e antes de salvar uma config (só na pasta do arquivo). Abrir um pack que já está na lista não apaga nada. A exceção é a pasta de preparação de uma restauração (`.warden-restore-*.warden-tmp`), que só sai na próxima restauração que der certo (§11).

A limpeza também nunca apaga um `.warden-delete-*.warden-tmp` (item 3): quando o arquivo grande não voltou ao lugar, ele é a única cópia. O nome não diz de onde o conteúdo veio, e a mesma sobra aparece quando a exclusão deu certo e só o descarte final falhou; por isso o Warden também não o devolve sozinho. Ele fica no disco, fora do índice, até o usuário decidir.

Exceções (ADR-0081): no Limpar e no Remover, o que o Histórico não guarda vai para a Lixeira do sistema depois da transação; no Limpar, os atalhos saem antes dela e as pastas que ficaram vazias são removidas depois, com `remove_dir`. Nada disso entra na reversão do item 6.

## 7. Launcher e Java

### 7.1 Interface do motor (ADR-0010)

A escolha do motor (biblioteca do Modrinth App `app-lib`/theseus ou `portablemc`) sai do spike S1. O resto do Warden só conhece esta interface, definida em `warden-launcher` (forma final ajustada pela L-02 com base no resultado do S1):

```rust
pub struct GameSpec {
    pub minecraft: MinecraftVersionId,          // ex.: "1.20.1", "26.3"
    pub loader: LoaderSpec,                      // Vanilla | Fabric { version } | Forge { version } | NeoForge { version }
}                                                // a versão do loader é sempre a exata do pack.toml (D7)

pub struct LaunchOptions {
    pub game_dir: PathBuf,                       // instances/<id>/minecraft (ou bisect/, ou a temporária)
    pub java: JavaRuntime,                       // escolhido por warden-java
    pub memory_mb: u32,
    pub extra_jvm_args: Vec<String>,             // já validados
    pub system_props: Vec<(String, String)>,     // D4: -Dfml.queryResult=confirm, -Dfabric.noGui, log TRACE no perfil de desempenho
    pub quick_play: Option<QuickPlay>,           // D4: Singleplayer { world } (1.20+) | Multiplayer { host, port } (§7.8)
    pub player: OfflineProfile,
}

#[async_trait::async_trait]
pub trait LauncherEngine: Send + Sync {
    /// Instala (idempotente) versão, bibliotecas, assets e loader no armazenamento compartilhado.
    async fn install(&self, spec: &GameSpec, java: &JavaRuntime,
                     progress: &dyn ProgressSink, cancel: &CancellationToken)
                     -> Result<InstalledGame, LauncherError>;
    /// Monta a linha de comando final (programa, argumentos, ambiente, diretório).
    fn command(&self, game: &InstalledGame, opts: &LaunchOptions) -> Result<LaunchCommand, LauncherError>;
}
```

- **O Warden inicia e supervisiona o processo** (não o motor): isso garante captura de logs, codificação, encerramento da árvore e classificação de saída iguais para qualquer motor. Se o S1 mostrar que um motor só sabe iniciar o processo sozinho, o adaptador entrega os mesmos `GameEvent` (§7.4) e a interface ganha um método `spawn` — decisão registrada em ADR pela L-02.
- O armazenamento compartilhado (`shared/`) pertence ao adaptador do motor (§13). Natives ficam fora do `gameDir`.
- **Uma instalação por vez, e ela sempre termina (ADR-0110).** Cancelar responde na hora, e a instalação seguinte espera a cancelada soltar o armazenamento. Por isso o motor desiste de um servidor calado e de um processor que não termina (tempos-limite na §15), e quem foi cancelado na fila não instala nada. O JSON do loader que ficou cortado é apagado e pedido de novo.
- **O Java aberto pelo Warden não herda** `_JAVA_OPTIONS`, `JAVA_TOOL_OPTIONS` nem `JDK_JAVA_OPTIONS` do sistema (`warden_java::JAVA_ENV_OVERRIDES`): a primeira venceria a memória escolhida no Warden (ADR-0110).
- Golden tests: para cada combinação da matriz (ROADMAP L-05), a `LaunchCommand` gerada é comparada a um arquivo dourado revisado (caminhos normalizados).
- Requisitos que o motor escolhido precisa cumprir (critérios do S1): Forge legado (1.7.10, 1.12.2) com jar `universal`, Forge/NeoForge com processors, Fabric, regras de bibliotecas por SO, natives das três gerações, deduplicação de bibliotecas, `@argfile` quando a linha passar de ~30.000 caracteres em Java ≥ 9, progresso e cancelamento sem deixar arquivos incompletos com nome final, erros tipados, funcionamento no Windows.

**Versão exata do loader (D7, S-R5-3 §13):** o adaptador sempre passa ao motor a versão do loader gravada no `pack.toml`, nunca "estável" nem "mais nova". Sem versão fixa, o portablemc consulta o meta do loader na rede a cada abertura (no S-R5-3, duas rodadas falharam na instalação por `os error 10060` ao consultar `meta.fabricmc.net`); com ela, abrir de novo não faz requisição.

### 7.2 Perfil offline

- Nome do jogador das Configurações (`^[A-Za-z0-9_]{3,16}$`).
- UUID: MD5 de `"OfflinePlayer:" + nome`, com versão 3 e variante IETF ajustadas (sem namespace; **não** usar `Uuid::new_v3`), testado contra valores gerados pelo Java.
- `accessToken = "0"`, `user_properties = {}`, `xuid = "0"`, `clientId` = UUID fixo do Warden, `userType = "legacy"` até 1.21.8; a partir de 1.21.9 passa `--offlineDeveloperMode`.
- Nenhum contorno de autenticação (sem servidor falso, sem redirecionar hosts). Em 1.16.4/1.16.5 o botão de multiplayer fica cinza; isso é documentado, não contornado (R2 §4.5).

### 7.3 Java (ADR-0012)

`warden-java`:
- **Fonte padrão:** Adoptium Temurin JRE (8, 17, 21, 25), validado por SHA-256 da API; **alternativa:** runtime oficial da Mojang pelo `javaVersion.component`, quando falha a consulta ao Adoptium ou o download do pacote (que vem do GitHub Releases).
- **Política de seleção: o mais novo que funciona** (ADR-0029; primeira regra que se aplica): (a) Java escolhido pelo usuário em Ajustes do teste, inclusive numa versão que a tabela não conhece; (b) Forge ≤ 1.12.2 → 8; (c) Forge 1.16.5 com versão < 36.2.26 → Java 8 ≤ 8u312 (Temurin 8 da série compatível, ou aviso se não houver); (d) o major mais novo listado como compatível para a faixa de versão e o loader em `crates/warden-java/data/compatibility.toml` (dados versionados; partida = R2 §2.1: até 1.16.5 → 8; 1.17–1.20.4 → 17; 1.20.5–1.21.x → 21; 26.x → 25; uma faixa só ganha major mais novo depois de a matriz L-05 passar com ele); (e) faixa sem entrada: `javaVersion.majorVersion` do JSON da versão (16 → 17), ou 8 sem `javaVersion`. Exigências de mods (`[features] javaVersion`, `depends.java`) entram como verificação do diagnóstico (E-JAVA), não mudam a escolha sozinhas.
- **Motivo:** `java_choice` devolve `{ major, runtime, reason }`, com `reason` como código estável (`USER_CHOICE`, `FORGE_LEGACY_JAVA8`, `FORGE_1165_OLD`, `NEWEST_PROVEN_FOR_RANGE`, `NEWEST_AVAILABLE`, `FROM_VERSION_JSON`) traduzido pela interface. Ajustes do teste mostra "Por que não o Java N?" quando o escolhido não é o mais novo instalável.
- **Sempre a atualização mais recente** do major: o app confere sozinho, em segundo plano, ao abrir e de hora em hora, quando o intervalo de atualizações de Configurações venceu (0 = desligada; ADR-0121). O teste não espera por isso: abre com o Java instalado, e o novo vale no teste seguinte. A rodada automática instala o novo e só marca o antigo, que é removido na próxima abertura do Warden; o botão **Procurar atualizações do Java** remove na hora o que nenhum jogo usa. Ela cede a vez a quem precisa instalar um Java, para ao fechar o app, só vai à rede com algum Java instalado, e a falha dela vai só para os registros. A data da última verificação fica em `java-updates.json` (§13). O Java da Mojang é reserva: a verificação o troca pelo Temurin mais novo do mesmo major assim que o Adoptium responder (a escolha manual dele passa a valer para o Temurin). Um Java instalado com teto (8u312) também é reserva para um pack sem teto: ao preparar o teste, no Automático, o Warden tenta instalar a atualização mais nova, uma vez por uso do app e com espera curta pela consulta; se não der, o teste segue com o instalado.
- Instalação atômica em `shared/runtimes/<fornecedor>-<versão>-<arch>/` (baixar → verificar → extrair em temporário → renomear).
- Validação de qualquer Java executando `java -XshowSettings:properties -version` uma vez; resultado em cache por caminho + data de modificação.
- Só JVM 64 bits.

### 7.4 Processo do jogo

- Programa: `javaw.exe` no Windows, `java` no Linux. Diretório de trabalho = `gameDir`.
- `stdout` e `stderr` por pipes, lidos em tarefas separadas; linhas completas; decodificação UTF-8 com recuo para Windows-1252 (`encoding_rs`).
- Argumentos de codificação: `-Dstdout.encoding=UTF-8 -Dstderr.encoding=UTF-8` em Java ≥ 19; `-Dfile.encoding=UTF-8` só em 17/18 (em Java 8 fica desligado até ser validado com packs reais, R2 §9 item 7).
- `-XX:ErrorFile=<gameDir>/hs_err_pid%p.log`.
- Logs: parser incremental que aceita eventos XML do log4j e texto puro na mesma stream, produzindo `LogLine { ts, level, thread, logger, text, source }`.
- Configuração de log4j: segue o `logging` efetivo do perfil (XML da Mojang para vanilla/Fabric; nada para NeoForge, que usa o próprio `debug.log`; nada para os perfis do Forge que anulam `logging` com configuração própria **verificada** como segura, como 1.12.2, 1.16.5 e 1.20.1 em R2 §3.1). Nunca lançar versão ≤ 1.18 sem configuração log4j segura (R2 §1.7): onde a segurança da configuração do loader não foi verificada (ex.: Forge 1.7.10, com log4j 2.0-beta9, que não tem `nolookups`), usa-se o XML corrigido da Mojang da faixa (`client-1.7.xml`/`client-1.12.xml`). A L-02 verifica cada faixa da matriz com um teste que confirma que `${jndi:…}` não é expandido.
- Encerramento: Windows usa *Job Object* com `KILL_ON_JOB_CLOSE` (o jogo morre se o Warden fechar); "Parar jogo" encerra o job. Linux usa grupo de processos e `SIGTERM` → `SIGKILL` após 3 s. O código `unsafe` necessário fica isolado em `warden-launcher/src/process/windows.rs`, com comentário `SAFETY` em cada bloco.
- Quando o jogo sai, o que ele abriu é encerrado junto. Exceção (ADR-0151): com `SpawnOptions::keep_open_on_crash`, ligado só no "Testar como o jogador recebe", o jogo que **travou** deixa aberto o que abriu (a janela do Crash Assistant). `GameEvent::Exited` sai logo (a leitura dos pipes que a janela herdou para em 2 s); `GameHandle::closed()` espera a árvore acabar, e `GameHandle::stop()` a encerra. Fechar o Warden continua encerrando tudo.
- **Processos auxiliares:** os Javas do instalador do servidor (§7.6), do packwiz-installer do "Testar como o jogador recebe" (§8.5) e da validação do pacote para servidor (§12.1) abrem por `HelperProcess` (`warden-launcher/src/process/helper.rs`), na mesma árvore protegida: cancelar, desistir ou fechar o Warden encerra o Java e o que ele abriu. No Linux, a morte abrupta do Warden continua sem cobertura (ADR-0057).
- Classificação da saída: "Encerrado por você" se foi pedido; "Travou" se código ≠ 0, se apareceu crash report novo ou `hs_err_pid` novo; senão "Fechado normalmente".
- Sessão gravada em `instances/<id>/state/sessions/<data-hora>/` (`output.log` com tudo o que saiu dos pipes, `session.json` com resultado, duração, versão do pack e caminhos dos artefatos de crash). D4: `session.json` também guarda o hash da árvore do pack testada (commit ou árvore de trabalho), o resumo da lista de mods, o perfil do teste, o modo (normal, como o jogador recebe, perfil de desempenho, como servidor, rodada da busca), a **assinatura** do travamento (§9.6), o pico de RAM e os tempos até carregar e até entrar no mundo (§7.7). Retenção: sessões que fecharam normalmente ficam as 30 mais novas; as que travaram, até 500 MB por pack, com aviso antes de apagar.
- **Marcadores de "carregou" e "entrou no mundo"** por faixa de versão (matriz L-05, levantados no spike S-R5-3 §3 para 20 combinações, de Forge 1.7.10 a Fabric 26.3): carregou = 1.7.10 com o atlas **definitivo** (não o `16x16`); 1.8–1.12.2 com `successfully loaded` + `textures-atlas` + `Sound engine started`; 1.13+ com `blocks.png-atlas` + som, casando só o sufixo; entrou no mundo = `logged in with entity id` (igual de 1.7.10 à versão mais nova; no cliente com Quick Play em 1.20+, no servidor local antes), com `joined the game` como confirmação; servidor pronto = `Done (…)! For help, type "help"`. **Sinais de falha têm prioridade sobre os de "carregou"**: no NeoForge e no Forge modernos a tela de erro de carregamento também dispara atlas e som (`Error during pre-loading phase`, `Missing or unsupported mandatory dependencies`, `Cowardly refusing to send event … broken mod state`). Com o Java 8u51 da Mojang, o relógio do log não é confiável (horário deslocado): os tempos vêm do supervisor. O Forge 1.21.1 e 26.2 não imprimem mais `Launching target`.
- **Telas que seguram o jogo** (S-R5-3 §4): na 1.21+, a tela de boas-vindas de acessibilidade para o Quick Play até ser fechada (a instância grava `onboardAccessibility:false` no `options.txt` quando o teste entra direto no mundo (L-08; antes da linha de base da captura, §8.3, para não aparecer como mudança do teste) e em toda rodada da busca do culpado); no Forge 1.20.1, a tela de avisos de carregamento também (`showLoadWarnings = false` em `config/forge-client.toml`, só na instância da busca e da matriz L-05); no Fabric, `-Dfabric.noGui=true` faz o jogo sair com erro em vez de abrir a janela de erro.
- **Leitura de memória:** se os argumentos do teste tiverem `-XX:+PerfDisableSharedMem` ou `-XX:-UsePerfData` (comuns nas "flags do Aikar"), o Warden avisa que a memória da JVM não poderá ser lida e oferece remover (ADR-0038).

### 7.5 Forge

O instalador do Forge pede para não automatizar o download. O Warden automatiza (sem isso o requisito é inviável), baixa sempre do Maven oficial, não espelha instaladores e mostra em Sobre o crédito ao Forge com o link de apoio do próprio instalador (R2 §3.4).

### 7.6 Servidor local (ADR-0032)

`warden-server`, usado por "Testar como servidor" (T27), pela validação do pacote para servidor (§12.1) e pela busca do culpado (§9.7), sempre a pedido do usuário:

- **Pasta:** `instances/<pack-id>/server/` (separada da instância de cliente). O pack é materializado pelo mesmo algoritmo da §8.2 com o filtro inverso: entram os itens cujo lado não é `client`.
- **Instalação** (idempotente, cacheada por versão): vanilla pelo `downloads.server` do JSON da versão; Fabric pelo jar de servidor do Fabric meta (`/v2/versions/loader/<mc>/<loader>/<installer>/server/jar`); Forge e NeoForge pelo instalador oficial com `--installServer <pasta>` (Forge 1.17+ e NeoForge geram `run.bat`/`run.sh` e `*_args.txt`; Forge ≤ 1.16.5 gera um jar executável; Forge 1.7.10/1.12.2 usa o instalador legado e Java 8). O motor do launcher não instala servidor (R5B §4.2). A pasta é reaproveitada na troca de versão, então só conta como instalado o servidor da versão exata pedida: se o instalador termina sem deixar o dela, é erro, mesmo com o de outra versão na pasta. O marcador `.warden-server.json` sai antes de a pasta mudar e só volta quando a instalação termina.
- **EULA:** `eula.txt` com `eula=true` só é gravado se `settings.json` tiver o aceite (`eulaAcceptedAt`), dado pelo diálogo da T27 com o link https://aka.ms/MinecraftEULA. Revogar apaga o aceite; o próximo servidor pergunta de novo.
- **`server.properties` controlado:** `server-ip=127.0.0.1`, `server-port` = porta livre testada antes, `online-mode=false`, `white-list=false` (o jogador do teste não está na lista do pack), `enable-rcon=false`, `enable-query=false`, `enforce-secure-profile=false`, `motd` com o nome do pack; o resto vem do `server.properties` do pack, se houver, com essas chaves sempre sobrescritas.
- **Processo:** mesmo supervisor da §7.4 (Job Object, pipes, decodificação), com stdin em pipe para comandos (`reload`, `kubejs reload server_scripts`, `spark profiler …`). Pronto quando casar `Done \([\d.,]+s\)! For help, type "help"` (também aceita o sufixo ` or "?"` de versões antigas).
- **Parar:** `stop\n` no stdin; se não sair em 60 s, encerra o job. Ao fim do teste ou da rodada, o servidor sempre é parado; cancelar a busca enquanto o da rodada fecha, ou a validação do pacote enquanto o dela fecha, o encerra na hora (o mundo e a pasta são descartáveis; o resultado que já saiu continua valendo); fechar o Warden com servidor aberto pede confirmação e encerra.
- **Um por vez:** o Warden tem uma vaga só para o servidor local. Quem pede com outro aberto (a validação de um pacote, o Testar, uma rodada da busca) espera na ordem de chegada (`ServerSessions::begin`): a operação aparece como esperando outra, cancelar encerra a espera, e a trava do pack nunca fica presa nela. Só o dono da vaga (`ServerGuard`) abre o processo e muda o `server-state`; a vaga passa adiante depois de o processo sair.
- **Memória:** antes de abrir, `server_plan` compara servidor + jogo com a RAM livre (API do sistema) e devolve o aviso; nada abre sem confirmação.
- **Cliente conectado:** `QuickPlay::Multiplayer { host: "127.0.0.1", port }` (§7.8); em versões anteriores a 1.20, `--server`/`--port`.

### 7.7 Desempenho do jogo (ADR-0038)

`warden-perf`, ligado ao supervisor pela `warden-app` (`test_hooks/perf.rs`), com amostras a cada 1 s enviadas como `OperationEvent::PerfSample`:

- **RAM do processo** (P0): Windows `GetProcessMemoryInfo` (`PROCESS_MEMORY_COUNTERS_EX`: `WorkingSetSize`, `PrivateUsage`) pelo handle que o supervisor já tem, e `PeakProcessMemoryUsed` do Job Object; Linux pelo `/proc/<pid>/status`. Código `unsafe` isolado em `warden-perf/src/process/windows.rs`, com comentário `SAFETY`.
- **Tempos** (P0): do início do processo até o marcador de "carregou" e até "entrou no mundo" (§7.4), gravados na sessão e comparados com a última sessão de outra versão do pack.
- **Heap da JVM** (P1, depois do spike S-R5-2): leitor próprio do arquivo `hsperfdata` (Windows: *file mapping* nomeado `hsperfdata_<usuário>_<pid>` e o arquivo em `%TEMP%\hsperfdata_<usuário>\<pid>`, procurado por `hsperfdata_*\<pid>` para tolerar nomes com acento; Linux: `/tmp/hsperfdata_<usuário>/<pid>`). Cabeçalho `0xcafec0c0`; heap usada = soma de `sun.gc.generation.*.space.*.used` (funciona em todos os coletores). Detalhes medidos no spike S-R5-2 (`docs/spikes/S-R5-2-memoria-da-jvm.md` §5 a §8):
  - **Localização:** o nome do mapeamento é montado a partir da pasta encontrada (`<TEMP do jogo>\hsperfdata_*\<pid>` → `hsperfdata_<sufixo>_<pid>`), nunca a partir do nome do usuário; o mapeamento é fechado assim que o processo sai (senão um jogo novo com o mesmo pid cai para memória privada).
  - **Máximo da heap:** o `-Xmx` que o Warden passou; reserva pelos contadores: com `sun.gc.policy.name` igual a `Copy:MSC` ou `ParScav:MSC` (Serial, Parallel), **soma** dos `sun.gc.generation.N.maxCapacity`; nos outros (G1, ZGC, Shenandoah), o **maior** deles.
  - **Coletas** = soma de `sun.gc.collector.*.invocations` e `.time` ÷ `sun.os.hrt.frequency`, com índices que podem faltar (o ZGC não tem o 1). No **ZGC e no Shenandoah os contadores são de pausas**, não de ciclos: a interface diz "Pausas de coleta".
  - **Java 25 com Parallel ou Serial:** o contador `used` só muda nas coletas, então a memória ao vivo fica velha entre coletas; o valor logo depois de cada coleta continua certo (é o que o `W_LOW_HEAP` usa). Por isso o perfil padrão do teste fixa o G1 quando o usuário não escolhe outro coletor (L-04).
  - **Sem leitura:** `-XX:+PerfDisableSharedMem` ou `-XX:-UsePerfData` nos argumentos; OpenJ9; nome de usuário ou pasta temporária com letras fora da code page ANSI do Windows (cirílico, chinês num Windows em 1252: a JVM cai para memória privada em silêncio; acento de português funciona); mapeamento velho segurado pelo próprio Warden. De fora não dá para distinguir esses casos: a interface diz a flag quando ela está nos argumentos e, senão, "O Java deste teste não publica a memória do jogo".
  - O `hsperfdata` traz PATH, caminhos e os argumentos do jogo: só números saem dele; o buffer cru nunca é gravado nem enviado.
- **Achados de memória** (P1): `W_LOW_HEAP` quando a heap depois das coletas fica acima de 90% do máximo por mais de 60 s; `I_HEAP_OVERSIZED` quando nunca passa de 40% com mais de 8 GB configurados.
- **Tempo por mod** (P1, "Testar com perfil de desempenho"): Forge 1.12.2 lê `Bar Step: <fase> - <mod> took X.XXXs` do `debug.log`; Forge 1.7.10 lê os pares `Sending event`/`Sent event` do `fml-client-latest.log`; Forge/NeoForge modernos ligam o nível `TRACE` só neste teste (`-Dforge.logging.debugFile.level=trace`) e casam `Loading mod instance`/`Loaded mod instance` e `Firing event`/`Fired event` por thread; NeoForge também `Mod '{}' took {} to run a deferred task.`; Fabric não tem dado por mod (o resultado diz isso). No NeoForge, nunca passar config de log4j própria (some o `debug.log`, R5A §7.1).
- **spark** (P1): os `.sparkprofile`/`.sparkheap` salvos na instância são lidos com `prost` a partir dos `.proto` públicos do spark (copiados com a licença GPL-3.0 registrada em `THIRD_PARTY.md`; o app é privado, ADR-0004), agrupando os frames por jar pelo índice de pacotes (§9.6). No servidor local, "perfil de desempenho" envia `spark profiler start --timeout 60 --save-to-file` pelo stdin. "Abrir no visualizador do spark" abre o arquivo local no navegador padrão; nunca há upload.

### 7.8 Perfis do teste e Quick Play

- Perfis guardados em `packs.json`, por pack (L-08, `apps/desktop/src-tauri/src/test_profiles.rs`): `testProfiles = { active, lastId, default: { window, onLaunch }, profiles: [{ id, name, memory, java, jvmArgs, optionals, window, onLaunch }] }`, com `memory` = `{ mode: "auto" }` ou `{ mode: "fixed", mb }`, `java` = id do Java ou `null` (automático), `optionals` = caminho do `.pw.toml` → ligado (`null` = as escolhas da instância), `window` = `default` | `size { width, height }` | `fullscreen` e `onLaunch` = `menu` | `world { world }` (`null` = o mundo jogado por último). Os ids são `perfil-N` e nunca se repetem (`lastId` guarda o maior já dado; as sessões gravam o id). O "Padrão" (id `default`) não pode ser renomeado nem apagado; memória, Java e argumentos dele continuam em `testSettings` (P1-08). Campos desconhecidos são preservados. O perfil ativo vai em `game-state` (id; `null` = Padrão) para o cabeçalho; `test_start` sem perfil usa o ativo.
- **API para outras tarefas** (P1-19 converte o `instance.cfg` do Prism/MultiMC num perfil): `test_profiles::create_profile(state, pack, nome, ProfileFields)` (nome conferido por `check_name`: 1 a 40 caracteres, sem repetir outro perfil nem "Padrão"), `profiles_of`, `select_profile`, `resolve` (o perfil de um teste), `save_profiles`; na interface, os comandos `test_profiles_get`, `test_profile_create`, `test_profile_rename`, `test_profile_delete`, `test_profile_select` e `test_profiles_save`.
- **Quick Play:** a partir do 23w14a (Minecraft 1.20), `--quickPlaySingleplayer <pasta do mundo>` abre um mundo direto e `--quickPlayPath <arquivo>` faz o jogo gravar um JSON quando entra no mundo (sinal estruturado de "entrou"); `QuickPlay::Multiplayer` usa `--quickPlayMultiplayer host:port`. Antes de 1.20, só o multiplayer funciona, por `--server`/`--port` (removidos no 23w14a). O adaptador do motor converte (o portablemc já tem `set_quick_play` e a correção para versões antigas, R5B §4.1).

## 8. Instância de teste: materialização e captura

### 8.1 Pasta

`instances/<pack-id>/minecraft/` é o `gameDir`. `instances/<pack-id>/state/` guarda `manifest.json`, `baseline/`, `sessions/`, `optional-choices.json`, `personal-sync.json` (o SHA-256 de cada config pessoal na última vez que ela ficou igual à cópia guardada: `{ schemaVersion, files: { caminho → sha256 } }`; sem ele, ou ilegível, a cópia guardada volta para a instância; ADR-0067), `recreated.json` (quando a instância foi recriada com as sessões guardadas: `{ recreatedAtMs }`; as sessões de antes não contam para a marca de primeira abertura; ADR-0120), `bisect-results/` (as buscas do culpado terminadas) e, com uma busca do culpado, `bisect.json`. Nada de `state/` fica dentro do `gameDir`. **Recriar** (`instance_recreate`; ADR-0120) apaga a instância, menos `state/sessions/` e os crash reports e `hs_err_pid` que elas citam em `minecraft/`, `state/bisect-results/`, a busca terminada (`bisect.json` e os registros dela em `bisect-logs/`) e `state/optional-choices.json`; com "Manter os mundos de teste", ficam também `minecraft/saves/` e as pastas de `server/` com `level.dat`. D4: `instances/<pack-id>/bisect/` (instância da busca do culpado, recriada a cada rodada e apagada no fim; com o servidor local, também `bisect/server/`, a partir da base `bisect-base/server/`, D-13), `instances/<pack-id>/server/` (servidor local) e `cache/tmp/player-test-<ULID>/` (instância temporária do "Testar como o jogador recebe").

### 8.2 Materialização (pack → instância; ADR-0011)

Mesma semântica do packwiz-installer, implementada em Rust (`warden-instance`):

1. Ler `pack.toml` e `index.toml` do pack.
2. Para cada entrada do índice:
   - metafile: ler o `.pw.toml`; pular `side = "server"`; pular opcionais desligados na instância; destino = pasta do metafile + `filename`; origem = download (`url`; ou, em `metadata:curseforge`, URL obtida da API na hora, nunca gravada);
   - arquivo comum: origem = o próprio arquivo do pack.
3. Se a entrada tem `preserve = true` e o destino já existe, não tocar.
4. Se o hash do destino já confere com o esperado, não tocar. Num arquivo comum, o esperado é o conteúdo do arquivo do pack, não o hash do índice: uma edição feita fora do Warden, sem `packwiz refresh`, chega ao teste seguinte (e o arquivo entra em `Report.stale_index`). Tamanho e data iguais aos do `manifest.json`, no destino e no arquivo do pack, dispensam a leitura.
5. Downloads vão para `cache/downloads/` (endereçado por `sha256`, com tabela de equivalência para os outros hashes), verificados contra o hash declarado; depois copiados para a instância com gravação atômica.
6. Remover da instância os arquivos que estavam no `manifest.json` anterior e saíram do pack (só os que o Warden instalou). O arquivo que outro programa mantém aberto, depois das novas tentativas da §15, conta como falha (`FailureReason::NotRemoved`) e continua no manifesto: o teste não abre com um mod que já saiu do pack. Se só isso falhou, o erro é `instance.FILES_NOT_REMOVED`, com os nomes. No Windows, o item que só mudou de maiúsculas no nome é o mesmo arquivo: não é apagado; ele e a entrada do manifesto passam para a grafia nova. Na primeira cópia de um teste, o arquivo do pack com rastro de ter sido desmarcado como pessoal na versão 1.1.2 (`MaterializeOptions::unmarked`) sai do manifesto e fica na instância (ADR-0172).
7. Antes de sobrescrever um arquivo gerenciado que foi alterado na instância e ainda não revisado, a operação para e pede revisão (T15). Não conta como alterado o arquivo igual à versão do índice quando a última cópia também era a do índice (`packSource.staleIndex = false`): é a mudança do jogo que já foi trazida para o pack.
8. Gravar o novo `manifest.json` (`caminho → { sha256, origem, hashDoÍndice }` e, nos arquivos do próprio pack, `packSource: { size, modifiedNs, staleIndex }`, o arquivo de origem na última conferência; o campo é opcional e falta nos manifestos antigos). `unmarkedChecked: true` diz que a conferência do item 6 já foi feita nesta instância; sem o campo, ela está pendente.
9. Mods da CurseForge com download bloqueado: a operação devolve a lista para T20 e espera os arquivos.
10. **Ferramentas do jogador** (D4, ADR-0033; P1-18): a lista vem de `.warden/project.toml` (`[player-tools]`: papel → caminho do `.pw.toml`, ex.: `crash-assistant = "mods/crash-assistant.pw.toml"`; lida em `warden-instance/src/player_tools.rs`, escrita pela `warden-project`). O modo vai em `MaterializeOptions.player_tools` (`Normal`, `AsPlayer`, `Culprit { suspects }`). Na instância de teste normal, os itens marcados como "fora dos testes" (o Crash Assistant) são pulados como se fossem opcionais desligados; na busca do culpado, todas as ferramentas do jogador são puladas, a menos que estejam entre os suspeitos; no "Testar como o jogador recebe", nada é pulado (é o packwiz-installer real que instala).
11. **Subconjuntos da busca do culpado** (D4): a materialização recebe a lista de itens ligados e recria `mods/` com **links físicos** a partir de `cache/downloads/` (no mesmo volume; senão, cópia). Só os `.jar` são ligados: o que mais houver em `mods/` é copiado, porque o jogo regrava configs no lugar. Configs vêm do pack a cada rodada; mundos, de cópias descartáveis. Se o `manifest.json` da base sumiu ou está ilegível, a rodada não é montada (`instance.INTERNAL`): sem ele, sairia sem nenhum mod.
12. **Em duas partes, para quem segura a trava do pack** (ADR-0078). `materialize` faz tudo numa chamada e usa a rede. O par abaixo tem a mesma semântica:
    - `materialize_cached` recebe só o `DownloadCache` e copia com o que está no pack e no cache. Cada chamada lê o pack e a instância de novo, nesta ordem: plano, conferência do disco, `NeedsReview` e só então `Missing(MissingFiles)`. Com arquivo faltando, volta antes de apagar, copiar ou gravar o manifesto.
    - `fetch_missing`, sem a trava, baixa o que falta para o cache e guarda uma resposta por arquivo em `FetchedFiles` (obtido, bloqueado na CurseForge ou a falha). A resposta vale para o caminho no índice, o hash esperado e a origem: se um deles mudou no pack, ela é ignorada e o arquivo volta a faltar.
    - O que falhou ou está bloqueado vai para o relatório, e o resto é copiado. Um arquivo dado como obtido que não está mais no cache conta como falha, para as chamadas não se repetirem sem fim. Nada disso muda o contrato do IPC.

13. **O laço do app** (`pack_sync.rs`, na `warden-app`): usado pelo Testar, pelo servidor local e pela base da busca do culpado.
    - Cada volta pega a leitura, pede a pasta do pack, relê o que o chamador usa dele (Minecraft, loader, versão, hash da árvore, número de mods, configs pessoais, opcionais) e copia para **todas** as pastas da preparação: a instância e, com o servidor local, a do servidor.
    - Se falta algum arquivo, solta a trava, baixa e recomeça. Vale a última volta: o que roda e o que a sessão guarda são um estado só do pack, o mais novo.
    - No Testar e no servidor local, se o Minecraft ou o loader mudou, a volta para antes de copiar, e o Java e o jogo são preparados de novo.
    - São no máximo 3 buscas ou preparos refeitos seguidos; depois, `app.TEST_PACK_KEEPS_CHANGING`. A espera pelos downloads manuais, sem a trava, zera a contagem.

**Teste de conformidade:** instalar o mesmo pack com o packwiz-installer real (lado cliente, a partir do caminho local) e com o Warden, em pastas vazias, e exigir árvores idênticas, com `materialize` e com o par do item 12 (ignorando `packwiz.json` e `state/`).

### 8.3 Linha de base e captura (instância → pack)

1. Logo antes de abrir o jogo: varrer a instância (fora da lista de ignorados §8.4) e gravar `{ caminho, tamanho, mtime, sha256 }`; guardar conteúdo dos arquivos de texto ≤ 1 MB em `config/`, `defaultconfigs/`, `kubejs/`, `scripts/`, `options.txt`, `shaderpacks/*.txt` (ajustes de shader) e `saves/*/serverconfig/` em `state/baseline/` (endereçado por hash).
2. Depois que o jogo fecha: varrer de novo; filtrar por tamanho+mtime e confirmar por `sha256`; classificar em novo/alterado/removido. O arquivo que não pode ser lido (preso por outro programa, sem permissão) não derruba a captura: os presos são relidos juntos, em rodadas, por no máximo 2 s ao todo (as releituras rodam com a trava de leitura do pack), e o que continuar assim fica fora da lista, com o caminho em `unreadable` do `capture.json` (campo opcional; as capturas até a 1.1.3 não o têm) e da `CaptureView`. "Trazer" e "Descartar" não mexem nele, e a tela diz que ele ficou de fora.
3. Para arquivos de formato conhecido, comparar a árvore de valores (`warden-configs`; `shaderpacks/*.txt` é lido como `.properties`): se só mudou formatação, ordem ou comentários gerados, o arquivo é "reformatado" — não aparece e a linha de base é atualizada. A captura é gravada antes de devolver esses arquivos à versão do pack. Devolver (aqui, no "Descartar" e depois de "Trazer") é uma limpeza: um arquivo preso por outro programa, depois das novas tentativas da §15, fica como está, com aviso no log, e a operação segue; a próxima cópia do pack pede revisão dele.
4. Classificar a origem: alterado e presente no `manifest.json` → "veio do pack"; novo → "gerado"; `saves/*/serverconfig/*` → "config de mundo"; `mods/*.jar` → identificar por hash (Modrinth `sha1`/`sha512`, CurseForge murmur2); os ajustes de shader (`shaderpacks/<nome>.txt`, só o arquivo solto) seguem a regra das configs, e o resto de `shaderpacks/` e `resourcepacks/` é item que nunca é copiado; etc. (SPEC T15).
5. `options.txt`: diff por chave; chaves voláteis nunca aparecem: `version`, `lastServer`, `fullscreen`, `fullscreenResolution`, `overrideWidth`, `overrideHeight`, `tutorialStep`, `joinedFirstServer`, `onboardAccessibility`, `skipMultiplayerWarning`, `incompatibleResourcePacks`, `soundDevice`.
6. Aplicar no pack: só os itens escolhidos, por `PackTransaction` (§6.5); `options.txt` é editado chave a chave. Dois itens com o mesmo destino no pack (a mesma config em dois mundos) e conteúdos diferentes no mesmo pedido são recusados (`CAPTURE_INVALID`); com o mesmo conteúdo, contam uma mudança. A tela só deixa um deles marcado. Depois de "Trazer" e no "Descartar", o arquivo que o jogo criou, que o pack também tem agora com outro conteúdo e que não foi trazido fica com a versão do pack, como as configs do pack: sem isso, a próxima cópia do pack perguntaria de novo por ele. Só conta o arquivo que está no índice do pack (com `alias`, pelo destino): o que ficou na pasta do pack fora do índice ("Excluir do pack") não volta com a cópia, então o da instância fica. O que só existe na instância também fica como está.
7. Conflito de três vias: base = linha de base (o arquivo da instância no início do teste), "pack" = arquivo atual do pack, "instância" = arquivo atual da instância. Há conflito quando o pack atual é diferente da base, tenha ele mudado com o jogo aberto ou antes (instância que começou o teste com uma versão antiga: `preserve = true`, ou config salva entre a cópia do pack e a linha de base). Se o pack não mudou durante o teste e só a formatação dele difere da base, não há conflito. Vale para qualquer arquivo que veio do pack: sem o conteúdo guardado (item 1), a comparação é pelo `sha256` e o conflito não dá para juntar. No `options.txt`, que é trazido chave a chave, contam a chave mudada no jogo que no pack de agora tem valor diferente do da linha de base da instância, e a que mudou ou foi apagada no pack desde o início do teste; chave que o pack nunca teve não conta. Arquivo criado no jogo, que não veio do pack, é conflito quando o pack passou a ter o mesmo caminho com conteúdo diferente do atual e do inicial da instância; sem origem comum, não dá para juntar.

### 8.4 Sempre ignorados na captura

```
logs/  crash-reports/  debug/  saves/ (exceto saves/*/serverconfig/ e saves/*/datapacks/ como informação)
screenshots/  stats/  resources/  natives/  bin/
usercache.json  usernamecache.json  hotbar.nbt  command_history.txt  realms_persistence.json
hs_err_pid*.log  replay_pid*.log  *.heapdump
.fabric/  .quilt/  .mixin.out/  .cache/  local/  mods/.connector/  modernfix/
kubejs/exported/  kubejs/probe/  journeymap/data/  XaeroWaypoints/  XaeroWorldMap/  xaero/
kubejs/config/web_server.json  .probe/  .vscode/  local/kubejs/
config/spark/*.sparkprofile  config/spark/*.sparkheap  config/spark/tmp*
packwiz.json  packwiz-installer*.jar
*.bak  *.old  *.tmp  servers.dat_old
```

(`local/` inteira já é ignorada na captura; `local/kubejs/` aparece explícita porque o KubeJS 7 grava ali exportações e scripts locais.) Os `*-N.toml.bak` que o NeoForge cria ao corrigir uma config caem em `*.bak`.

A lista vive em `crates/warden-instance/data/capture-ignore.txt` (formato gitignore), com testes.

### 8.5 Testar como o jogador recebe (D4; R5B §4.3)

1. Garantir no cache (`cache/installer/`) o `packwiz-installer-bootstrap.jar` e o `packwiz-installer.jar` com versão e SHA-256 fixados no código (baixados da URL de download do Release, que não passa pela API do GitHub).
2. Origem: o **link do pack** publicado (ADR-0028). Sem publicação, o Warden exporta o estado atual (§12) para `cache/staging/` e o serve por um servidor HTTP só em `127.0.0.1`, numa porta livre, durante o teste.
3. Pasta temporária `cache/tmp/player-test-<ULID>/`; rodar `java -jar bootstrap --bootstrap-no-update --bootstrap-main-jar <cache>/packwiz-installer.jar -g -s client <link>` com o Java do teste (sem janela).
4. Ler o `pack.toml` baixado e comparar o hash com o da última publicação; diferente → aviso de cache do GitHub (até 5 minutos, `cache-control: max-age=300`).
5. Falhas por mod da CurseForge bloqueado viram resultado do teste, não erro.
6. Abrir o jogo com o loader do `pack.toml` baixado, como numa sessão normal (mesma supervisão e diagnóstico). No fim, apagar a pasta temporária e manter os logs na sessão. Se o jogo travou e a janela do Crash Assistant está aberta, a sessão já fica gravada, a etapa `test.windowOpen` avisa a pessoa e a pasta só é apagada quando a janela fecha, com **Parar jogo** ou com o cancelamento (ADR-0151); até lá o teste conta como "um jogo por vez".

## 9. Diagnóstico

### 9.1 Modelo

```rust
pub struct Finding {
    pub rule: RuleCode,                 // ex.: E_MISSING_DEP
    pub severity: Severity,             // Error | Warning | Info
    pub title_key: String,              // chave i18n
    pub params: BTreeMap<String, String>,
    pub items: Vec<ItemRef>,            // itens do pack envolvidos
    pub evidence: Vec<Evidence>,        // obrigatório: pelo menos uma
    pub fixes: Vec<SuggestedFix>,       // AddDependency, RemoveItem, SetSide, UpdateItem, …
}
pub enum Evidence {
    JarMetadata { item: ItemRef, file_in_jar: String, excerpt: String },
    Api { source: Source, url: String, field: String },
    Log { file: String, line: u32, excerpt: String },
    Curated { rule_id: String, note: String },
    PackFile { path: String, excerpt: String },
}
```

Um achado sem evidência é bug (teste de propriedade garante).

### 9.2 Pré-teste em duas passagens

- **Rápida** (antes de baixar, no passo 1 do Testar): usa o pack, os metadados da API (Modrinth em cache; CurseForge na hora ou do cache em memória da sessão) e o catálogo.
- **Completa** (depois de sincronizar a instância, antes de abrir o jogo): acrescenta os metadados dos jars (incluindo jars aninhados) e a versão de classe Java. Lê só os mods que a instância do teste recebe: ficam fora os só de servidor, os opcionais desligados (escolhas do perfil do teste ou da instância) e o Crash Assistant marcado em `[player-tools]`. No "Testar como o jogador recebe", lê a instância limpa (§8.5), com todos os opcionais e o Crash Assistant, como o packwiz-installer a monta. O Java é o do perfil do teste; "Verificar agora" usa o perfil ativo. Se faltar o jar de algum dos esperados, vale a passagem rápida.

**O que já foi lido não é lido de novo.** Os metadados de cada jar e as faixas de cada config (`W_CONFIG_RANGE`) ficam em memória, por caminho, tamanho e data (`warden-app::file_cache`): a segunda passagem do mesmo Testar, o "Verificar agora" depois de uma correção, o grafo (§9.6), a busca do culpado, a troca de versão e o Sensor Sculk só abrem o que mudou. Não entram no cache o arquivo ilegível nem o gravado há menos de 2 s (outra gravação do mesmo tamanho poderia sair com a mesma data). Nada disso vai para o disco.

**O último relatório** (`<dados>/diagnostics/<pack>.json`) é o que Problemas, a nota de saúde e o diálogo do Testar mostram. A passagem rápida não apaga uma completa que ainda vale (mesmo resumo do pack e mesmos ajustes do teste: modo, Java e opcionais; um relatório de versão anterior, sem os ajustes gravados, não conta): o gravado continua completo, com o que a rápida achou a mais, a maior gravidade de cada achado e as configs como a última passagem as viu. O teste é barrado só pelo que a própria passagem achou. Se o pack muda durante uma verificação, o relatório devolvido já vem velho (`stale`), e a seção Problemas confere de novo.

**Identificador do achado** (`ReportFinding.id`, gravado por "Ignorar neste pack" em `[diagnostics] ignored` do `.warden/project.toml`): o código da regra e, em ordem e separados por `|`, os itens e o que distingue dois achados da regra no mesmo item: `mod:<id>` da dependência que falta (`E_MISSING_DEP`) e do mod recomendado ausente (`W_CONFLICTS`), `config:<arquivo>#<chave>` nas configs. Quando a loja e o jar acusam o mesmo problema do mesmo item (`E_LOADER`, `E_MCVERSION`, `E_JAVA` e `W_SIDE` com o mesmo lado), sai um achado só, com a maior gravidade e as evidências dos dois. O `E_MISSING_DEP` da loja (id do projeto) e o do jar (id do mod) ficam separados: a passagem rápida só conhece o primeiro. O identificador não diz a gravidade; na lista, o achado de regra `E_` ignorado quando ainda não era erro entra como `<id>|~aviso` e volta a valer se virar erro, e o id puro vale para qualquer gravidade (nota da ADR-0091).

Regras (códigos estáveis):

| Código | Regra | Gravidade | Fonte |
|---|---|---|---|
| `E_LOADER` | Jar sem metadados do loader do pack, ou versão da plataforma sem o loader. Mods `forge` em NeoForge 1.20.1 são aceitos; em ≥ 1.20.2, erro pela API (tags sem `neoforge`) e pelo jar sem `neoforge.mods.toml`, num achado só (§6.2, ADR-0061). Num pack Forge ou NeoForge com o Sinytra Connector, um mod Fabric não é de outro loader, menos a Fabric API original, que o Connector descarta: ela tem frase própria, que aponta a Forgified Fabric API, e as correções "Adicionar" (a Forgified) e "Remover"; com a Forgified já no pack, a original é só um arquivo sem efeito, e o achado é aviso, com frase própria e só "Remover". Nos outros casos, correções: "Trocar pela versão certa" (itens do Modrinth e da CurseForge) e "Remover". | erro (aviso para a Fabric API original ao lado da Forgified) | jar + API |
| `E_MCVERSION` | Versão do Minecraft fora do que o mod declara (`depends.minecraft`, `versionRange`, `acceptedMinecraftVersions`, `mcversion`, `game_versions`). Se a versão estiver em `acceptable-game-versions`, vira aviso. O `mcversion` é texto livre que o Forge antigo não confere: "1.12" vale para a linha 1.12 inteira, um intervalo ("1.8-1.12.2", "[1.8,1.13)") vale também para as versões do meio, outra correção da mesma linha (1.12.1 na 1.12.2) é aviso e outra linha é erro. | erro/aviso | jar + API |
| `E_LOADERVERSION` | Versão do loader do pack fora da faixa exigida (`fabricloader`, `loaderVersion`, dependência `forge`/`neoforge`). | erro | jar |
| `E_MISSING_DEP` | Dependência obrigatória ausente, considerando `provides` e jars aninhados, e o lado da dependência. Pela API, vale como presente o projeto gravado no `.pw.toml` ou o equivalente noutra fonte (SHA-1 ou nome), mesmo com a loja do item fora do ar. Se sobra no pack um item que o Warden não ligou à loja do pedido (arquivo do computador, link direto, loja sem resposta), a falta não tem confirmação: vira aviso, com frase própria, e some na passagem completa quando o jar do mod mostra que um desses itens o atende. | erro (aviso sem confirmação) | jar + API |
| `E_DEP_VERSION` | Dependência presente fora da faixa (inclui opcional presente fora da faixa no Forge/NeoForge). Com a biblioteca em vários itens (própria ou embutida), só é erro se nenhuma cópia serve, e a correção aponta a que é item próprio. | erro | jar |
| `E_BREAKS` | `breaks` (Fabric), `incompatible` (NeoForge) com o outro mod presente e na faixa. Vale o item próprio; só com cópias embutidas, é erro se todas estão na faixa. O que o próprio mod traz não conta contra ele (também em `W_CONFLICTS`). | erro | jar |
| `W_CONFLICTS` | `conflicts` (Fabric), `discouraged` (NeoForge), `recommends` não satisfeito. | aviso | jar |
| `W_INCOMPATIBLE_API` | Modrinth `incompatible` ou CurseForge relação 5 com projeto presente. | aviso | API |
| `E_DUPLICATE_ID` | Mesmo mod id em dois itens do pack. A mesma biblioteca embutida (jar-in-jar) em vários mods não conta: o loader escolhe uma cópia. | erro | jar |
| `E_DUPLICATE_FILE` | Mesmo hash duas vezes; mesmo projeto por duas fontes. | erro | hash + API |
| `E_EXCLUSIVE` | Mais de um item na mesma categoria exclusiva (renderizadores; implementações do Lithium; ports do Sodium para 1.12.2; motores de luz). | erro | curada |
| `E_KNOWN_CONFLICT` / `W_KNOWN_CONFLICT` | Conflito conhecido não declarado (ex.: OptiFine com Sodium/Iris/Embeddium/ModernFix; Indium com Sodium ≥ 0.6). | erro/aviso | curada |
| `W_OBSOLETE` | Mod obsoleto para a versão (Starlight/Phosphor em ≥ 1.20, LazyDFU em ≥ 1.19.4, Embeddium/Rubidium/Oculus em NeoForge ≥ 1.21, projeto arquivado). | aviso | curada + API |
| `W_SIDE` | Mod só de cliente marcado `both`/`server`, ou o contrário. Pelo jar, vale o mod principal: um módulo embutido só de cliente não muda o lado. | aviso | jar + API |
| `E_JAVA` | Java escolhido incompatível com MC/loader, ou jar compilado para um Java mais novo que o escolhido (a versão predominante das classes; uma classe perdida mais nova não conta), ou `javaVersion`/`depends.java` do mod. | erro | jar + catálogo |
| `I_PRERELEASE` | Versão `alpha`/`beta` em uso. | informação | API |
| `I_LEGACY_COREMOD` | Coremod/tweaker em 1.7.10/1.12.2. | informação | MANIFEST |
| `I_PACK_FORMAT` | `pack_format` de resource pack incompatível com a versão. | informação | zip |
| `W_DOWNLOAD_BLOCKED` | Mod da CurseForge com distribuição bloqueada. | aviso | API |
| `W_MIXIN_OVERLAP` | (P1, D4) Dois ou mais mods alteram o mesmo ponto do jogo com risco alto ou médio, depois dos rebaixadores (§9.6). Nunca bloqueia; conta só na categoria Mixins da nota de saúde. | aviso | jar |
| `W_CONFIG_RANGE` | (P1, D4) Valor de config fora da faixa ou dos valores permitidos que o próprio arquivo informa (§10.1). | aviso | arquivo do pack |
| `W_PERF_FLAGS` | (P1, D4) Argumentos do teste que impedem ler a memória da JVM (`-XX:+PerfDisableSharedMem`, `-XX:-UsePerfData`). | aviso | ajustes do teste |
| `W_UNDECLARED_DEP` | (P1, D4) Dependência não declarada descoberta pela busca do culpado ou pelo log (`NoClassDefFoundError` de uma classe de outro mod), guardada como aresta inferida do grafo. | aviso | log |

Leitura dos jars e das faixas (D7, a partir da P1-06 integrada):
- os mods de cada jar vêm de `JarMetadata::effective_mods_for_loader(loader)`: o descritor do loader do pack; o `fabric.mod.json` só vale em Forge/NeoForge para jar sem descritor do loader (mod Fabric via Sinytra Connector);
- o **Sinytra Connector** é reconhecido pelo mod que o jar declara (`connector`, `connectormod`; nos jars publicados ele vem embutido) e, antes de baixar os jars, pelo projeto da loja (Modrinth `u58R1TMW`, CurseForge `890127`). Com ele, os mods Fabric passam por todas as regras, menos a versão do `fabricloader`, que não é a do loader do pack, e o que um mod Fabric pede é procurado com `-` = `_` (`warden_diagnostics::graph::normalize_id`: a Forgified Fabric API se chama `fabric_api`), somando as duas grafias quando ambas estão no pack; `fabric`, o nome antigo da Fabric API, vale como `fabric_api`. A **Fabric API original** (o `fabric.mod.json` com esse id, no jar de cima ou embutido) o Connector nunca carrega (`DISABLED_MODS` do `ConnectorUtil`): ela e o que vem dentro dela não atendem ninguém, nas regras e no grafo, e ela é acusada (`E_LOADER`) quando é o próprio item, pelo jar ou pelo projeto da loja (Modrinth `P7dR8mSH`, CurseForge `306612`); embutida noutro mod, não. A relação obrigatória que a loja declara de um mod Fabric com ela é atendida só pela Forgified (Modrinth `Aqlf1Shp`, CurseForge `889079`), e sem esta o `E_MISSING_DEP` manda adicioná-la. Entre mods nativos, e em packs Fabric, vale só o id exato;
- faixas Maven (Forge, NeoForge) por `VersionRange::matches_with(versão, MavenFlavor::for_forge(versão do loader))` ou `MavenFlavor::for_neoforge(…)`; a faixa Maven `"1.0"`, sem colchetes, quer dizer **qualquer versão** (é uma versão recomendada, não um mínimo);
- faixa Maven com mais de 1.024 bytes não é interpretada: conta como inválida, vira o aviso `InvalidVersionRange` do jar e nenhuma regra a avalia. A versão Maven guarda no máximo 256 sublistas aninhadas, e o resto fica na última. Os dois tetos protegem de um jar malfeito (estouro de pilha encerra o app) e ficam muito acima do que mods reais usam;
- faixa Maven que recusa a versão instalada ainda vale se aceitar uma das versões que o próprio loader tolera (`LoaderTolerance`, a `VersionSupportMatrix` do Forge e do NeoForge): no NeoForge 1.21.1, um mod `[1.21,1.21.1)` carrega. A tolerância depende da versão do loader: no Forge 1.20.1, `[47.1,47.2)` só carrega a partir da 47.2.16. Vale também para a etiqueta da loja (`game_versions`) de um arquivo marcado para o loader do pack: um mod marcado só como 1.21 não é acusado no NeoForge 1.21.1 (ADR-0084);
- FlexVer **não é transitivo**: compara pares, nunca ordena uma lista grande como ordem total;
- a normalização da versão do Minecraft no Fabric (como o `McVersionLookup` do Fabric Loader) fica na D-01 ou no catálogo, não na `warden-jarmeta`;
- no `neoforge.mods.toml`, dependência **sem `type` é obrigatória**; no `mods.toml` do Forge vale `mandatory`;
- mod duplicado, mod de outro loader e mod de outra versão do Minecraft passam em silêncio nos loaders modernos ou falham antes do menu (S-R5-3 §14 item 11): só esta análise os pega (`E_DUPLICATE_ID`, `E_DUPLICATE_FILE`, `E_LOADER`, `E_MCVERSION`), e a busca do culpado não os trata.

Dados curados em `crates/warden-diagnostics/data/` (`exclusive-categories.toml`, `known-conflicts.toml`, `obsolete.toml`, `mixin-known-compatible.toml`, `log-noise.toml`, `health-score.toml`), embutidos no binário com `include_str!` e validados por teste (esquema e IDs existentes). Atualização remota dos dados é P2. Achados de execução (`W_LOW_HEAP`, `I_HEAP_OVERSIZED`) vêm da `warden-perf` (§7.7).

### 9.3 Pós-crash

1. Coleta: código de saída, `output.log` da sessão, `logs/latest.log`, `logs/debug.log` (ou `logs/fml-client-latest.log` em Forge antigo), `crash-reports/*` e `hs_err_pid*.log` com data posterior ao início da sessão.
2. Limpeza: remove códigos `§x` e ANSI.
3. Catálogo de padrões em `crates/warden-diagnostics/data/log-patterns.toml`: cada padrão tem `id`, regex (crate `regex`), escopo (loader/faixa de versão), extratores de grupos e o `Finding` produzido. Ponto de partida: os 35 padrões de R2 §6.3 e as classes de problema do codex-minecraft (MIT, porte com atribuição em `THIRD_PARTY.md`). D4: o padrão de falha de Mixin aponta o mod dono da config citada pelo índice config → mod (§9.6); o padrão `Incorrect key {chave} was corrected from {valor} to its default` do NeoForge vira o achado "config resetada pelo jogo" (R5B §2.3); o Crash Assistant nunca é fonte (ADR-0033).
4. Evidência = arquivo + linha + trecho; achado mais provável primeiro (crash report > tela de erro do loader > exceção mais profunda > padrões genéricos).
5. Corpus de testes: logs reais em `crates/warden-diagnostics/tests/corpus/<caso>/` com o resultado esperado.
6. **Assinatura** (D4, §9.6): ao fim da análise, o achado principal gera a assinatura da sessão, gravada no `session.json`.

### 9.4 Redação de dados pessoais

`warden-diagnostics::redact` (usada antes de qualquer envio à IA, nas palavras de erro mandadas na busca de issues do GitHub e no "Copiar relatório"):

| Dado | Substituição |
|---|---|
| Nome de usuário do sistema em caminhos (`C:\Users\<x>\`, `/home/<x>/`) e a variável `USERNAME`/`USER` em qualquer lugar | `<usuário>` |
| Nome do jogador e UUID offline | `<jogador>`, `<uuid>` |
| Nome do computador (`COMPUTERNAME`/hostname) | `<computador>` |
| IPv4/IPv6, exceto `127.0.0.1`/`::1` e versões de quatro números: as que o contexto mostra (`-forge-15.20.0.106.jar`, `neoforge 26.2.0.88`, `[15.20.0.106,)`, `>=15.20.0.106`, os parâmetros de versão no JSON de um achado) e as dos textos que trazem versões (`Redactor::redact_keeping_versions`: parâmetros de versão dos achados, lista e detalhes de mods e visão geral do pack), onde só some o que tem forma de endereço (`/10.0.0.5`, `10.0.0.5:25565`). No que vai à IA e no relato de problema, quem redige informa a versão do pack e a do loader dele, lidas do `pack.toml` (`Redactor::with_known_versions`; nenhuma, na conversa sem pack): a do pack fica em qualquer lugar, e depois do nome do loader e um espaço (`Forge 203.0.113.7`) só ficam os números da mesma linha (os dois primeiros iguais) da versão do loader ou de uma que o próprio texto escreve colada ao nome dele (`neoforge-26.2.0.88.jar`; o log, o crash report e a config aberta contam inteiros, e numa busca de configs cada linha conta sozinha); o resto é endereço | `<ip>` |
| E-mails | `<email>` |
| Padrões de segredo (`$2a$…`, `ghp_…`, `github_pat_…`, `AIza…`, `sk-…` (OpenAI e Anthropic, ADR-0060), link de webhook do Discord com o token, que a varredura da publicação, §11.1, também procura), o valor inteiro de chaves como `x-api-key`, `token=`, `password=` e `Authorization` (entre aspas, até a aspa que fecha na mesma linha; sem aspas e com espaço, numa linha que a chave abre, como `password = a b`, até o fim da linha, menos o comentário depois de ` #` ou ` //`; quando essa linha não traz o valor, ou ele termina numa barra invertida, também as linhas de baixo: as mais recuadas que não têm a própria chave, os itens `- valor` na coluna de uma chave com `:`, o bloco `\|` ou `>` do YAML, a lista `<` do Forge e a continuação do `.properties`. Essa parte só vale quando quem redige passa o texto inteiro, não linha por linha; nas configs que o Sculk lê ou busca, `Redactor::redact_lines` recebe o texto inteiro e cada linha que sai esconde também tudo o que esconderia sozinha) e os valores reais das chaves do cofre | `<segredo>` |

A redação é testada com casos positivos e negativos; o diálogo de consentimento mostra o texto **depois** da redação, e esse é exatamente o texto enviado.

### 9.5 IA (com ferramentas, P1; Gemini, OpenAI ou Claude; ADR-0030 e ADR-0060)

**Provedores** (ADR-0060). O laço fala com um **trait de provedor** e não conhece nenhuma API. As conversas novas usam o 1º da ordem de preferência com a chave funcionando (`aiOrder` em `ai/settings.json`, com `aiProvider` gravado como o 1º da ordem para versões anteriores; sem `aiOrder`, o `aiProvider` antigo em primeiro; ADR-0070); cada conversa guarda o seu provedor e o seu modelo e continua neles.

| Onde | O quê |
|---|---|
| `warden-ai/src/providers/mod.rs` | `AiProvider` (o id gravado), o trait `Provider` e a fábrica `providers::connect` |
| `warden-ai/src/providers/chat.rs` | o formato comum: `Message`, `ToolCall`, `ToolResult`, `ToolDecl`, `ToolChoice`, `ChatRequest`, `ChatResponse` e a classificação `Failure` |
| `warden-ai/src/providers/gemini/` | o cliente e o tradutor do Gemini (`generateContent`, `countTokens`, `models.list`) e a escolha do modelo (D-04, migrados na D-15) |
| `warden-ai/src/providers/openai/` | o tradutor da OpenAI (D-16) |
| `warden-ai/src/providers/anthropic/` | o tradutor da Anthropic (D-17) |

- **Formato comum.** Mensagens: sistema, usuário (texto), assistente (texto e chamadas de ferramenta com `id`, nome e argumentos JSON) e resultados de ferramenta (`id`, nome e conteúdo JSON, todos os de uma rodada numa mensagem). Cada mensagem tem um campo **opaco** com o que o provedor exige receber de volta igual: no Gemini, o `content` inteiro da resposta do modelo (as *thought signatures*); na Anthropic, os blocos de raciocínio. O tradutor que recebe uma mensagem com o campo opaco do seu provedor o reenvia sem tocar, com uma exceção na Anthropic: o raciocínio anterior a uma mudança das instruções ou das ferramentas (uma atualização do Warden) não é reenviado. Ferramentas: nome, descrição e JSON Schema. Escolha de ferramenta: automática, **obrigatória entre um conjunto de nomes** (o escalonamento por etapa; no Gemini, `ANY` com `allowedFunctionNames`, desde a D-15b) ou nenhuma, com a resposta em JSON pelo esquema (a reserva).
- **Resposta comum:** a mensagem do assistente, o motivo de parada, o uso de tokens (entrada, em cache, saída, raciocínio) e o **corpo exato enviado** (guardado na conversa, rodada por rodada). O bloco "Enviado à IA" mostra o resultado de ferramenta como o tradutor o escreveu no pedido (`Provider::tool_result_text`).
- **Erros comuns** (`Failure`): temporário (sobrecarga, falta de conexão, tempo esgotado), limite por minuto (com o tempo pedido), cota esgotada (com a marca de plano gratuito, só no Gemini), cobrança, chave inválida, resposta malformada (com o uso já gasto) e recusa. Cada tradutor classifica os códigos da sua API; o laço decide as novas tentativas com os números da ADR-0055 (abaixo), iguais para todos.
- **Modelos:** `Provider::models` devolve o de "Procurar rápido", o de "Procurar a fundo" e, quando o provedor tem, o mais leve para a cota diária esgotada (`lighter`; só o Gemini), pela lista de modelos da conta, com a regra de cada provedor; `AiProvider::mode_of` diz o modo de um nome de modelo. O modo é escolhido **a cada pergunta** (`SearchMode`, ADR-0064: rápido com até 4 rodadas, a fundo com até 8; `Limits::for_mode`); a pergunta guarda o modo e o modelo (`ConversationTurn::mode`/`model`), e o laço usa o mais leve da troca, senão o da pergunta, senão o da conversa. No Gemini não há modo. Nenhum nome fixo no código.
- **Chaves:** `SecretKind::Gemini`, `Openai` e `Anthropic` (`GEMINI_API_KEY`, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`). A conversa usa a chave do seu provedor; sem ela, `AI_PROVIDER_KEY_MISSING` quando o provedor da conversa não é o ativo (o ativo sem chave continua com o `SECRETS_NOT_CONFIGURED` de sempre).
- **Testes:** um servidor simulado por provedor (o do Gemini recusa histórico alterado, como a API real) e um teste de rede por provedor (`rede_<provedor>`), ignorado sem a chave daquele provedor.

O resto desta seção descreve o Gemini, o provedor padrão; o que vale "para todos" está marcado.

**API.** REST `generativelanguage.googleapis.com/v1beta/models/{modelo}:generateContent`, chave no cabeçalho `x-goog-api-key`, **sem estado** (o histórico inteiro da conversa é reenviado a cada rodada); a Interactions API com `store: true` não é usada (guarda dados no Google). Sem SDK: laço HTTP próprio em Rust pela `warden-http`.

**Modelo** (ADR-0055, spike S-R5-4; ADR-0060, complemento de 19/10/2026). Resolvido pela lista de modelos da conta (`models.list`), nada fixo no código. No Gemini não há modo por pergunta (ADR-0064): toda pergunta usa o modelo mais forte que o plano gratuito da API permite: o **Flash estável mais novo** com `generateContent` (`gemini-<versão>-flash`, em 19/10/2026 `gemini-3.8-flash`; o Pro não tem plano gratuito), com o aviso de poucas conversas por dia no plano gratuito. O **Flash-Lite estável mais novo** (`ModelChoices::lighter`; em 04/10/2026, `gemini-3.5-flash-lite`: 8 de 8 travamentos certos no spike, cota gratuita folgada) é o mais leve: a conversa o guarda (`Conversation::fallback_model`) e, quando a cota diária do Flash acaba (`AI_QUOTA_EXCEEDED`), o laço repete a mesma requisição com ele, sem espera, **só naquela pergunta**, e grava a troca na pergunta (`ConversationTurn::fallbackModel`) para a tela avisar; a próxima pergunta volta ao Flash. Sem Flash estável na conta, as perguntas usam o Flash-Lite, sem troca. A regra é de cada provedor (`Provider::models`): só o Gemini preenche o mais leve. Temperatura 1.0 (recomendação do Google para o Gemini 3).

**Ferramentas.** Declaradas como `tools[].functionDeclarations[]` com `parametersJsonSchema`. O registro de ferramentas fica na `warden-ai`; cada ferramenta lê dados por um trait implementado pela `warden-app` (`ai_tools/`), para a `warden-ai` não depender das crates de cima.

| Leitura (respondem na hora; tudo redigido pela §9.4) | Evidência citável |
|---|---|
| `get_pack_overview` (MC, loader, Java, memória, itens, nota de saúde, último teste) | `pack:overview` |
| `list_mods(filter?)`, `get_mod_details(mod_id)` (metadados do jar e da API, achados que o envolvem) | `mod:<id>`, `jar:<id>/<arquivo>`, `api:<fonte>/<id>` |
| `get_findings(kind?)` | `finding:<código>#n` |
| `list_sessions`, `get_session(id)`, `get_crash_report(session)`, `search_log(session, query)` (até 40 trechos), `read_log(session, file, from, to)` (até 300 linhas) | `session:<id>`, `crash:<session>`, `log:<session>/<arquivo>#L<n>` |
| `search_configs(query)`, `read_config(path)` (só com a permissão de configs da conversa) | `config:<path>#L<n>` |
| `get_history(limit)`, `diff_versions(a, b)` | `version:<a>..<b>` |
| `get_mixin_report(mod_id?)` (P1 com D-10), `get_dependents(mod_id)`, `why_in_pack(mod_id)`, `get_bisect_result` (P1 com D-12) | `mixin:<id>`, `graph:<id>`, `bisect:<id>` |
| `get_test_performance(limit?)` (ADR-0064): as medidas de cada teste em `perf/<pack-id>.jsonl` (§21.6: tempos, picos de memória, perfil, o computador só como código, primeira abertura, a versão salva pela árvore) e a comparação entre versões pelo critério da SPEC T33; `get_performance_profile(session)`: o "Testar com perfil de desempenho" da sessão (tempo por mod e resumo do spark) | `perf:<sessão>`, `perf:comparacao`, `perfprofile:<sessão>#…` |
| `get_mod_changelog(mod_id, from, to)` (Modrinth `include_changelog`; CurseForge `/files/{id}/changelog` em HTML convertido) | `changelog:<id>@<versão>` |
| `search_mod_issues(mod_id, query)` (só com a permissão do GitHub da conversa): até 5 issues do repositório do mod, achado por `source_url`/`issues_url` (Modrinth) ou `links.sourceUrl`/`issuesUrl` (CurseForge); a consulta enviada é só `repo:<dono>/<repo> is:issue <termos>`; usa o token do GitHub quando existir (30 buscas/min) e cache; sem token, 10 buscas/min | `issue:<dono>/<repo>#<n>` |

**Ids sem dados pessoais.** O id de um item leva o nome do arquivo (`mod:`, `jar:`, `graph:`, `mixin:`, `changelog:`, `config:` e `crash:`). Quando a redação da §9.4 mudaria esse nome, vai um apelido no lugar (`ai_tools/alias.rs`): o nome redigido, `~` e 8 letras do SHA-256 do id do pack com o nome de verdade (`config/<jogador>/hud.toml~1a2b3c4d`), para dois arquivos que ficam iguais depois da redação não se confundirem. Os outros ids não mudam. O apelido vale como argumento onde o nome vale (ferramentas com `mod_id`, `read_config`, buscas, conferência da resposta e propostas) e é recalculado dos arquivos do pack a cada uso, sem ficar guardado; a proposta de config grava na conversa o caminho como a IA o citou, e a diferença e o **Aplicar** o resolvem. Um apelido de antes de a pessoa trocar o nome do jogador não acha nada, nunca outro arquivo.

**Tamanho das linhas.** Log, crash report e config saem uma linha por item, com até 2.000 caracteres cada e 96 KB no total (um arquivo pode ter uma linha só, com megabytes, e o resultado é reenviado a cada pergunta da conversa). O corte vem depois da redação, com a marca de quantos caracteres saíram; nas buscas fica o começo da linha e o que está em volta do trecho. Ao passar do total, um item no fim diz onde parou. O trecho do log no texto inicial segue o mesmo limite por linha.

**Leitura do pack.** A lista de mods (inventário e jars) é lida uma vez por pergunta, com a trava de leitura, e completada no Modrinth depois de soltar; as ferramentas que recebem `mod_id` partem dela. A visão geral conta os itens pelo inventário do disco, sem abrir os jars nem usar a rede. O retrato guardado na conversa (a base do aviso de que o pack mudou) também é lido com a trava. Índice ilegível é erro para a IA, nunca uma lista vazia: `list_mods` e as ferramentas com `mod_id` respondem "A lista de itens não pôde ser lida", a visão geral diz o mesmo no lugar da contagem, e a próxima ferramenta tenta ler de novo.

**Propostas** (nunca têm efeito sozinhas): `propose_add_mod`, `propose_remove_mod`, `propose_update_mod`, `propose_change_version`, `propose_set_side`, `propose_edit_config(path, key, value)`, `propose_test_settings(memory, java, jvm_args)`, `propose_run_test`, `propose_start_bisect`. Cada proposta precisa citar pelo menos uma evidência válida; sem isso, o Warden devolve erro à IA e não mostra nada. `ai_proposal_apply` executa pelos mesmos serviços dos fluxos da interface (planos de adição, `config_write` com diferença, ajustes do teste), com ponto de segurança quando muda o pack.

**Laço.** As declarações são fixas por conversa (as ~17 de leitura, as propostas da D-14 e `responder`); o que muda entre rodadas é só `allowedFunctionNames`: primeira rodada com as ferramentas de visão geral e log; changelog, issues e propostas entram quando a IA já citou mods suspeitos, para ficar na faixa recomendada de 10 a 20 ferramentas ativas. O *system prompt* nunca pede texto antes das chamadas (isso causa `MALFORMED_FUNCTION_CALL`). O `content` de cada resposta do modelo é guardado como `serde_json::Value` e reenviado intacto; todas as `functionResponse` de um turno vão numa mensagem só. `toolConfig.functionCallingConfig.mode = ANY` nas rodadas de ferramenta (até a D-15b, `VALIDATED`, que deixava o Flash responder em texto; com `ANY` a resposta tem de ser uma chamada, e a `responder` está sempre na lista); `finishReason = MALFORMED_FUNCTION_CALL` é tratado como erro recuperável (uma nova tentativa). Cada `functionResponse` repete o `id` da chamada. As *thought signatures* exigem reenviar o `content` do modelo **inteiro e intacto** (nunca fundir partes). No máximo **8 rodadas de ferramenta** por pergunta ("Procurar a fundo"; 4 em "Procurar rápido", ADR-0064) e um teto de **400 mil tokens processados por pergunta** (`Limits::max_tokens`, ADR-0100): `ConversationTurn::tokensBefore` guarda o que a conversa já tinha processado quando a pergunta entrou, e só a diferença conta, somando as retomadas depois de um erro; a pergunta seguinte conta de novo. Ao estourar um dos dois, vale a reserva da resposta final (abaixo), e a resposta guarda qual foi (`FinalAnswer::limit`: `rounds` ou `tokens`; ausente nas conversas gravadas antes do campo) para a tela dizer o motivo certo. Chamadas paralelas são suportadas; o spike S-R5-4 confere as assinaturas nesse caso.

**Resposta final.** Pela ferramenta **`responder`** (o esquema da resposta em `parametersJsonSchema`, sempre em `allowedFunctionNames`), porque com ferramentas ligadas o `responseFormat` foi ignorado em 7 de 7 tentativas no S-R5-4. Reserva, quando o modelo responde em texto (no Gemini, com `ANY`, não acontece) ou ao estourar as rodadas ou os tokens da pergunta: uma requisição com `mode: NONE` e `responseFormat` (`APPLICATION_JSON` com `responseJsonSchema`; o `responseSchema` está obsoleto). Uma `propose_*` na mesma rodada da `responder` vale: é conferida e vira cartão antes de a pergunta fechar; as consultas dessa rodada não são feitas. Se a resposta for recusada como vazia, a rodada inteira é repetida e não deixa cartão nem passo. Esquema: `{ achados: [{ afirmacao, evidencias: [{ id, citacao }], confianca }], propostas: [...], semConclusao: bool }`. O Rust confere que cada `id` foi devolvido por uma ferramenta **nesta conversa** e que a `citacao` aparece literalmente no resultado daquela ferramenta; afirmação sem evidência válida vai com `verificada: false` e a interface a marca "não verificado". Uma evidência que é só uma **linha de chat do log** (mensagem de jogador, também com o nome redigido: `<<jogador>> texto`) não prova sozinha: vai com a origem `DeTerceiro` e a interface mostra o selo "baseado em mensagem de jogador". O selo de evidência diz que o trecho existe e veio daquela consulta, **nunca que a conclusão está certa**; o medidor de confiança é calculado pelo Warden e não repete a confiança declarada pelo modelo. Todo mod citado precisa existir no pack ou na API. O *system prompt* manda citar a evidência, dizer "não sei" quando faltar e sugerir a busca do culpado; os achados determinísticos entram como fatos.

**Texto não confiável.** Resultados que contêm logs, issues ou changelogs vão delimitados e marcados como dados (injeção de instruções, OWASP LLM01); nenhuma ferramenta tem efeito sem o clique do usuário.

**Consentimento e transparência.** `ai_conversation_preview` devolve o texto inicial exato (visão geral, achados e o travamento escolhido, já redigidos), a contagem de tokens (`countTokens` com `generateContentRequest`, que conta também o sistema e as ferramentas; num provedor sem contador, `Provider::count_tokens` devolve `None` e vale a estimativa pelo tamanho), o provedor, o modelo e as permissões; `ai_conversation_start` grava as permissões escolhidas (configs e GitHub) e só então faz a primeira requisição. Cada resultado de ferramenta enviado vira um bloco "Enviado à IA" com os bytes exatos; cada busca no GitHub, um bloco "Enviado ao GitHub". Origem do texto inicial: último travamento, outra sessão, um log escolhido no computador (só texto, até 20 MB lidos, mesma limpeza da §9.3 e redação da §9.4) ou só o pack.

**Conversas** (para todos os provedores). `ai/<pack-id>/<ULID>.json` nos dados locais (§13), nunca na pasta do pack. Formato 2 (D-15): o provedor, o modelo, o histórico no formato comum (com o campo opaco de cada mensagem) e o corpo exato enviado em cada rodada; o formato 1 (D-04, só Gemini, com o `contents` da API) é convertido ao abrir, sem mudar um byte do que sai para o Gemini. `prefixHash` é o SHA-256 das instruções e das ferramentas com que a conversa segue, e `prefixFrom`, a mensagem a partir da qual elas valem: se uma atualização do Warden as mudou (ou se a conversa é de antes desses campos), o laço passa a posição para o fim do histórico, e o tradutor da Anthropic deixa de reenviar os blocos de raciocínio anteriores a ela, que a API recusaria (ADR-0060, complemento de 26/12/2026). O mesmo vale quando a redação muda uma pergunta já respondida, porque o nome de jogador foi trocado. O arquivo continua com eles. Abrir uma conversa mostra as perguntas de seguimento já redigidas; se alguma mudou, e a conversa não está ocupada nem espera resposta, o arquivo é regravado, e a pergunta muda também nos corpos guardados. Não conseguir gravar não impede de abrir. Guarda também mensagens, chamadas e resultados **como enviados**, permissões, modelo, `usageMetadata` (tokens), propostas e o que foi aplicado, o hash da árvore do pack no início. Numa conversa sobre um teste, guarda ainda os nomes que o log da sessão revela (`learnedNames`): só no computador, fora de todos os pedidos, para as perguntas seguintes continuarem redigidas depois que o Warden apagar o log. Ao continuar, se o hash mudou, a interface avisa. `ai_conversation_delete` apaga o arquivo.

**Erros e novas tentativas** (S-R5-4 §13; D-15b). Tempo-limite por requisição: 120 s no Gemini, 180 s na OpenAI e na Anthropic; o cliente HTTP da IA (`providers::http_config`) espera sem receber dados até o maior deles, porque a resposta sem *streaming* só chega pronta. 500, 502, 503, 504, queda de conexão e tempo-limite de rede → até 4 novas tentativas com espera exponencial (2, 4, 8, 16 s); tempo-limite com um modelo mais leve conhecido (no Gemini, o Flash-Lite) → a mesma requisição vai na hora com ele, só naquela pergunta, com aviso (ADR-0060, complemento de 19/10/2026). O mesmo vale para a lentidão espalhada: passados **3 min somando as rodadas** da pergunta (`Limits::strong_model_wait`), a próxima requisição já vai para o mais leve; a que está em andamento não é cortada (ADR-0074). E vale para o modelo que não atende (ADR-0090): sobrecarga (500, 502, 503, 504) que continua depois das 4 novas tentativas, ou limite por minuto depois das 4 esperas → mais leve; com um mais leve conhecido, também não há nova tentativa que só sairia depois desses 3 min. Queda de conexão só troca pelos 3 min. O motivo fica em `ConversationTurn::fallbackReason` (`quota`, `timeout`, `overloaded` ou `perMinute`). Sem mais leve (OpenAI, Claude), as novas tentativas vão até o fim e o erro sai. `MALFORMED_FUNCTION_CALL`, `UNEXPECTED_TOOL_CALL`, `MALFORMED_RESPONSE`, resposta sem `content`, texto vazio, resposta final vazia (sem achados, sem propostas e sem `semConclusao`) e resposta **cortada ou recusada** (parada pelo limite de tamanho com chamadas ou na reserva; `refusal` e `schema_enforcement_failed` da Anthropic) → até 2 novas tentativas sem mexer no histórico. 429 por minuto (`retryDelay` ≤ 60 s): espera o tempo pedido e continua, com aviso na tela, até 4 vezes; depois, troca para o mais leve ou, sem ele, `AI_RATE_LIMITED`. 429 com `quotaId` diário (`…PerDay…`) → `AI_QUOTA_EXCEEDED` na hora, **sem prometer horário de liberação** (o `retryDelay` diário se mostrou enganoso), sugerindo trocar de modelo. Sinal de cobrança (402, `BILLING_DISABLED`) → erro claro. O tipo de plano só aparece no 429 (`FreeTier` no `quotaId`). Códigos: `AI_KEY_INVALID`, `AI_RATE_LIMITED`, `AI_QUOTA_EXCEEDED`, `AI_TIMEOUT`, `AI_BAD_RESPONSE`, `AI_TOOL_LIMIT`, `AI_BILLING`, `AI_PERMISSION_DENIED` (ferramenta não permitida nesta conversa, devolvida à IA, não ao usuário).

### 9.6 Índices, grafo, raio-x de mixins, nota de saúde e travamentos (D4; ADR-0034)

**Índices** (P0, `warden-jarmeta::index`), montados na passagem completa do diagnóstico e guardados em `cache/jarindex/<sha256 do jar>.json`:
- pacote → jar → modid, descendo nos jars aninhados (`META-INF/jars/`, `META-INF/jarjar/`); pacote ambíguo é atribuído ao jar de topo (o mod que o usuário adicionou);
- config de mixin (`*.mixins.json`, de `fabric.mod.json`, `MixinConfigs` do `MANIFEST.MF`, `[[mixins]]` do `neoforge.mods.toml`) → mod.
Usados pelo console agrupado (§9.8), pelo padrão de falha de Mixin (§9.3), pela dependência inferida da busca do culpado (§9.7) e pelo agrupamento dos perfis do spark (§7.7). Para não ler cada jar inteiro só para calcular o hash a cada passagem, o cache também guarda o hash de cada arquivo já visto em `cache/jarindex/arquivos/<identidade>`; a identidade junta tamanho, data de modificação e o diretório central do zip (nome, tamanho e CRC-32 de cada entrada), e qualquer mudança no arquivo a muda (A-04).

**Grafo** (`warden-diagnostics::graph`): nós = itens do pack e dependências embutidas (marcadas "dentro de X"); arestas tipadas obrigatória, opcional/recomendada, incompatível (jar, API, lista curada), embutida, fornece (`provides`), inferida (busca do culpado ou log). Consultas P0: dependentes transitivos (`graph_dependents`), cadeia até um item adicionado pelo usuário (`graph_why_in_pack`, a partir do histórico de adições ou, sem ele, de quem não é dependência de ninguém), bibliotecas órfãs (`graph_orphans`). P1: `graph_focus` devolve o subgrafo de até 2 níveis em volta de um item para o desenho (§18). Ciclos de dependência viram um só nó. O que um mod Fabric pede num pack Forge ou NeoForge é procurado como no pré-teste, com `-` = `_` (§9.2). O grafo montado fica em memória por pack até mudar o inventário, um jar ou as arestas inferidas; se algum item ficou sem jar, vale por 5 minutos, para o Modrinth ser reconsultado. Consultas simultâneas do mesmo pack esperam uma montagem só (trava própria, pega sempre depois da do pack).

**Raio-x de mixins** (P1, `warden-mixin`; implementação própria a partir do protótipo do spike S-R5-1, sem o intermed, ADR-0056):
- Lê as configs de mixin (`package`, `mixins`/`client`/`server`, `priority`, `refmap`, `plugin`, `injectors.defaultRequire`) e os refmaps; abre cada classe de mixin com `cafebabe` (sem decodificar bytecode) e lê `@Mixin` (alvos e prioridade) em `RuntimeInvisibleAnnotations` e os injetores (`@Inject`, `@Redirect`, `@Overwrite`, `@ModifyArg(s)`, `@ModifyVariable`, `@ModifyConstant` e os do MixinExtras: `@WrapOperation`, `@ModifyExpressionValue`, `@ModifyReturnValue`, `@WrapWithCondition`, `@WrapMethod`) em `RuntimeVisibleAnnotations`, com o método-alvo e o `@At` traduzidos pelo refmap. Jars aninhados são obrigatórios (no Sodium NeoForge 26.3, todos os mixins estão no jar aninhado). `mods.toml` com parser TOML de verdade.
- **Ponto de aplicação** = classe-alvo + método-alvo + `@At` (tipo + alvo). Regras (R5A §5.5): `@Overwrite` de 2+ mods → alto; `@Redirect`/`@ModifyConstant` de 2+ mods no mesmo `@At` → alto; `@Overwrite` + injeção no corpo (`INVOKE`, `FIELD`, `CONSTANT`, `NEW`, `JUMP`) → médio; `@Redirect` + outro injetor no mesmo `@At` → médio; `@ModifyVariable`/`@ModifyArg(s)` de 2+ mods no mesmo `@At` → médio; `@Overwrite` + `HEAD`/`RETURN`/`TAIL` → baixo; só `@Inject` e os do MixinExtras → baixo.
- **Leitura** (S-R5-1 §9): só as configs do loader do pack; o `fabric.mod.json` em Forge/NeoForge só para mod Fabric via Sinytra Connector, e esses mods são marcados "nomes não comparados com os mods nativos" (nomes *intermediary* × SRG/Mojang) até a camada D; cópias aninhadas repetidas ficam com a de versão maior (no empate, a do jar que traz mais aninhados); config declarada e ausente no jar é ignorada; o ponto de `@ModifyVariable`/`@ModifyArg` inclui `ordinal`/`index`/`name`/`argsOnly` e o tipo do parâmetro. A config é lida com a tolerância do `Gson` que o Mixin usa (comentários e vírgula sobrando em lista). Classe com aninhamento que estouraria a pilha do leitor fica de fora como ilegível, e classe com mais de 50 mil alterações, como grande demais.
- **Opções desligadas** somem do cruzamento: `lithium:options`/`canary:options`/`radium:options` nos descritores de outros mods e as configs do pack (`config/<mod>.properties`, `modernfix-mixins.properties`, `sodium-mixins.properties`), com o nome da opção tirado do pacote do mixin; opções que não seguem o pacote vêm de `crates/warden-mixin/data/mixin-options.toml` (FerriteCore e afins).
- **Rebaixadores** (um nível, com o motivo): todos os mixins envolvidos têm `plugin` ("pode ser desligado pelo próprio mod"); o mixin de um mod referencia classes do outro, fica numa config/pacote `compat`, ou o mod declara o outro como dependência ou recomendação ("compatibilidade intencional"; não vale quando o outro é biblioteca, como Fabric API, Architectury e Forgified Fabric API); o plugin ou as classes `*Config*`/`*Plugin*`/`*Compat*` citam o outro mod; o par está em `mixin-known-compatible.toml` (dados iniciais: Lithium/Radium/Canary × Redirected, ModernFix × Redirected, ModernFix × Noisium, STFU × Charm). `@Redirect` + `@Inject` no mesmo ponto é baixo. **Elevadores:** o par está em `known-conflicts.toml`; o último travamento citou uma das configs envolvidas (evidência = linha do log); `require`/`defaultRequire ≥ 1` no ponto disputado. MixinSquared presente baixa a confiança do raio-x inteiro (um mod pode cancelar mixins de outro).
- Ordem prevista de aplicação pela prioridade (menor aplica antes; padrão 1000). Alvos em outros mods (não só no jogo) entram naturalmente.
- Saída: inventário por mod (configs, classes, alterações por tipo, alvos) e sobreposições; `W_MIXIN_OVERLAP` para as de risco alto ou médio depois dos rebaixadores (a proposta do S-R5-1 de levar só as de risco alto a Problemas está pendente do dono, SPEC §10; a gravidade mínima fica num dado). Leitura paralela por jar; cache num **arquivo binário único** por conjunto de hashes dos jars em `cache/xray/`.

**Nota de saúde** (P1, `warden-diagnostics::health`): função pura sobre os achados, as sessões, o raio-x, as atualizações e os tempos, com pesos e tetos em `data/health-score.toml` (tabela da SPEC T14). Os ids ignorados do pack (`[diagnostics] ignored` de `.warden/project.toml`) também são entrada: o motivo ignorado não tira pontos e vai para uma linha à parte. "Sem versão nova" não é achado e tem id próprio, `H_NO_NEW_VERSION|<caminho>` (`HealthReason::NoNewVersion.ignoreId`), gravado pelo mesmo `diagnostics_ignore` (ADR-0091). Testes de propriedade: acrescentar um achado nunca aumenta a nota; ignorar nunca a diminui, e desfazer devolve a anterior. Resultado `{ nota, faixa, linhas: [{ categoria, pontos, motivo, link }] }`, guardado por pack em `packs.json` para a coluna Saúde de Meus packs (sem recalcular ao listar).

**Assinatura e travamentos** (P0, `warden-diagnostics::signature`): assinatura = id da regra do catálogo + tipo de exceção (a causa mais profunda, sem as `Suppressed:`, só do mesmo registro do log que o achado) + primeiro frame de mod normalizado (métodos injetados ou fundidos pelo Mixin incluídos; sem números de linha, endereços, classes geradas, ids de sessão e contadores do Mixin, coordenadas, UUIDs nem caminhos; bibliotecas, Java e launcher nunca são frame de mod) + mods citados + sujeito do achado (parâmetros da `key`, descrição e entidade ou bloco do crash report, configs de mixin do frame injetado, ponto da queda quando o jogo quebrou acima do frame de mod, config ou alvo de uma falha de mixin, primeiro elemento com erro do bloco `Registry loading errors:` do `latest.log` na queda ao carregar os registros), com hash estável e versionado (`SIGNATURE_VERSION`, hoje 7; uma versão nova recalcula a assinatura das sessões ao listar). Sem frame de mod, o frame da queda (primeiro frame fora do Java, das bibliotecas e das classes que só conferem e lançam, como o `Preconditions` do Guava, ou a pilha do `-- Head --` quando a exceção não tem pilha). O corpus adversário de relatórios reais (`tests/corpus-assinatura/`) prova a regra: mesmo grupo ⇔ mesmo hash. `crashes_list` agrupa as sessões que travaram por assinatura, com contagem, primeira e última data, versões do pack (pelo hash da árvore registrado na sessão), a situação ("causa encontrada" quando há achado determinístico; "não voltou a acontecer desde a versão X" quando sessões posteriores daquela árvore fecharam normalmente) e as ligações com a busca do culpado e as conversas.

### 9.7 Busca do culpado (P1; ADR-0031)

`warden-bisect` (algoritmo puro) e `warden-app::bisect_session` (orquestração):

1. **Entrada:** grafo (§9.6) já com as arestas inferidas (inclusive as do log desde o início: `Mod X requires Y` no NeoForge/Forge e `requires … of mod '…'` no Fabric; uma aresta nova recalcula a ordem e recomeça sem repetir as rodadas 0 e 1; em pack com Sinytra Connector, também as dependências do `fabric.mod.json`; `fabric-api` e `fabric_api` são o mesmo mod), a assinatura do problema (de uma sessão ou escolhida: travou ao abrir, travou no mundo, linha do log, modo assistido) e as listas de sempre ligados (loader e bibliotecas de que todos dependem) e de desligados (ferramentas do jogador, salvo suspeitas).
2. **Ordem topológica estável** do grafo de obrigatórias (desempate: bibliotecas primeiro, depois id em ordem alfabética); todo prefixo é fechado por dependência.
3. **Rodada 0:** pack inteiro, até 3 tentativas; mede W (tempo até "entrou no mundo", base da estimativa: rodada ≈ W + 20 s quando passa, ≈ W quando falha; 1 culpado = ⌈log₂ n⌉ + 4 rodadas; dupla = ⌈log₂ n⌉ + ⌈log₂ k⌉ + 5, com k = posição do segundo mod na ordem; S-R5-3 §8) e estima a taxa de reprodução *p*. Se não reproduzir, para. Abaixo de ~30%, recomenda não seguir; entre 30% e 100%, cada "passou" é repetido `⌈ln 0,05 / ln(1−p)⌉` vezes.
4. **Rodada 1:** só os sempre ligados. Se falhar igual, a causa não é um mod.
5. **Busca binária no tamanho do prefixo** (`lo` = maior que passou, `hi` = menor que falhou) até `hi = lo + 1`; o item na posição `hi` é o último membro necessário.
6. **Minimização para pares** (variante do *ddmin*): repete a busca só entre os itens antes do encontrado, com ele sempre ligado, até o conjunto mínimo.
7. **Confirmação:** só o conjunto mínimo (deve falhar) e o pack sem ele (deve passar). Se o pack sem ele falhar igual, existe outro culpado: oferece continuar a busca sem o primeiro.
8. **Veredito de cada rodada** pela assinatura (§9.6): `Passed` (chegou ao marcador de sucesso e ficou estável por 20 s), `FailedSame`, `FailedOther` (inconclusiva, como o `skip` do `git bisect`), `Timeout`, e no modo assistido `UserYes`/`UserNo`/`UserSkip` (o jogo que trava sozinho é `FailedSame` sem perguntar; o que fecha com código 0, sem crash report nem sinal de falha pode ter sido fechado pela pessoa: com a pergunta já aberta, o app continua esperando a resposta sem o jogo; antes da pergunta, é `UserSkip`; o servidor local que sai sozinho antes do "Done", com qualquer código, é `FailedSame`). `NoClassDefFoundError`/`ClassNotFoundException` de um pacote de mod desligado vira aresta inferida e a rodada é refeita, menos quando a falha já tem a assinatura do problema com um sinal que a identifica (não "travou", "saiu", falha de carregamento nem de dependência, nem sinal sem exceção): aí é `FailedSame`, porque um mod pode registrar a classe que faltou e seguir. "Congelou" = jogo vivo e calado (abaixo). Monotonicidade quebrada (prefixo maior passa depois de um menor falhar) para a busca com explicação. D7 (S-R5-3 §5 e §14): **sinais de falha têm prioridade** sobre os de "pronto" (§7.4); `Couldn't place player in world` é falha ao entrar no mundo **sem crash e sem o processo fechar**; `OutOfMemoryError` em qualquer thread, `Mixin apply … failed` (assinatura = `.mixins.json` + alvo; em nível `WARN` não é falha: a config é opcional e o jogo segue sem o mixin, e o mesmo vale para o tempo de carregamento da §7.7; a assinatura da D-06 que aponta um mixin só entra na comparação quando a rodada parou num mixin da mesma config), `Incompatible mods found!`, `MissingModsException`, `DuplicateModsFoundException` e crash report novo são falha; Java errado (`UnsupportedClassVersionError`, `Unsupported major.minor version`, `ClassCastException … URLClassLoader`) é problema de ambiente e para a busca. A assinatura da rodada = âncora + primeira exceção depois dela, com números trocados por `#` (a primeira exceção do log pega ruído, como o 401 do perfil offline). Ao ver o sinal, o supervisor encerra o jogo na hora. **Jogo vivo e calado** (travamento e falta de memória no NeoForge): sem linha nova depois de `Starting integrated minecraft server` (ou `Connected to a modded server`) e sem `logged in` em N s = "travou", e o Warden encerra o processo; N = 3× o intervalo entre essas duas linhas na rodada de controle, mínimo 60 s.
9. **Ambiente de cada rodada:** `instances/<pack-id>/bisect/` materializada com o subconjunto (§8.2 item 11); mundo de teste copiado para uma pasta descartável; cliente 1.20+ entra no mundo por Quick Play (§7.8); versões anteriores, ou problemas de servidor, usam o servidor local (§7.6) só depois do aceite do usuário (D-13: o pack só com os itens de servidor em `bisect-base/server/`, com o servidor do loader instalado; cada rodada recria `bisect/server/` com os mesmos itens desligados, liga a instalação, copia o mundo de teste gerado sem mods (o mesmo das rodadas com Quick Play) para `world` e fecha o servidor no fim; o "entrou no mundo" é o `logged in with entity id` do log do servidor, e as linhas dos dois lados vão para o mesmo acompanhamento); Forge 1.12.2 com `-Dfml.queryResult=confirm` (e as faixas com `StartupQuery`, a confirmar); Fabric e Quilt com `-Dfabric.noGui=true`; `options.txt` com `onboardAccessibility:false` (1.21+); Forge 1.20.1 com `showLoadWarnings = false` em `config/forge-client.toml`; a pasta do mundo existe antes de abrir; o mundo de teste é gerado sem mods (servidor vanilla da mesma versão, semente fixa) e copiado a cada rodada. Marcadores por faixa vêm do spike S-R5-3 (§7.4).
10. **Estado** em `instances/<pack-id>/state/bisect.json` depois de cada rodada (ordem, `lo`, `hi`, resultados, assinatura, tempo), pela escrita atômica da §15; estragado, continuar é recusado (`STATE_UNREADABLE`), mas uma busca nova começa e o substitui; o que não dá para continuar é recusado antes de copiar o pack; o arquivo anota o pack em que as rodadas foram feitas (`pack`, opcional: Minecraft, loader com a versão e o SHA-256 de cada mod da base e da base do servidor) e, com ele mudado, continuar é recusado depois da cópia (`PACK_CHANGED`), sem mexer no arquivo: configs não contam, nem os itens que "continuar sem" tirou, e as buscas sem a anotação continuam; **pausar** espera o fim da rodada atual; **cancelar** (desde o preparo) encerra o jogo pelo Job Object, apaga `bisect/` e `bisect-base/` e guarda o resultado parcial; uma busca nova interrompida antes da primeira gravação só apaga a cópia, e a busca guardada antes fica como estava. Pasta que o sistema não deixa apagar vai para o registro do app, sem virar erro. Os registros das rodadas ficam em `state/bisect-logs/<busca>/`, só os da busca guardada: uma busca nova apaga os das anteriores, depois da primeira gravação dela. Progresso por `OperationEvent::Round` e `game-state = bisecting`.
11. **Resultado** `{ culpados, confianca, rodadas: [...], duracao }`, ligado à assinatura em Problemas → Travamentos e disponível à IA (`get_bisect_result`).

### 9.8 Console agrupado (P1)

`warden-diagnostics::console`, sobre as `LogLine` do supervisor (o `output.log` continua bruto):
- **Atribuição** de cada linha a um mod, nesta ordem: jar no frame do stack trace (Forge 1.17+: `~[arquivo.jar%23NN!/:versão]`), módulo no frame (NeoForge 1.20.5+: `TRANSFORMER/modid@versão/`), nome do *handler* do mixin no Fabric (`handler$<uid>$<modid>$<método>`), "Mixins in Stacktrace", config de mixin citada na mensagem (ou o `for mod <id>` do próprio Mixin), nome do logger (quando é um modid conhecido; classes abreviadas como `ne.ne.ne.co.X` pelo mesmo índice) e índice pacote → mod (§9.6). Sem sinal: grupo "Desconhecido"; classes do jogo e do loader: "Jogo e loader".
- **Normalização:** números, coordenadas, UUIDs, hexadecimais e caminhos viram marcadores (`Missing texture for {id} at {n}`); o hash do modelo agrupa repetições com contagem, primeira e última hora. Identificadores de código não são ruído e ficam como estão: nomes intermediary (`class_1937.method_8320`), SRG (`func_72838_d`, `field_70170_p`, `p_12345_`), classes internas (`Foo$1`), as referências de mixin em qualquer caixa (`create.mixins.json:client.MinecraftMixin`, `mymod.mixins.json:MixinFoo`) e as linhas de frame do stack trace inteiras (com o número da linha), então stack traces e falhas de mixin diferentes nunca se fundem num item. Um id de recurso (`minecraft:block/stone`) é dado do jogo e vira `{id}` (é o que junta as repetições do CA-T13-12); só conta como id o `namespace:caminho` todo em minúsculas cujo namespace não é um arquivo (`*.json`) e que não continua como nome de código (`mod:pacote.Classe`, `mod:pacote$Interna`).
- **Stack trace** é um item só, recolhido, com a primeira linha de mod em destaque (pulando frames do Java, do jogo e do loader).
- **Ruído conhecido:** `data/log-noise.toml` (mesmo formato do catálogo de padrões) marca linhas inofensivas ("comum, geralmente inofensivo").
- A interface recebe os grupos já calculados, atualizados em lotes; nada de agrupamento no frontend. D-09: o agrupador de cada sessão lê o `output.log` a partir de onde parou (com o jogo aberto, a interface pede de novo a cada segundo; só as últimas 3 sessões ficam em memória) e devolve os itens só dos grupos abertos, até um limite ("Mostrar mais"); a forma da linha é reversível (os valores trocados ficam por ocorrência), então "Copiar" devolve as linhas originais. **Teto de memória**, coerente com o console linha a linha (50.000 linhas): todas as ocorrências contam, e o texto de cada uma fica guardado até a sessão juntar 50.000 ocorrências ou 32 MiB de texto; depois disso cada item guarda a primeira vez, o começo que já tinha e as 50 últimas (as do meio dão lugar às novas). A sessão guarda no máximo 50.000 itens (os de informação param em 40.000 e 24 MiB, para sobrar lugar para erros, avisos e stack traces); uma forma nova além disso conta no grupo, mas não vira item, e a tela avisa quantas ficaram de fora. "Copiar" de um grupo diz quando parte das repetições ficou só no log completo; "Salvar em arquivo…" lê o `output.log`, não a memória. Medido (testes `desempenho_*` e `console_memoria` da `warden-diagnostics`): em release, 50.000 linhas agrupadas em 59 ms e 300.000 em 281 ms, com a tela montada em menos de 2 ms e a busca em 6 ms; no build de depuração, 50.000 em cerca de 0,6 s. Com 1 e 2 milhões de linhas (em release, com um alocador que conta os bytes vivos): a memória que fica com o agrupador é 22 MiB nos dois casos (antes do teto, cerca de 90 bytes por linha: 36 MiB com 400.000 e 179 MiB com 2 milhões), ler e agrupar leva 1,7 s e 3,2 s, montar a tela 1,3 ms, buscar 15–20 ms e copiar um grupo de 87.480 linhas 43 ms. A medição cobre a leitura do texto pelo `LogParser` (em pedaços, como a do `output.log`), o agrupador e a montagem da resposta da tela (grupos, itens de um grupo aberto, "Só problemas", busca); não cobre o desenho na WebView, que recebe no máximo 200 itens por grupo numa lista virtualizada. O teto vale por sessão (até 3 ficam em memória). "Só problemas" esconde também o ruído conhecido.

## 10. Configs

- Toda edição estruturada acontece no Rust (`warden-configs`); a interface recebe a árvore e devolve uma lista de edições `{ caminho, novoValor }`. A interface nunca regrava o arquivo inteiro, exceto no editor de texto, onde o conteúdo é o texto do próprio usuário.
- Formatos e bibliotecas:

| Formato | Leitura/edição | Observação |
|---|---|---|
| TOML (Forge/NeoForge e outros) | `toml_edit` | Comentários `#Range`, `#Allowed Values`, `#Default` viram metadados da chave. |
| JSON / JSONC / JSON5 | `jsonc-parser` 0.34 (feature `cst`; ADR-0054, escolhido na C-01) | Preserva comentários, vírgulas e formatação. A edição estruturada só altera chaves que já existem. |
| `.properties` | parser próprio por linha | Comentários `#`/`!`, continuação `\`, escapes `\uXXXX`. |
| `.cfg` do Forge antigo | parser próprio por linha | Prefixos `S/I/B/D/C/M`, categorias aninhadas, listas `< >`. |
| `options.txt` | parser próprio por linha | Preserva ordem e linhas desconhecidas. |
| YAML | só editor de texto na v1 | Formulário é P2 (`yaml-edit` a avaliar). |

- Invariantes testados para cada formato com um corpus de arquivos reais (`crates/warden-configs/tests/corpus/`): ler e gravar sem edição = bytes idênticos; uma edição = diff de uma linha (ou do trecho do valor; numa lista, só das linhas dos itens que mudaram, também ao trazer uma chave do teste e ao juntar as mudanças do jogo); comparação semântica ignora formatação.
- Arquivos acima de 2 MB ou fora de UTF-8 não passam pelos parsers: vão só para o editor de texto, com o motivo (C-01; SPEC T12).
- Concorrência otimista: `config_read` devolve `{ conteúdo, hash }`; `config_write` exige o `hash` esperado e falha com `FILE_CHANGED_ON_DISK` se o arquivo mudou.
- Escrita no pack pela `PackTransaction` (§6.5); escrita na instância com gravação atômica (sem `refresh`).

### 10.1 Busca, formulário em camadas, padrões e validação (D4; R5B §2)

- **Busca em todas as configs** (P0, `warden-configs::index`): ao abrir o pack (e ao trocar a origem para a instância), varre `config/`, `defaultconfigs/`, `kubejs/config/`, `options.txt` e os demais arquivos de texto e guarda uma entrada por chave `{ arquivo, caminho da chave, valor, comentário, rótulo traduzido?, modid?, linha }`; arquivos sem parser são indexados por linha. Cada valor ou linha entra com até 64 mil caracteres (65.536) e cada comentário com até mil; o que passa disso não é buscado, sem aviso. Para 500 configs, ~50 mil entradas em memória. Busca por palavras, sem acento e sem diferenciar maiúsculas, com pontuação nome da chave > rótulo > comentário > valor, por um *matcher* aproximado (`nucleo-matcher`). Atualização incremental por um observador do próprio índice, que avisa a interface por `config-index-changed` e só refaz a busca. No pack ele não emite `pack-changed`: a gravação do Warden é avisada pelo comando e a edição por fora, pelo vigia da §15; na instância, que não tem vigia, emite o das configs. Limites aceitos: se o vigia do pack não puder ser ligado, ou se a edição por fora cair na folga depois de uma escrita do Warden, a árvore só é relida ao reabrir a seção ou na próxima mudança. Cada busca digitada cancela a digitada anterior da mesma origem; a lista do filtro "Mudou do padrão" sem texto, sempre ativa na tela, só é cancelada por outra igual. `config_search` devolve os resultados agrupados por arquivo, com a linha, até 500 ao todo e 50 por arquivo; só com o filtro "Mudou do padrão", sem texto, devolve todos os arquivos alterados, com um resultado de cada e o total.
- **Metadados em camadas** (P1) para cada chave, `ConfigField { caminho, tipo, valor, padrao?, faixa?, opcoes?, descricao?, rotulo?, confianca, origem }`, na ordem: (1) metadados explícitos do arquivo (`Range`, `Allowed Values`, `Default`, `[range: … default: …]`, `Min`/`Max`, `Valid values`, prefixo de tipo do `.cfg`), confiança alta; (2) tipo pelo valor; (3) frases do comentário (`Defaults to X`, `between X and Y`, cores `#RRGGBB`), confiança baixa, marcadas "deduzido"; (4) rótulo e ajuda do arquivo de idioma do jar (`warden-jarmeta::lang`), procurando as chaves dos padrões conhecidos (NeoForge `<modid>.configuration.<chave>` e `.tooltip`; AutoConfig `text.autoconfig.<nome>.option.<campo>`; owo `text.config.<nome>.option.<campo>`; MidnightLib `<modid>.midnightconfig.<campo>`), `pt_br.json` antes de `en_us.json`. Camadas 5 (bytecode) e 6 (dicionário curado) são P2.
- **Só texto** quando: a leitura de teste não volta byte a byte (o Warden lê, regrava em memória e compara), YAML, SNBT, scripts, `.json` de datapack, estruturas profundas (o nó vira "editar este trecho como texto") e arquivos acima de 2 MB.
- **Padrões** (P1, camada A): do comentário (`Default:` do NeoForge com faixa; `[default: …]` do `Configuration` do Forge antigo); `config_restore_default` grava só a linha da chave (ou o arquivo inteiro, com diferença). Camadas B e C (padrões gerados por servidor e por cliente limpos, em `cache/defaults/<hash do conjunto de mods>/`) são P2.
- **Validação de faixa** (P1): na passagem rápida do diagnóstico, cada valor é conferido contra a faixa e os valores permitidos do arquivo → `W_CONFIG_RANGE` com **Restaurar padrão** quando há padrão.

### 10.2 Scripts KubeJS e CraftTweaker (P1; ADR-0037)

`warden-scripts`:
- **Detecção:** versão do KubeJS (5, 6, 7, 8 por faixa) e do CraftTweaker pelos jars do pack (`warden-jarmeta`); a interface mostra "KubeJS 6 · Forge 1.20.1".
- **Trechos prontos** por versão em `crates/warden-scripts/data/snippets/*.toml` (KubeJS: `ServerEvents.recipes`, `ServerEvents.tags`, `StartupEvents.registry`, `ItemEvents.tooltip`; CraftTweaker: `craftingTable.addShaped` e afins).
- **IDs** de itens, blocos e tags dos jars (`assets/*/models/item/*.json`, `data/*/tags/**`, `data/*/recipes/**`), com cache por hash; o SHA-256 dos jars que não estão no cache de downloads fica na memória enquanto o tamanho e a data do arquivo não mudam; itens registrados só por código ficam de fora (limitação documentada). Com o jogo aberto e o KubeJS 7, também `/api/registries/.../keys` e `/api/tags/...` do servidor web local.
- **Erros:** `logs/kubejs/{startup,server,client}.log` (KubeJS) e `logs/crafttweaker.log` ou `crafttweaker.log` na raiz (1.12.2; confirmado nos golden logs) da instância de teste, com arquivo e linha; com KubeJS 7 e o jogo aberto, `GET /api/console/server/errors` e o WebSocket de console. Com o servidor local aberto, também os mesmos logs da pasta dele (`instances/<pack>/server/`), sem repetir um erro que os dois lados registraram; o `server.log` do KubeJS é o do servidor, e em "Só o servidor" valem só os logs dele.
- **Recarregar:** KubeJS 7 com o jogo aberto → `POST /api/reload/server` (ou `/startup`) em `127.0.0.1:<porta>`, com o token lido de `kubejs/config/web_server.json` **da instância de teste**, só no Rust (nunca vai para a interface nem para registros); servidor local aberto → `kubejs reload server_scripts` (KubeJS 6), `reload` (KubeJS 7 e CraftTweaker moderno) pelo stdin, e a resposta são as linhas que o servidor escreve no console do teste logo depois; outros casos → o comando certo para copiar. CraftTweaker 1.12.2 não tem recarga oficial: a interface diz "reinicie o jogo".
- **Script salvo com o teste aberto:** vai para a instância de teste, sem apagar uma mudança feita direto nela, e, com o servidor local do "Testar como servidor" aberto, para a pasta dele, onde ninguém edita e a cópia sempre substitui (menos os scripts de cliente). Em "Só o servidor", vai só para a pasta do servidor, e a origem Instância não recarrega: o servidor usa os scripts do pack. Com o jogo e o servidor abertos, recarregar pelo console deixa antes as pastas de scripts do servidor iguais às da instância: copia os dela e apaga os que ela não tem, menos os que o pack põe só no servidor. Todo teste com servidor começa apagando da pasta dele os scripts que não estão no manifesto da materialização, antes de copiar o pack: um script que só existia na instância não passa para o teste seguinte. Os servidores da busca do culpado e da validação do pacote para servidor não recebem scripts nem comandos daqui.
- **Editor:** CodeMirror 6 com `@codemirror/lang-javascript` (MIT); ZenScript por `StreamLanguage` com gramática própria baseada na TextMate MIT do `Yesterday17/ZenScript` (atribuição em `THIRD_PARTY.md`); autocompletar de IDs por `@codemirror/autocomplete`. Autocompletar completo com `tsc` 7 `--lsp --stdio` e ProbeJS é P2.
- **Abrir no VS Code:** procura o `code` no PATH e nos caminhos padrão do Windows; abre a pasta da instância de teste.

## 11. Versionamento

`warden-versioning` sobre `git2` (libgit2 compilada junto, sem depender de git instalado; ADR-0015):

- **Packs criados pelo Warden:** branch única `main`, com commits de só dois tipos: o ponto inicial ("Pack criado") e "Versão X.Y.Z" (cada "Salvar versão"). Assim, "alterações não salvas" = diferença entre a árvore de trabalho e o último commit.
- **Packs importados que já são repositórios git** (branch com outro nome, histórico próprio, commits feitos fora do Warden): o Warden usa a branch atual sem renomear; "última versão salva" = a tag `v<SemVer>` mais recente alcançável a partir de `HEAD` (sem tag: nenhuma versão salva); "alterações não salvas" = diferença entre a árvore de trabalho e `HEAD`; o changelog e a sugestão SemVer comparam com a última versão salva. Repositório em estado especial (HEAD destacado, merge ou rebase em andamento, conflitos) bloqueia escritas no pack com explicação até ser resolvido por fora. Packs não versionados recebem repositório novo com o ponto inicial "Pack importado".
- **Comparação com a pasta:** a libgit2 só lê os arquivos cujos data e tamanho diferem do índice; com commits feitos por fora depois da última versão, só os que mudaram desde ela. Com o índice diferente do último commit, a comparação lê todos. Os nomes são comparados com a caixa exata também no Windows (um arquivo renomeado só na caixa entra na versão com o nome novo, o mesmo do índice do packwiz), sem mudar o `core.ignorecase` do repositório, que o `.gitignore` também usa (`/saves/` continua a excluir `Saves/`).
- **Dados do jogo:** um arquivo novo (fora do último commit) de `saves/`, `screenshots/`, `logs/` ou `crash-reports/` não entra nas alterações, nas versões nem nos pontos de segurança, mesmo sem regra no `.gitignore` (uma versão antiga pode não ter), a menos que o pack já o distribua (o arquivo no `index.toml` de agora ou no do último commit, ou a pasta inteira onde ele está, como um mundo de exemplo) ou que uma linha `!` do `.gitignore` que cite a pasta o libere. Depois de cada `refresh`, a `PackTransaction` tira do índice o que a mesma regra deixa de fora (ADR-0335).
- **Tags anotadas** `vX.Y.Z` com o changelog da versão como mensagem.
- **Pontos de segurança:** commits fora da branch, referenciados por `refs/warden/safety/<data-hora>-<motivo>`, com a árvore de trabalho no momento: tudo o que o `.gitignore` não exclui, mais o que já está no histórico. Lista canônica de quando são criados: restaurar versão; limpeza de higiene; atualizar todos; remover dois ou mais itens; substituir um item por outro de outra fonte; trazer mudanças do teste que sobrescrevem arquivos do pack. Remover um item só não cria ponto. Ao **remover** itens (um ou vários), o arquivo que a pessoa colocou (local, link direto ou `.pw.toml` ilegível) e que nenhuma versão salva guarda como está no disco (`PackRepo::kept_in_versions`) vai para a Lixeira do sistema depois da transação, como na limpeza (§6.4, ADR-0081); pontos de segurança e commits sem versão não contam.
- **Restaurar versão:** cria ponto de segurança; calcula a lista de operações (escrever/apagar) para a árvore de trabalho ficar igual à da versão (arquivos ignorados pelo `.gitignore` da pasta, pelo da raiz da versão de destino ou pelo do último commit não são tocados, a menos que estejam no último commit ou no destino, nem entram no ponto de segurança, para um mundo não ser copiado para o `.git`; o do último commit conta porque, depois de voltar para uma versão antiga, o da pasta é o antigo; já o arquivo ignorado que ocupa um caminho do destino entra no ponto antes de ser trocado); aplica com gravações atômicas; em falha, reaplica o ponto de segurança. Onde o git compara sem a caixa (`core.ignorecase`, Windows), a pasta que o destino escreve com outra caixa é renomeada em dois passos, que também se desfazem. O nome provisório entre os dois (`.warden-case-*.<nome de antes>.warden-tmp`) guarda o nome antigo: se o Warden for encerrado ali, ele é devolvido ao abrir o pack (com a trava de escrita) ou antes da próxima volta, e o "Limpar" não oferece essa pasta. Não move branch nem tags. A pasta de preparação que uma volta interrompida deixou na raiz (`.warden-restore-*.warden-tmp`) nunca conta como arquivo do pack, mesmo sem a regra no `.gitignore`, e a próxima volta que der certo a apaga; antes disso não, porque ela pode guardar reservas que não voltaram.
- **Changelog:** compara os `.pw.toml` da última versão salva (lidos dos blobs) com os atuais: mesmo projeto por `[update.modrinth].mod-id` ou `[update.curseforge].project-id` (ou caminho, para link/local) → atualizado se a versão mudou; senão adicionado/removido. Nomes de versão legíveis pelo `VersionNameResolver` (cache do Modrinth ou API da CurseForge, no momento de salvar); recuo: nome do arquivo. Configs: lista de arquivos alterados fora de `mods/`, `resourcepacks/`, `shaderpacks/`.
- **Sugestão SemVer:** regras de SPEC T16, implementadas como função pura testada.
- **CHANGELOG.md:** cada versão acrescenta no topo:

```markdown
## 1.3.0 — 2026-10-01

Notas livres do usuário.

### Atenção
- Mods removidos podem apagar blocos ou itens de mundos existentes. Faça backup antes de atualizar.

### Mods adicionados
- Sodium 0.6.0 (Modrinth)

### Mods removidos
- OptiFine HD U I6 (arquivo local)

### Mods atualizados
- Lithium 0.14.1 → 0.14.3

### Resource packs e shaders
- …

### Configurações alteradas
- config/sodium-options.json
```

- **Identidade dos commits:** nome do autor do pack; e-mail `<login>@users.noreply.github.com` se o GitHub estiver configurado, senão `warden@localhost`.
- **Versão final:** marcar uma versão salva como final cria `refs/warden/final/vX.Y.Z` apontando para o commit da versão (não muda a árvore nem conta como alteração); desmarcar apaga a referência, só enquanto a versão não foi publicada. Se só essa marca falhar em "Salvar versão", a versão continua salva e volta com `isFinal: false`; a pessoa a marca depois, no Histórico.

### 11.1 Publicação no GitHub (ADR-0028)

O GitHub distribui o pack: os jogadores apontam o packwiz-installer-bootstrap para `https://raw.githubusercontent.com/<dono>/<repo>/main/pack.toml` e recebem só o que foi publicado. A branch de trabalho local **nunca** é enviada.

1. **Plano (`publish_plan`)** para uma versão final:
   - árvore da versão lida do commit da tag e montada em staging pela exportação (§12, origem "versão salva"): `pack.toml`, `index.toml` e os arquivos do índice;
   - higiene (§6.4) e **varredura de segredos** na árvore (padrões da tabela da §9.4, os valores atuais do armazenamento de segredos e, pelo nome, `kubejs/config/web_server.json`): achado bloqueia com `PUBLISH_SECRET_FOUND`, apontando arquivo e linha. Se o cofre não entregar uma das chaves guardadas, o plano e a publicação param com o erro dele, que diz qual chave, antes de enviar qualquer coisa: a varredura sem ela não vale;
   - avisos (não bloqueiam): mods da CurseForge com distribuição bloqueada, com a oferta de troca quando o mesmo arquivo existe no Modrinth (`version_files` por SHA-1); D7 (ADR-0051): mods **só da CurseForge** (referência `metadata:curseforge` sem equivalente no Modrinth), com a troca pelo mesmo arquivo (`version_files` por SHA-1) ou, sem ele, pela versão compatível do mesmo projeto achada pela regra de deduplicação da busca combinada (§17), mostrada antes de trocar; versão não testada (nenhuma sessão de teste "fechou normalmente" cuja árvore do pack, registrada na sessão, seja igual à da versão); diagnóstico rápido com erros;
   - **notas da versão**: o gerador de changelog com base na **última versão publicada** (não na última salva), com "Atenção" quando houver remoção perigosa (SPEC T16), mais as notas livres.
2. **Publicar (`publish_run`)**:
   - acrescenta à árvore em staging o `CHANGELOG.md` de publicação (notas de todas as versões publicadas, a mais nova no topo) e `.gitattributes` com `* -text`;
   - cria um commit com essa árvore na **linha de publicação** local `refs/warden/publish/main` (pai = publicação anterior; mensagem "<Nome do pack> X.Y.Z") e a tag anotada local `refs/warden/publish-tags/vX.Y.Z` com as notas;
   - envia o commit para `refs/heads/main` e a tag para `refs/tags/vX.Y.Z` pelo protocolo "smart HTTP" do git, sobre a `warden-http` (ADR-0059; a `git2` só monta o pacote de objetos), com credencial em memória (`x-access-token` + token do armazenamento de segredos, §14). O token nunca vai para a URL do remoto nem para `.git/config`;
   - cria a **GitHub Release** (`POST /repos/{dono}/{repo}/releases`, `tag_name = vX.Y.Z`, `name = "<Nome do pack> X.Y.Z"`, `body` = notas; acima de 120.000 caracteres, o começo delas em linhas inteiras e o link do `CHANGELOG.md` da tag, que fica completo);
   - devolve o link do `pack.toml`, o passo a passo para jogadores, o texto das notas e o id da Release, que a E-04 usa para anexar a instância pronta para o Prism (§12.3).
   Uma falha antes do envio não deixa nada no remoto; uma falha depois do envio e antes da Release deixa a publicação marcada como "Release pendente", e "Tentar de novo" (`publish_retry_release`) cria só a Release. As referências locais só mudam depois do envio aceito, nesta ordem: Release pendente, ponta da linha e, por último, a tag de publicação; se a gravação parar no meio, a versão ainda não conta como publicada, e a nova tentativa reconhece o envio que já está no GitHub e termina o registro, sem enviar de novo.
3. **Repositório (`github_setup`, primeira publicação):** `GET /user`; criar com `POST /user/repos` e `private: false` (padrão, recomendado: o link só funciona para jogadores em repositório público) ou `private: true` ("só backup"); ou vincular um existente (`GET /repos/{dono}/{repo}` informa a visibilidade). O repositório e a visibilidade ficam em `packs.json`.
4. **Estado:** "publicada" = existe `refs/warden/publish-tags/vX.Y.Z`. As tags de trabalho `vX.Y.Z` (locais) e as de publicação (remotas) não colidem, porque as locais nunca são enviadas.
5. **Divergência:** o `main` remoto diferente da última publicação local → `REMOTE_DIVERGED`; "substituir o GitHub" só vale para o commit que a pessoa viu, e o próprio servidor recusa o envio se a `main` ou a tag já não for a lida (equivalente ao `--force-with-lease`, sem janela de corrida). A prévia só mostra a divergência que se repete numa segunda consulta (ADR-0078, item 3) e não a mostra quando o que está no GitHub é um envio anterior da mesma versão, feito aqui, que perdeu a resposta.
6. A API do GitHub usa `warden-http`; o `raw.githubusercontent.com` pode levar alguns minutos para refletir a publicação, e a interface avisa isso.

## 12. Exportação

1. Verificação de higiene (§6.4) e diagnóstico rápido.
2. Cópia de staging do pack (`cache/staging/<operação>/`), só com `pack.toml`, `index.toml`, `.packwizignore` e os arquivos não ignorados. Origem: a árvore de trabalho (estado atual) ou a árvore de uma versão salva, lida da tag pela `warden-versioning` (usada pela publicação, §11.1, e por "Exportar esta versão").
3. `packwiz refresh --build` na cópia; conferir zero diferença em relação ao pack (exceto hashes internos que o `--build` acrescenta quando `no-internal-hashes` estiver ligado).
4. Pré-visualização a partir do índice (tamanhos, contagens, alertas).
5. Saída: pasta (cópia de `pack.toml`, `index.toml` e dos arquivos do índice) ou `.zip` (crate `zip`, entradas de diretório presentes, ordem determinística, datas fixas, sem bits de permissão estranhos — corrige a issue #115 do packwiz).
6. Conformidade (nos testes e opcionalmente no app): packwiz-installer instala a partir da saída numa pasta vazia.

Link simbólico ou junção num arquivo do índice ou em `server-overrides/` não é seguido nem ignorado: a prévia, a análise e a exportação param com `LINK_IN_PACK` e o caminho do link em `path`.

Arquivo do índice que não existe mais na pasta do pack (apagado fora do Warden) para a prévia, a análise e a exportação do estado atual com `PACK_OUT_OF_DATE` e o caminho em `file`; é o mesmo código, sem `file`, de quando o passo 3 acha diferença.

Na instância do Prism, no `.mrpack` e no zip da CurseForge, só a cópia do passo 2 e o `refresh` do passo 3 precisam da trava do pack (`stage_prism` e `stage_format`; nas análises, `read_source`). As consultas às lojas, os downloads e a gravação no destino (`finish_*`, `analyze_*_files`) usam só o que foi lido: editar o pack nesse meio-tempo não muda o arquivo (§15).

O validador de `.mrpack` (E-02) aceita `env: "unknown"` e outros valores fora da especificação **na leitura** (a importação, §12.2, os encontra em arquivos reais) e **nunca** os gera.

### 12.1 Pacote para servidor (P1; ADR-0035)

`warden-export::server_pack`, a partir da mesma cópia de staging:
1. **Conteúdo comum às duas variantes:** itens cujo lado não é `client`; `config/`, `defaultconfigs/`, `kubejs/` sem `client_scripts/`, `scripts/`, datapacks globais, `server.properties` de referência (se o pack tiver um) e o conteúdo de `server-overrides/` (lido direto da pasta ou da versão salva, porque fica fora do índice, §6.4; sem lixo do sistema, `eula.txt` nem os arquivos que o Warden gera no pacote; com mods dentro, cada arquivo dela troca o do pack de mesmo caminho sem diferenciar maiúsculas, e fica o nome do pack); fora `options.txt`, `servers.dat`, `resourcepacks/`, `shaderpacks/`. `user_jvm_args.txt` com `-Xms`/`-Xmx` recomendados (comentado como o do instalador). `start.bat` e `start.sh` mínimos e próprios (inspirados nos casos tratados pelo ServerPackCreator, LGPL-2.1, sem copiar código): verificar Java, instalar o loader se faltar (`--installServer` ou o jar do Fabric; para Forge 1.17+/NeoForge, opcionalmente o `server.jar` do ServerStarterJar), **perguntar** a EULA a quem roda e iniciar.
2. **Variante "pelo link do pack"** (padrão): os scripts rodam `java -jar packwiz-installer-bootstrap.jar --bootstrap-no-update --bootstrap-main-jar packwiz-installer.jar -g -s server <link do pack>` antes de iniciar; o zip leva os dois jars fixados. Depois, copiam `server-overrides/` por cima do pack a cada abertura, menos o que o servidor muda sozinho, que só vai se ainda não existir no destino: `server.properties`, `ops.json`, `whitelist.json`, `banned-players.json`, `banned-ips.json`, `usercache.json` e o mundo (pasta de primeiro nível com `level.dat` ou `level.dat_old`, a cópia por onde o Minecraft abre o mundo quando o outro falta; é copiada ou pulada inteira, os scripts decidem antes de copiar e esses dois arquivos vão por último). Se a cópia falhar, o servidor não abre. Os arquivos de `server-overrides/mods/` (sem diferenciar maiúsculas no nome da pasta) vão no zip e contam como de terceiros, como na outra variante: sem a confirmação de licença, a geração para com `SERVER_PACK_NEEDS_CONFIRMATION`. Exige publicação (ADR-0028).
3. **Variante "mods dentro do zip":** os jars vêm do cache de downloads, conferidos pelo hash do índice; mods da CurseForge bloqueados passam pelo fluxo da T20; o mod que `server-overrides/` troca não é baixado nem pedido; arquivos de terceiros só entram depois da confirmação de licença.
4. **Validação opcional** (com a EULA aceita no Warden): descompactar em `cache/tmp/`, rodar o ciclo do servidor local (§7.6) até "Done" e parar; o resultado vai para a interface ("o servidor abriu em 34 s" ou o trecho do log que falhou).

Só as conferências das escolhas e a cópia do pack precisam da trava dele (`stage_server_pack`; na análise, `read_server_pack`). O endereço do loader, os jars do installer, a CurseForge, os downloads, inclusive os manuais, a gravação no destino e a validação vêm depois (`finish_server_pack`, `analyze_server_pack_files`) e não voltam ao pack: o Minecraft, o loader e o Java do pacote são os do `pack.toml` da cópia, e os arquivos de `server-overrides/` são os que a confirmação de licença contou (§15).

O zip é escrito e conferido no disco, num temporário ao lado do destino, e só com tudo certo recebe o nome final, sem sobrescrever; erro ou cancelamento apaga o temporário e deixa o destino como estava. Os jars são lidos da pasta materializada um por vez, aos pedaços: um pack grande não fica na memória.

### 12.2 Importação (P1; ADR-0035)

`warden-import`, sempre gerando um pack novo numa pasta escolhida e nunca alterando a origem:
- **Detecção** pelo conteúdo: `pack.toml` (vai para T04), `modrinth.index.json`, `manifest.json`, `instance.cfg` + `mmc-pack.json`, `minecraftinstance.json`.
- **`.mrpack`:** zip aberto com proteção contra *zip slip* (`files[].path` sem `..`, caminho absoluto ou letra de drive); `dependencies` → `pack.toml`; cada `files[]` do `cdn.modrinth.com` → metafile Modrinth (projeto e versão vêm do caminho da URL; senão, `POST /v2/version_files` por `sha1`, em lote); outros hosts → metafile em modo `url` com o hash; `env` → `side` pela tabela da §6.2 (valores desconhecidos → `both` com aviso); `optional` → `[option] optional = true` com `default = true` marcado para revisão; `overrides/` → arquivos do pack; jars em `overrides/mods/` identificados por hash no Modrinth e na CurseForge ou mantidos como arquivo local com aviso de licença; `client-overrides/` entra com aviso; `server-overrides/` → `server-overrides/` do pack.
- **Zip da CurseForge:** `packwiz curseforge import` numa cópia de staging (exige a chave; sem ela, `IMPORT_CURSEFORGE_KEY_MISSING` sem nenhuma requisição); depois, o lado é corrigido pelo Modrinth (SHA-1 → `/v2/version_files`) e os opcionais desligados viram revisão. A cópia é do plano (`ImportPlan`) e some com o último uso dele: `import_discard` (sair da página) no meio de `import_apply` não a apaga.
- **Desistir da leitura:** `import_analyze` manda o ID da operação pelo canal (`Started`, §4.3), e sair da página no meio da leitura a cancela por esse ID. Leitura cancelada termina em `CANCELLED`, sem plano guardado e sem cópia de staging. Se ela terminou antes de o cancelamento chegar, a interface descarta o plano que chega para uma página já fechada. `import_discard` apaga a cópia em `spawn_blocking` (§15), fora da thread da janela.
- **Prism/MultiMC:** `mmc-pack.json` dá Minecraft e loader; `mods/.index/*.pw.toml` viram metafiles quase direto (sem os campos `x-prismlauncher-*`); jars sem metadados são identificados por hash; `instance.cfg` (`MinMemAlloc`, `MaxMemAlloc`, argumentos) vira um perfil do teste (§7.8); `options.txt` e `servers.dat` são perguntados.
- **Mod desligado na instância** (Prism/MultiMC e app da CurseForge): referência cujo arquivo só existe no disco como `<arquivo>.disabled` entra com `[option] optional = true` e `default = false`, marcada para revisão (`optionalDisabled`). Com o arquivo de nome normal ao lado, o mod estava ligado; sem nenhum dos dois, a referência entra como está nos metadados.
- **Higiene obrigatória** antes de gravar: a verificação da §6.4 e a lista de ignorados da captura (§8.4) removem `.mixin.out/`, `xmcl.json`, `mods/.connector/`, logs, caches e mundos; o resultado lista o que foi convertido, o que ficou como arquivo local, o que precisa de revisão e o que não entrou. Arquivo ou destino de referência com um nome que o Windows não aceita (as regras de `resolve_inside`, conferidas por `warden_core::check_relative`) também fica de fora, com o motivo `invalidName`, sem opção de levar; `..`, caminho absoluto e letra de drive continuam recusando o modpack inteiro. Numa instância em pasta, `saves/`, `logs/`, `crash-reports/` e `.mixin.out/` do jogo só são contados: não entram na lista lida nem no limite de 200 mil arquivos.
- Criação do pack pela mesma rotina do T03 (git, arquivos de controle, `.warden/`), seguida de `packwiz refresh` e `check_conformance`. O último passo é o de criar pack: `warden_project::create::publish` move a pasta montada para o lugar final, com as novas tentativas da §15, e registra; se um dos dois falhar, desfaz.
- Pasta de um pack que já está na lista, mesmo apagada do disco, é recusada antes de gravar, na conferência e ao confirmar, em Criar pack e na importação: `project` `ALREADY_REGISTERED`, com `path` e `name` (o pack da lista).

### 12.3 Instância pronta para o Prism (P1; ADR-0050)

`warden-export::prism` (E-04), a partir da mesma cópia de staging da §12 (estado atual ou versão salva). Formato conferido no código do Prism Launcher 11.1.1 (ADR-0050): o Prism reconhece um `.mrpack` arrastado pelo `modrinth.index.json`, baixa cada arquivo pelas URLs de `files[].downloads` e manda a chave da CurseForge dele (`x-api-key`) em todo pedido para `api.curseforge.com` e `edge.forgecdn.net`.
1. `modrinth.index.json` (`formatVersion` 1, `game: "minecraft"`, `versionId` = versão do pack, `name`, `summary`, `dependencies` com o Minecraft e o loader na versão exata do `pack.toml`).
2. Um `files[]` por item de referência: Modrinth → URL `cdn.modrinth.com` do metafile; CurseForge → `https://edge.forgecdn.net/files/<id ÷ 1000>/<id mod 1000>/<arquivo>`, montada do `file-id` e do `filename` do `.pw.toml` (nada da resposta da API é gravado; §17), só depois de conferir na API, em memória, que o arquivo permite distribuição por terceiros; link direto → URL do metafile. `hashes.sha1`, `hashes.sha512` e `fileSize` saem do `cache/downloads/index.sqlite` (gancho 1 da §21.7); o que faltar no cache é baixado antes, até 6 ao mesmo tempo. `env` pelo lado (tabela da §6.2, nunca `unknown`); opcionais com `optional`.
3. `overrides/` com os arquivos do índice que não são referência (configs, scripts, arquivos locais com a confirmação de licença), pelo filtro da §12; nunca `server-overrides/`.
4. Mod da CurseForge bloqueado para terceiros: para com `EXPORT_PRISM_BLOCKED` e a troca pelo Modrinth quando houver.
5. Zip determinístico (como a §12 item 5; aqui e no pacote para servidor, o que já vem comprimido, como jars e regiões, entra sem compressão), validado pelo validador de `.mrpack` da E-02 e pelas regras do Prism (hosts e caminhos).
6. Na publicação (§11.1), o mesmo arquivo é anexado à GitHub Release da versão (`POST https://uploads.github.com/repos/{dono}/{repo}/releases/{id}/assets`, credencial em memória).

O Prism mostra como "não confiáveis" (e pede confirmação) os arquivos fora de `cdn.modrinth.com` quando a importação vem de um arquivo local; o passo a passo do jogador avisa isso. A instância pronta não se atualiza sozinha (o caminho com atualização continua sendo o bootstrap, §11.1).

## 13. Layout em disco

Identificador do app: `dev.kriticales.warden`.

| O quê | Windows | Linux | Conteúdo |
|---|---|---|---|
| Packs (projetos) | escolhido pelo usuário; padrão `%USERPROFILE%\Documents\Warden\` | `~/Documentos/Warden/` ou `~/Documents/Warden/` (pasta de documentos do sistema) | Um subdiretório por pack (repositório git). |
| Configuração | `%APPDATA%\dev.kriticales.warden\` | `~/.config/dev.kriticales.warden/` | `settings.json` (com `schemaVersion`; D4: `eulaAcceptedAt`), `packs.json` (registro: id → caminho, último teste, preferências de teste do pack e, na D4, os perfis do teste e a última nota de saúde, repositório e visibilidade no GitHub), `key-checks.json` (o último teste de cada chave, sem a chave; §14), `java-updates.json` (`lastCheckMs`: quando a fonte do Java respondeu à última procura de atualizações, em milissegundos desde 1970; ausente ou ilegível = nunca; §7.3). O `.env` do antigo modo arquivo só existe até a migração para o cofre (ADR-0069). |
| Dados locais | `%LOCALAPPDATA%\dev.kriticales.warden\` | `~/.local/share/dev.kriticales.warden/` | ver abaixo |

Desenvolvimento (ADR-0048): só em build de debug, se `WARDEN_DATA_ROOT` estiver definida, a configuração e os dados locais ficam em `<WARDEN_DATA_ROOT>/config/` e `<WARDEN_DATA_ROOT>/data/`, e a instância única vale só entre cópias com a mesma pasta: o identificador do app passa a ser `dev.kriticales.warden.dev-<hash>` (FNV-1a de 64 bits do caminho normalizado da pasta; ADR-0053). `cargo xtask dev` usa `%LOCALAPPDATA%\Warden-dev\<worktree>\`; testes e E2E, uma pasta temporária. Assim o app de desenvolvimento nunca toca nas pastas do Warden instalado. Em build de release a variável não existe.

Dentro de "dados locais":

```
instances/<pack-id>/minecraft/        gameDir da instância de teste
instances/<pack-id>/state/            manifest.json, baseline/, sessions/, optional-choices.json, personal-sync.json, recreated.json
shared/                               armazenamento do motor do launcher (bibliotecas, assets, versões, natives)
shared/runtimes/                      Javas instalados pelo Warden
cache/downloads/                      jars e arquivos baixados, por sha256 (+ index.sqlite de hashes)
cache/packwiz/                        cache do sidecar (--cache)
cache/metadata.sqlite                 cache do Modrinth e do catálogo
cache/metadata.sqlite.corrompido      marcador: uma consulta achou o banco danificado; a próxima abertura o recria e apaga o marcador
cache/staging/<operação>/             cópias temporárias do pack (apagadas ao fim; as que sobram saem ao iniciar, em segundo plano)
cache/links/<operação>/               downloads por link ainda não adicionados (as sobras saem ao iniciar, em segundo plano)
cache/tmp/                            temporários diversos
EBWebView/                            perfil do WebView2 (cache e armazenamento da interface), pelo `AppPaths::webview_dir`
packwiz/packwiz.toml                  config vazia passada ao sidecar (--config)
ai/<pack-id>/                         conversas com a IA (§9.5)
instances/<pack-id>/bisect/           instância da busca do culpado (recriada a cada rodada; apagada no fim)
instances/<pack-id>/server/           servidor local do pack (§7.6)
cache/jarindex/                       índices pacote → mod e config de mixin → mod, por hash do jar (§9.6)
cache/xray/                           raio-x de mixins por conjunto de jars (§9.6)
cache/installer/                      packwiz-installer-bootstrap e packwiz-installer fixados (§8.5)
cache/server-installers/              instaladores e jars de servidor por loader e versão (§7.6)
logs/                                 registros do app (§16)
perf/<pack-id>.jsonl                  (1.2, gravado desde a v1) uma linha de métricas por teste; não é podado (§21.6)
player-reports/<pack-id>/<ULID>/      (1.2) travamentos de jogadores: só a cópia redigida e o resultado (§21.3)
cache/security/<sha256>.json          (1.2) resultado da leitura de segurança de cada jar, com a versão da lista (§21.1)
```

Ao abrir o app, nada do que sobrou ou se estragou impede a janela de aparecer:

- `packs.json` com conteúdo inválido: o original é copiado para `packs.json.corrompido-<segundos>` (sem substituir outra cópia), os registros que deu para ler continuam e a lista é gravada de novo; Meus packs avisa e mostra onde está a cópia (`packs_list_recovery`). Sem conseguir copiar, ou se o arquivo não pôde ser lido (permissão, disco), é falha ao abrir (§16).
- `startup_cleanup`: apaga o que há em `cache/staging/` e `cache/links/` e, na pasta padrão dos packs, as `.warden-creating-<id>` com mais de um dia cujo id não está na lista. Não segue links nem apaga pasta que seja ou contenha a de um pack da lista (compara os caminhos, porque o id da lista pode ser diferente do que está no nome da pasta). Não roda na abertura em que a lista foi recuperada; na seguinte, volta a rodar, mesmo com a cópia `packs.json.corrompido-*` ainda na pasta.

Dentro de cada pack:

```
pack.toml  index.toml  .packwizignore  .gitignore  .gitattributes  CHANGELOG.md
mods/  resourcepacks/  shaderpacks/  config/  defaultconfigs/  kubejs/  …    (conteúdo)
.warden/project.toml                  id do pack, schemaVersion, avisos do diagnóstico ignorados (P1), ferramentas do jogador (D4),
                                      origem dos arquivos locais vindos de importação (gancho 1.2)
.warden/mods.toml                     (1.2) notas e grupos dos mods (§21.4, ADR-0044)
.warden/trust.toml                    (1.2) arquivos em que você confiou, por hash (§21.1)
server-overrides/                     (opcional) arquivos só do pacote para servidor; fora do índice (§6.4, §12.1)
.git/
```

`.warden/` é versionado no git e ignorado pelo packwiz. Dados de máquina **nunca** ficam em `.warden/`: as preferências de teste de cada pack (memória, Java escolhido, argumentos JVM) ficam em `packs.json`, e as escolhas de opcionais, a linha de base e as sessões ficam em `instances/<id>/state/`. Assim, ajustar a memória do teste não conta como alteração não salva do pack.

`PackId` é um ULID gerado na criação/importação e gravado em `.warden/project.toml`; instâncias, caches e registros usam esse id, não o caminho. Ao abrir uma pasta com o id de um pack registrado (`pack_import`): se a pasta registrada ainda é a do pack, é uma cópia e ganha id novo (`copiedIdReplaced`); se ela não existe mais, não tem `pack.toml` nem identificador, ou tem o `project.toml` de outro id, é o mesmo pack movido, e o registro passa a apontar para a pasta nova com o mesmo id (`relocated`). Na dúvida (`project.toml` ilegível ou com identificador inválido, ou `pack.toml` sem identificador na pasta registrada), é cópia. O `project.toml` que existe sem identificador válido é completado, sem mexer no resto; ilegível, fica como está.

Aberta só para leitura, a pasta não recebe o identificador. Se ela for uma cópia, o registro guarda em `folderId` (`packs.json`) o identificador do original, que continua nela. "Localizar…" (`pack_relocate`, `warden_project::open::relocate`; ADR-0202) aceita a pasta com o identificador do registro; a que não tem nenhum, se o nome do `pack.toml` for o do registro; e a que tem o `folderId` do registro, se a pasta do original e as das outras cópias dele continuam no lugar. O resto é recusado (`INVALID_PACK`, `reason = otherPack`). Aceita a pasta, e com o git deixando escrever, o identificador do registro é gravado nela antes de o registro mudar.

## 14. Segredos

ADR-0069 (substitui a ADR-0025, que substituía a ADR-0017).

- `warden-secrets` expõe o trait `SecretStore` com **uma** implementação de produção, o cofre do sistema: Gerenciador de Credenciais no Windows, Secret Service no Linux, pelo `keyring-core` 1.0 com `windows-native-keyring-store` e `zbus-secret-service-keyring-store` (ADR-0052); no Windows com persistência `Local` (a chave fica só neste computador); serviço `dev.kriticales.warden`, contas `curseforge-api-key`, `gemini-api-key`, `openai-api-key`, `anthropic-api-key`, `github-token`.
- **Migração do `.env` antigo** (`Secrets::migrate_legacy_env`, ao abrir o app): o `.env` da pasta de configuração (§13) do antigo modo arquivo da ADR-0025 é lido (leitura tolerante: `NOME='valor'`, aspas duplas, `export`, comentários), cada chave é gravada no cofre e relida para conferir, e o arquivo só é apagado depois de todas conferidas; então o `secretsBackend` sai do `settings.json`. Com `"secretsBackend": "envfile"`, o `.env` vale; sem isso, o `.env` só completa o que falta no cofre. Falha no meio: o `.env` fica intacto, o erro (`ENV_MIGRATION_FAILED`) aparece em Chaves e contas com **Tentar de novo** (`secrets_migration_retry`) e a próxima abertura tenta de novo.
- **Último teste** (`key-checks.json` na pasta de configuração): funcionando ou recusada, com a hora, por chave. Só a recusa do serviço conta (CurseForge e IA `KEY_INVALID`, GitHub `GITHUB_TOKEN_REJECTED`). Gravar ou remover a chave apaga o resultado, e um teste que ainda esperava resposta sobre a chave anterior não grava nada (cada chave tem em memória um contador de trocas). Uma chave de IA recusada faz o Sensor Sculk pular o provedor (ADR-0070).
- Há também uma implementação de teste em arquivo temporário, selecionável só em build de debug por `WARDEN_SECRET_BACKEND=file:<pasta>` e escolhida **automaticamente** (`<WARDEN_DATA_ROOT>/cofre-de-teste`) quando `WARDEN_DATA_ROOT` está definida sem ela (ADR-0053; valor inválido em `WARDEN_SECRET_BACKEND` impede o app de abrir), usada por `cargo xtask dev`, pelos testes e pelos E2E, tanto no Windows do desenvolvimento (para nunca tocar no cofre real do dono) quanto no runner Linux, onde não há Secret Service. O teste com o cofre real do Windows fica marcado `#[ignore = "cofre-real"]` e roda só na CI Windows; o roteiro manual dos marcos confere o cofre real com a versão instalada (ADR-0048).
- Valores circulam como `secrecy::SecretString` (o `Debug` imprime `[REDACTED]`), são lidos só no momento do uso e nunca vão para a interface: a interface só conhece `secrets_status() → { curseforge, gemini, openai, anthropic, github: bool }` e `secrets_overview()`, com os últimos 4 caracteres de cada chave (`••••xxxx`, só em chaves de pelo menos 16 caracteres) e o último teste.
- Desenvolvimento: só em build de debug, se o cofre não tiver a chave, `warden-secrets` lê `CURSEFORGE_API_KEY`, `GEMINI_API_KEY` e `GITHUB_TOKEN` do ambiente. `cargo xtask dev` e `cargo xtask test-network` carregam o `.env` do **repositório** principal (descoberto por `git rev-parse --git-common-dir`, sem copiar o arquivo e sem imprimir valores). Esse `.env` de desenvolvimento não tem relação com o `.env` antigo da pasta de configuração. Em build de release a leitura do ambiente não existe (`#[cfg(debug_assertions)]`).
- CI: testes de rede usam o segredo `CURSEFORGE_API_KEY` do GitHub Actions, só no workflow agendado/manual.
- Ao passar a chave para o sidecar, só pela variável `WARDEN_CURSEFORGE_API_KEY` do processo filho; a linha de comando e o ambiente do filho nunca são registrados.
- A varredura de segredos antes de publicar (§11.1) e a redação (§9.4) usam também os valores atuais do cofre. Uma chave que não pode ser lida interrompe a publicação; a redação segue com as outras e com os padrões fixos.

## 15. Concorrência, travas e cancelamento

- **Runtime:** Tokio (o do Tauri). Trabalho bloqueante (hash de arquivos grandes, zip, `git2`, leitura de jars) vai para `spawn_blocking`. A exceção são as etapas de disco da exportação, que rodam em `block_in_place` na própria tarefa: a espera não pode ser abandonada com o disco no meio, e assim a trava do pack só é solta depois que ele termina.
- **Travas por pack** (`PackLocks` em `warden-app`; ADR-0019 e ADR-0078): `RwLock` por `PackId`. Leituras (inventário, detalhes, diagnóstico rápido) pegam leitura; mutações pegam escrita. O `RwLock` do Tokio é justo: uma escrita na fila barra as leituras novas.
  - **A regra:** com a trava na mão, de leitura ou de escrita, nada de rede nem de espera por uma pessoa.
  - **Três etapas:** ler o disco e o git com a trava; soltar e consultar a rede; pegar a escrita, reler o pack, conferir e gravar, por uma função sem cliente de rede. A pasta do pack é pedida de novo em cada trava.
  - **Conferência na gravação:** a releitura compara só o que a operação usou; se mudou, nada é gravado e a operação não se refaz sozinha (ADR-0078, item 2).
  - **Espera:** `read_for` e `write_for` mostram a operação em Tarefas como "Aguardando outra operação neste pack", e a espera delas não pode ser cancelada. `read_cancellable`, para a leitura de operações canceláveis, também mostra a espera, mas o cancelamento a encerra na hora, com `CANCELLED`. O Testar (também "como o jogador recebe"), o servidor local, a busca do culpado, o link da CurseForge, a verificação manual de atualizações, a leitura dos arquivos do computador, a procura dos mods postos à mão e as gerações para packwiz, Prism, `.mrpack`, zip da CurseForge e pacote para servidor a usam. A conferência do pack fica com `read_for`: quando ela roda no Testar, a etapa toda já para no cancelamento, e a análise de um travamento não pode se perder por causa dele. As outras leituras com `read_for` são de operações que gravam, criadas sem cancelamento.
  - **Reentrada:** a trava não é reentrante. Um comando nunca a pede duas vezes: uma escrita na fila entre as duas travaria os dois para sempre.
  - **Detector:** `warden_core::lock_watch`, só com `debug_assertions`, registra `LOCK_HELD_WHILE_WAITING` no log quando quem está com a trava avisa que vai esperar a rede ou pede a mesma trava. Nos testes da `warden-app`, a rede com a trava na mão derruba o teste (`PackLocks::new` instala o repórter); nos E2E, a linha no log reprova a rodada. Quem cria tarefas que usam a rede avisa antes do `spawn`.
  - **Histórico, Salvar versão e prévia de publicar:** cumprem a regra. O Salvar versão consulta o Modrinth antes de pedir a escrita e com ela só mexe em disco e git.
  - **Conferência do pack, versão do loader, busca de projetos, conteúdo dos modpacks, arquivos locais, IDs dos scripts, o que mudou no teste e "como o jogador recebe":** cumprem a regra. "Como o jogador recebe" pede a leitura três vezes, uma por etapa (a publicação testada, a exportação e a comparação), sempre solta antes da rede.
  - **Lista de mods, detalhes e plano de remover:** cumprem a regra. Leem o pack do disco com a trava, soltam e só então completam os itens no Modrinth ou na CurseForge; o plano de remover só consulta as dependências dos mods sem jar na instância.
  - **Grafo, raio-x, busca do culpado e a proposta de mudar o lado:** cumprem a regra. Leem o pack só do disco; o grafo consulta o Modrinth depois de soltar a trava, pelas dependências dos mods sem jar na instância.
  - **Teste da regra:** `lock_rule_tests`, na `warden-app`, prende a rede de um comando num servidor local e exige que o pack continue livre. Todo comando tem uma linha na tabela dele, com a prova; não há pendências.
  - **Atualizações:** cumprem a regra. A verificação relê o pack antes de guardar o relatório: item removido sai, item em outra versão aproveita o relatório guardado ou volta a "Não verificado", e, se o Minecraft ou o loader mudou, consulta de novo uma vez. Aplicar grava e marca os itens como em dia com a escrita na mão, então uma verificação que termina depois não desfaz o que foi aplicado.
  - **Adicionar:** cumpre a regra, na tela e na proposta da IA. A gravação relê o pack: o mesmo item que entrou durante a consulta é pulado; recusa se o Minecraft ou o loader mudou, se o item a substituir já não é o mesmo, se um item pulado saiu ou se o mesmo mod entrou por outra fonte. O duplicado que já estava no pack não é conflito: o plano o mostrou. Na proposta da IA, o ponto de segurança nasce depois dessa conferência, na mesma escrita.
  - **Mods iniciais e link da CurseForge:** cumprem a regra. Uma leitura só do pack serve ao plano dos mods iniciais e à conferência da gravação, a mesma de Adicionar; as duas transações ficam na mesma escrita. No link lido pelo packwiz, a leitura cobre só a cópia do pack: o `curseforge add` roda depois, nela.
  - **Trocar versão:** cumpre a regra, na tela, nas propostas da IA (trocar e atualizar) e no changelog que ela lê. A gravação relê o item: nome, lado, fixado e opcional vêm do arquivo de agora; recusa se ele saiu, mudou de fonte, de projeto ou de versão, ou se o Minecraft ou o loader mudou. Na proposta da IA, o ponto de segurança nasce depois dessa conferência, na mesma escrita.
  - **Leituras da IA:** cumprem a regra (§9.5). A lista de mods e a visão geral esperam uma gravação em curso e leem só o disco com a trava; a lista é completada no Modrinth depois de soltar. O provedor de IA nunca é chamado com a trava na mão.
  - **Prism, `.mrpack` e zip da CurseForge:** cumprem a regra. A análise lê o pack inteiro e a geração o copia, com a leitura na mão; as lojas, os downloads e o arquivo vêm depois, só do que foi lido. A exportação packwiz é só disco.
  - **Pacote de servidor:** cumpre a regra. A análise lê o pack de agora e a versão publicada na mesma guarda; a geração confere as escolhas e copia o pack com a leitura na mão. A rede, a espera pelos downloads manuais e a validação vêm depois, só com a cópia.
  - **Publicar, "Tentar de novo" e criar o repositório:** cumprem a regra. Leem a versão e montam a publicação com a leitura, consultam e enviam sem a trava, e pegam a escrita só para registrar a publicação e a Release.
  - **Trava de publicação** (`PackLocks::publishing`): uma por pack, sempre pega **antes** da trava do pack. Publicar e "Tentar de novo" a seguram do começo ao fim, com a rede, para duas publicações não correrem juntas. A versão final, a Lixeira e a leitura do estado publicado na prévia também a pedem, e a prévia a solta antes da rede (ADR-0078, item 3).
  - **Testar, servidor local e a cópia da busca:** cumprem a regra. Baixam os mods com o pack livre e copiam com a leitura na mão (§8.2, item 13). A linha de base também pede a leitura. A captura, no fim do teste, espera por ela até 3 s: com uma escrita longa em curso, compara sem a trava e avisa no log, porque a sessão só é gravada depois dela e "Fechar o Warden" espera 10 s ao todo. A análise do travamento e o resumo por mod do perfil de desempenho, também no fim do teste, ainda esperam a leitura sem prazo (ADR-0078, item 12).
  - **Leitores sem trava:** só os da lista fechada da ADR-0078, item 6, com a condição para estar nela.
  - **Esperas aceitas:** disco, git, `packwiz refresh` (que não usa rede) e a Lixeira do sistema (ADR-0078, item 7).
- **Arquivos abertos no Windows (FIX-WINDOWS-SHARE-DELETE).** Alguns leitores rodam sem a trava do pack e ao mesmo tempo que uma gravação: a linha de cada pack em Meus packs e o cabeçalho do pack (`Registry::list`/`row`, que leem o `pack.toml` e contam as alterações pelo git), a nota de saúde (D-08) a cada `pack-changed` e o início de um teste. No Windows, renomear por cima (ou apagar) um arquivo que outro handle mantém aberto **sem `FILE_SHARE_DELETE`** falha com `ERROR_ACCESS_DENIED` (5) ou `ERROR_SHARING_VIOLATION` (32), e a libgit2 abre arquivos assim por padrão. A regra, em três partes: (1) **todo leitor do Warden abre com `FILE_SHARE_DELETE`**: a `std` do Rust já faz isso, e a `warden-versioning` configura a libgit2 com `GIT_OPT_SET_WINDOWS_SHAREMODE` (`share_mode.rs`) antes de abrir qualquer repositório; com esse modo, o `fs::rename` da `std` completa a renomeação pela semântica POSIX (`FileRenameInfoEx`) e o leitor segue lendo o conteúdo antigo até fechar, então nenhum leitor do Warden faz uma gravação falhar; (2) um leitor sem trava lê e **fecha** o arquivo antes de devolver (nunca segura um handle entre comandos), e continua valendo que a rede nunca segura a trava; (3) o que o Warden não controla (antivírus, indexador, Explorer) segura arquivos por instantes: a renomeação final e a remoção (`warden_core::rename_with_retry`, `remove_file_with_retry`, `retry_on_sharing_error`) repetem **só** o erro de compartilhamento do Windows (`is_windows_sharing_error`: códigos 5, 32 e 33), 6 vezes em cerca de 600 ms, registrando no log; qualquer outro erro, e o de compartilhamento depois das tentativas, chegam ao usuário como estão. Isso não contraria a QUALITY §3 item 6: o conteúdo nunca é regravado, só o passo idempotente de renomear ou apagar é repetido. Os testes que provam o problema e o conserto são os `windows_*` de `warden-core/src/fs.rs` e os de `warden-versioning/src/share_mode.rs` (só no Windows).
- **Registro de operações** (`OperationRegistry`): toda operação longa recebe `OperationId`, `CancellationToken`, tipo, pack e progresso; `operation_cancel` aciona o token. Operações que não podem ser canceladas no meio (gravação final de uma transação) ignoram o cancelamento só nesse trecho.
- **Fechar o Warden** (`commands/quit.rs`; ADR-0122): com jogo aberto, a interface pergunta antes. Com operação sem cancelamento em andamento, trava de escrita ou de publicação na mão (`PackLocks::writing`) ou o guarda de quem grava sem pack (criar e importar; `QuitHub::hold_writing`), a janela, restaurada se estiver minimizada, espera o fim e fecha sozinha; as operações canceláveis são canceladas e têm 5 s. A espera não segura trava. A conferência do pack não conta, porque só lê.
- **Um jogo por vez** no app (estado global em `warden-app`); a trava do pack **não** fica presa enquanto o jogo roda, só enquanto o Warden lê o pack ou o copia. Por isso, quem apaga arquivos da instância (`instance_recreate`, `instance_delete_worlds`) confere `TestSessions::ensure_closed`, pega a escrita e confere de novo, com ela na mão; se há jogo, recusa com `app.GAME_ALREADY_RUNNING`. Do outro lado, o teste e a busca se registram e, antes de mexer na instância, pegam e soltam a leitura: assim esperam uma remoção já começada. A busca do culpado e o servidor local contam como "jogo" para essa regra (D4); a busca segura a trava de leitura do pack só ao copiar a base e ao calcular a ordem, e cada rodada trabalha numa cópia (`bisect/`).
- **Tempos-limite:** HTTP (conexão 10 s, resposta 30 s, download sem limite total mas com 30 s sem dados; envio da publicação ao GitHub 15 min, com o cliente de `github::http_config`), sidecar (§6.3), processors do Forge (10 min cada um), validação de Java (20 s).
- **Instância única do app:** `tauri-plugin-single-instance`.
- **Mudanças externas (P1, A-05):** `notify` direto (sem o `notify-debouncer-full`) na pasta do pack aberto, em `warden-project::watch`; os eventos viram áreas (`classify`: `pack.toml` → Meta e Inventário, `index.toml`/`.pw.toml`/`mods/` → Inventário, `.git/HEAD` e `.git/refs` → Histórico, o resto → Configs; ruído do `.git`, `.lock`, `.tmp` e `.warden-tmp` é ignorado) e saem como um único `pack-changed` com `external: true` quando a pasta fica quieta por 500 ms (no máximo 1,2 s numa rajada contínua). As escritas do próprio Warden são descartadas por um `WriteLedger` por pack: a trava de escrita (`PackLocks::write`/`write_for`) abre um `WriteScope` enquanto dura, mais uma folga de 750 ms para os eventos atrasados do sistema. Isso cobre a `PackTransaction`, o `packwiz refresh` e o git sem exigir ficha por arquivo; uma mudança externa que caia dentro de uma escrita do Warden é lida de qualquer modo, porque o `pack-changed` do próprio Warden faz a interface reler o disco. Se a própria pasta do pack some e volta (apagada e clonada de novo, renomeada e devolvida), o vigia nota nas conferências que faz a cada 500 ms sem eventos, avisa todas as áreas e cria outra vigilância, porque a do sistema pertence à pasta antiga e não ao caminho; se a criação falha, tenta de novo na conferência seguinte. Limite conhecido: pasta apagada e recriada entre duas conferências não é notada, e as edições seguintes só voltam a aparecer depois de sair do pack e entrar de novo. A tela do pack liga o vigia ao abrir (`pack_watch_start`, contado por abertura) e desliga ao sair (`pack_watch_stop`). Com `external: true`, a interface invalida tudo sob `['pack', packId]` e a lista de Meus packs, não só as áreas: cabeçalho, higiene, alterações não salvas do Histórico e prévia do Exportar ficam fora delas e só as mutations do Warden as invalidam.

## 16. Registros (logging)

- `tracing` + `tracing-subscriber` + `tracing-appender`: arquivo diário `logs/warden.AAAA-MM-DD.log`, 14 dias de retenção, texto legível com horário, nível, alvo, `operation_id` e `pack_id` nos spans.
- Nível padrão `info`; "detalhado" em Configurações liga `debug` para `warden_*`.
- Registros do frontend chegam pelo `tauri-plugin-log` ao mesmo arquivo.
- Pânicos: gancho registra a mensagem e a pilha e mostra erro amigável.
- Falha ao abrir o app (`startup_failure`): registra o código e o detalhe, grava os registros no arquivo e só então mostra o motivo e a pasta dos registros (caixa de mensagem nativa no Windows, terminal no Linux) e encerra com código 1.
- Proibido registrar: chaves, tokens, cabeçalhos de autorização, ambiente de processos filhos, corpo de respostas da CurseForge (termos). Permitido: caminhos locais (o arquivo é local; a redação acontece antes de qualquer envio).
- Logs do jogo não vão para o registro do app; ficam na sessão (§7.4).

## 17. Rede e APIs externas

- `warden-http`: `reqwest` com `rustls`, User-Agent `Kriticales/Warden/<versão> (+https://github.com/Kriticales/Warden)` (a P1-03 confere esse formato com o que a documentação do Modrinth pede, que exige um User-Agent identificável, e registra a fonte), limitador por host (`governor`), novas tentativas com espera exponencial (máx. 3) em 429/5xx/tempo esgotado, só para requisições idempotentes, respeitando `Retry-After` e `X-Ratelimit-Reset`. Quem lê o corpo inteiro (`Request::bytes` e `Request::json`) repete também a queda no meio do corpo, com o mesmo contador (tempo esgotado no corpo: uma repetição só), e pede a resposta em gzip, que o próprio `warden-http` descomprime com o `flate2`; o limite de tamanho vale para os bytes descomprimidos. O recurso `gzip` do `reqwest` fica desligado: ele valeria também para os downloads do `portablemc`.
- Downloads: streaming para `.part` no cache, hash calculado durante o download, retomada com `Range` quando o servidor aceita, renomeação ao final. Se o arquivo retomado de um `.part` de outra sessão não conferir, é baixado do zero uma única vez. Cabeçalhos com segredo não vão para outro site, nem quando a parte é pedida direto na URL final. Antes de qualquer pedido com `Range` (retomada ou leitura por partes, §17.1), os redirecionamentos são resolvidos com um pedido sem `Range` e as partes são pedidas na URL final: o `edge.forgecdn.net` responde 404 a qualquer pedido com `Range` (inclusive seguindo o redirecionamento) e só o `mediafilez.forgecdn.net`, para onde ele redireciona, responde 206 (verificado em 04/10/2026, R7 §9; afeta CA-T08-15 e CA-T08-16).
- Modrinth: ≤ 300 req/min; o lado vem do campo `environment` da **versão** (e do projeto), com `client_side`/`server_side` lidos como reserva enquanto a API devolver os dois (o packwiz passou a usar o dado novo, issue #407); uso de lote (`/projects?ids=`, `/versions?ids=`, `/version_files`, `/version_files/update`); cache em `metadata.sqlite` (versões são imutáveis; projetos expiram em 24 h). Os projetos expirados pedidos em lote são renovados numa tarefa à parte: quem pediu espera no máximo 1 segundo e recebe o que está no cache (ADR-0130).
- CurseForge: chave do armazenamento de segredos (§14) no cabeçalho `x-api-key`; lote (`POST /v1/mods`, `POST /v1/mods/files`, `POST /v1/fingerprints/432`); concorrência máxima 4; o mesmo `x-api-key` vai também nos **downloads da CDN** (`edge.forgecdn.net` e o redirecionamento), como o Prism 11.0.3 e o FTB App 1.30.0 passaram a fazer, para não quebrar se a CDN exigir chave (ADR-0051); **nenhuma resposta da API é persistida** (cache só em memória durante a sessão; `downloadUrl` nunca gravada). Os arquivos de mods baixados para a instância ficam no cache de downloads por hash, como fazem o packwiz e o Prism.
- **Cliente e cache da CurseForge** (`CurseforgeSession`, no `AppState`): os clientes são criados a cada uso, com a chave lida na hora, sobre um único cliente HTTP (conexões, o teto de 4 pedidos e a espera do 429 valem para o app todo). Busca, plano, gravação, identificação, detalhes de um item e diagnóstico dividem um cache em memória (30 min por item; busca, 5 min). Atualização, publicação, exportação, Prism, importação e a leitura de notas pela IA começam com o cache vazio e perguntam à API. Gravar ou remover a chave esvazia o cache. Uma chave que a busca viu recusada fica fora até passar no **Testar**, ser gravada de novo ou removida.
- **Busca combinada** (`warden-project::search`, ADR-0027): consulta Modrinth e CurseForge em paralelo, com tempo-limite por fonte e paginação independente por fonte; intercala os resultados pela posição em cada fonte e entrega páginas de 20 itens já combinados. Deduplicação na lista: mesmo autor (Modrinth `author`; CurseForge `authors[].name`) e mesmo slug ou nome normalizados (minúsculas, sem acentos, espaços e pontuação). Na pré-visualização, a SHA-1 do arquivo da versão escolhida é comparada entre as fontes (Modrinth `files[].hashes.sha1`; CurseForge `hashes` com algoritmo 1) e a diferença vira aviso. O item unificado guarda as referências das duas fontes; a parte da CurseForge fica só em memória. Sem chave (ou chave recusada), a fonte CurseForge nem é consultada; uma fonte com erro devolve resultado parcial com o aviso `SEARCH_SOURCE_UNAVAILABLE` (domínio `Project`).
- GitHub: API REST (`GET /user`, `POST /user/repos`, `GET /repos/{dono}/{repo}`, `POST /repos/{dono}/{repo}/releases`) por `warden-http` (§11.1). D4: busca de issues para a IA (`GET /search/issues?q=repo:<dono>/<repo>+is:issue+<termos>`), com o token quando existir (30 buscas/min) ou sem ele (10 buscas/min), e cache de 1 h por consulta; downloads de Release do packwiz-installer pela URL de download (que não usa a API).
- Instaladores de servidor (D4): Fabric meta (`/v2/versions/loader/<mc>/<loader>/<installer>/server/jar`), Maven do Forge e do NeoForge (`--installServer`), `downloads.server` do JSON da versão.
- Gemini (D4): só pelo laço da §9.5; `countTokens` antes da primeira requisição de cada conversa.
- (1.2) Conferência de segurança: Modrinth `POST /v2/version_files` (sha512, em lote); CurseForge `POST /v1/fingerprints/432` (murmur2) e conferência do SHA-1 de `file.hashes` e do `fileStatus`; só hashes saem (§21.1).
- (1.2) Manutenção: Modrinth `GET /v2/projects?ids=` e `POST /v2/version_files`; CurseForge `POST /v1/mods` e `POST /v1/mods/files`; os lotes omitem IDs inexistentes, então o resultado é sempre comparado com o pedido (§21.2). Parecidos: Modrinth `/v2/search` com `categories`, `versions`, loader e `disclosure_types!=archived`; CurseForge `/v1/mods/search` com `categoryIds`, `gameVersion` e `modLoaderType`.
- (1.2) Logs de jogadores: só leitura de texto cru, por HTTPS, até 10 MB, tempo-limite de 30 s: `api.mclo.gs/1/raw/<id>`, `pastebin.com/raw/<id>`, `paste.ee/r/<id>`, gist cru, 0x0.st, `hst.sh/raw/<key>`, `api.paste.gg/v1/pastes/<id>?full=true` (§21.3).

### 17.1 Descoberta, modpacks e imagens (D4)

- **Início da página de descoberta:** Modrinth `/v2/search` com `index=downloads` e `index=updated` e os facets do pack (codificados na URL; com colchetes crus a API responde 400), `/v2/tag/category`; CurseForge `POST /v1/mods/featured` e `/v1/categories?gameId=432&classId=6`; no máximo 3 requisições por fonte. Mapeamento curado de categorias em `crates/warden-discovery/data/categories.toml` (nome em português → categorias do Modrinth e IDs da CurseForge).
- **Ordenar por downloads ou atualização** mescla pelos números (`downloads` × `downloadCount`; `date_modified` × `dateModified`); relevância continua intercalada pela posição (ADR-0027). Paginação de 20 por fonte, pré-carregando a próxima a 70% da rolagem; teto da CurseForge de 10 mil resultados.
- **Modpacks:** Modrinth `project_type:modpack` e, para a lista de mods, as dependências `embedded` da versão do modpack (com `project_id`/`version_id`; arquivos fora do Modrinth só com `file_name`), resolvidas em lote por `/v2/projects?ids=` e `/v2/versions?ids=` (~4 requisições por modpack); CurseForge `classId=4471`. Detalhes (caminho, `env`, hashes) pelo `modrinth.index.json` ou `manifest.json` lidos **por partes** com `Range` (`warden-http::range_reader`: `Read + Seek` sobre `reqwest`, entregue ao crate `zip`; diretório central no fim e só a entrada desejada). Cada leitura que falta pede um bloco de pelo menos 64 KiB, para trás quando encosta numa parte já baixada e dobrando ao estender uma vizinha (até 4 MiB); teto de 32 pedidos e 24 MB por arquivo (passou → `MODPACK_UNREADABLE`), e sem o fim do diretório central nos últimos 64 KiB o arquivo é recusado no primeiro pedido. Sem tempo total: só o tempo sem dados (30 s). A leitura é a operação cancelável `add.modpackContents`, cancelada pelo painel ao fechar ou trocar de modpack. Servidor sem `Range`: download completo até 200 MB, com aviso. Na CurseForge, nada é gravado em disco; `downloadUrl` nulo → "Este modpack não pode ser aberto por apps de terceiros".
- **Classes da CurseForge** confirmadas (R5B §6.2): 6 mods, 12 resource packs, 6552 shaders, 4471 modpacks, 6945 datapacks.
- **Imagens:** as do Modrinth vão direto (`img-src https:`); as da CurseForge (busca, prévia, detalhes e a lista de Mods) passam pelo protocolo `warden-img://` servido pelo Rust (tempo-limite, tamanho máximo de 5 MB, só tipos de imagem, cache só em memória e `Cache-Control: no-store`), para o WebView não guardar dados da API no cache de disco.
- **Cache:** Modrinth em `metadata.sqlite` também para descrição e galeria (24 h); busca em memória por 5 minutos; CurseForge só em memória.
- **Kits e mods iniciais:** `crates/warden-project/data/{kits.toml,initial-mods.toml}` com IDs do Modrinth (nunca slugs) e IDs da CurseForge quando o item só existe lá (sem guardar mais nada da CurseForge); o `cargo xtask check-kits`, rodado no CI semanal e a cada mudança desses arquivos, consulta `GET /v2/project/{id}/version?loaders=…&game_versions=…` para cada faixa e marca item sem versão como "não disponível nesta versão" no relatório.
- Mojang, Fabric meta, Maven do Forge/NeoForge: catálogo com cache (manifesto revalidado a cada 6 h; JSON de versão por `sha1`).
- Sem internet: erros `NETWORK_UNAVAILABLE` (retryable) e uso do que houver em cache.
- Testes: em build de debug, a URL base de cada API pode ser trocada por variável de ambiente (`WARDEN_API_BASE_MODRINTH`, `WARDEN_API_BASE_CURSEFORGE`, `WARDEN_API_BASE_MOJANG`, `WARDEN_API_BASE_FABRIC`, `WARDEN_API_BASE_FORGE`, `WARDEN_API_BASE_NEOFORGE`, `WARDEN_API_BASE_ADOPTIUM`, `WARDEN_API_BASE_GITHUB`, `WARDEN_API_BASE_GEMINI`), apontando para o servidor local de fixtures usado pelos E2E (`apps/desktop/e2e/mock-server/`). Em release essas variáveis são ignoradas; por isso os E2E rodam sempre sobre um build de debug (`tauri build --debug`), e o instalador de release é validado pelos roteiros manuais.

## 18. Frontend

- **Camadas:** `routes/` (páginas, carregam dados e compõem features) → `features/<f>/components` → `features/<f>/hooks` (TanStack Query sobre `lib/ipc`) → `lib/ipc/bindings.ts` (gerado). Componentes não chamam `invoke` direto.
- **Estado do servidor:** TanStack Query com chaves `['pack', packId, área, …]`. O evento `pack-changed` invalida as chaves das áreas indicadas. Mutations nunca fazem atualização otimista de dados do pack (o disco é a verdade); mostram progresso e invalidam ao terminar; quando o comando já avisou a área por `pack-changed`, a mutation se junta à releitura que o evento começou (`announcedKeys`), em vez de repeti-la. A mutation espera as releituras; um controle que mostra um valor da lista espera só ela (`waitForInvalidation`), porque os detalhes, na mesma área, vão à internet. O cliente é o `WardenQueryClient` (`lib/ipc/query-client.ts`, ADR-0150): invalidação que chega durante a primeira leitura de uma consulta é repetida quando essa leitura termina, e o dado de antes da mudança não fica na tela.
- **Volta para a janela:** o `refetchOnWindowFocus` do TanStack Query só percebe a janela que estava escondida (`visibilitychange`). Com Alt+Tab, `app/window-focus.ts` relê apenas as consultas na tela marcadas com `meta: READ_ON_WINDOW_FOCUS`: leituras leves de arquivos que podem mudar sem aviso dos vigias (hoje, o arquivo aberto em Configs, a comparação dele, os erros de script e a política de atualização do arquivo). Leitura pesada (lista de configs, inventário, análises de exportação) não leva a marca.
- **Estado de interface:** Zustand só para o que não vem do backend (seleção na lista, filtros do console, painel aberto). Nada de dados do pack no Zustand.
- **Navegação (ADR-0026, ADR-0036):** nível do app sem barra lateral: `/` (Meus packs), `/configuracoes` (inclui "Sobre o Warden" como última seção), `/boas-vindas`, `/packs/importar` (D4). Nível do pack: layout `/packs/$packId` com cabeçalho fixo (← Meus packs, nome e "Editar informações", identificação, avisos passageiros, Salvar versão · N alterações, Testar ▾) e menu lateral com as 6 seções, registradas em `features/pack-editor/sections.ts`: `mods` (com `?ver=grafo` como modo, e `adicionar` dentro), `configs`, `problemas`, `ia` (com `ia/$conversaId` como página de detalhe), `historico`, `exportar`; a tela do teste é `/packs/$packId/teste` (com `?modo=busca` para a busca do culpado) e não aparece no menu. O menu fica sempre aberto e tem, abaixo de Mods, a entrada Loja de mods, que leva a `/packs/$packId/adicionar` (ADR-0201). Tarefas é uma gaveta global aberta pelo indicador do rodapé. Nenhuma tela tem abas.
- **Rotas:** TanStack Router com rotas por arquivo (`src/routes/`); `routeTree.gen.ts` é gerado e **não** versionado (gerado antes de `typecheck`, `test` e `build`). Parâmetros tipados: `/packs/$packId/mods`, `/packs/$packId/configs?path=…`.
- **Formulários:** React Hook Form + Zod (esquemas em `features/<f>/lib/schemas.ts`, mensagens via i18n).
- **Listas longas:** TanStack Virtual.
- **Editor de configs:** CodeMirror 6 (`@codemirror/lang-json`, `@codemirror/legacy-modes` para TOML, properties e YAML, `@codemirror/merge` para diferenças; D4: `@codemirror/lang-javascript`, `@codemirror/autocomplete` e um `StreamLanguage` próprio para ZenScript, §10.2).
- **Conteúdo remoto:** Markdown com `react-markdown` + `rehype-raw` **antes** de `rehype-sanitize` (o corpo do Modrinth mistura Markdown e HTML; a ordem é obrigatória), com lista de permissão explícita: títulos, parágrafos, listas, tabelas, `a`, `img`, `code`/`pre`, `details`/`summary` e o atributo `align`; sem `script`, `style`, atributos `on*`, `form`, `object`/`embed`, `iframe` (vídeos viram miniatura com "Abrir no navegador"). HTML da CurseForge com DOMPurify e a mesma lista; links externos abrem no navegador (plugin `opener`, só `https:`).
- **Grafo (D4):** o grafo focado (até 2 níveis, dezenas de nós) é desenhado com HTML + SVG próprios, com cada nó como botão e as ligações também listadas em texto (acessível); "Ver o pack inteiro" usa Cytoscape.js (MIT) com o layout `dagre` (MIT), em canvas, sempre com a lista em texto ao lado.
- **Conversa com a IA (D4):** mensagens, blocos "Enviado à IA" (recolhidos, com os bytes exatos), selos de evidência e cartões de proposta são componentes do design system (`docs/design/HANDOFF.md`); nenhum HTML vindo da IA é renderizado como HTML (Markdown simples, higienizado como o conteúdo remoto).
- **i18n:** i18next + react-i18next com um único idioma (pt-BR); recursos tipados (chaves inexistentes não compilam); arquivos por área em `src/i18n/pt-BR/<área>.ts`; ESLint `i18next/no-literal-string` proíbe texto solto em JSX.
- **Componentes base** em `components/common/`: `EmptyState`, `ErrorPanel`, `LoadingState`, `ConfirmDialog` (com digitação de confirmação opcional), `ProgressBar`, `OperationToast`, `DiffView`.
- **Testes:** Vitest + Testing Library + `@tauri-apps/api/mocks` (`mockIPC`) com fábricas de dados tipadas a partir dos bindings; E2E com WebdriverIO + `tauri-driver` contra o app real (QUALITY §4).

## 19. Bibliotecas escolhidas

Versões exatas fixadas no `Cargo.lock`/`pnpm-lock.yaml` pela F0-01; atualizações passam por revisão.

### 19.1 Rust

| Uso | Biblioteca | Por quê |
|---|---|---|
| App desktop | `tauri` 2, `tauri-build`, plugins `dialog` (usado só pelo Rust), `opener`, `log`, `single-instance`, `window-state` | Decisão do dono (ADR-0002); plugins oficiais mínimos. |
| Contrato IPC | `specta`, `tauri-specta` (2.0 RC fixado) | Gera tipos e chamadas TS a partir do Rust (ADR-0018). Risco: ainda RC; plano B `ts-rs` + wrappers gerados por xtask. |
| Assíncrono | `tokio`, `tokio-util` (`CancellationToken`), `futures`, `async-trait` | Padrão do ecossistema; cancelamento cooperativo. |
| Erros | `thiserror` 2 | Erros tipados por crate; `anyhow` só em `xtask` e testes. |
| Serialização | `serde`, `serde_json`, `toml`, `toml_edit` | `toml_edit` preserva formatação. |
| HTTP | `reqwest` (rustls), `governor` | Cliente maduro; limitador por host. |
| Hash | `sha1`, `sha2`, `md-5` (RustCrypto); murmur2 próprio (variante CurseForge) | Sem dependência nativa. |
| Zip | `zip` | Leitura de jars e exportação. |
| Git | `git2` (libgit2 vendorizada) | Push HTTPS com credencial em memória; `gix` ainda não cobre push de forma estável. |
| Cofre | `keyring-core` 1.0, `windows-native-keyring-store`, `zbus-secret-service-keyring-store`, `secrecy` | Windows Credential Manager / Secret Service (ADR-0052). |
| Banco local | `rusqlite` (bundled) | Cache de metadados e índice de downloads. |
| Configs | `jsonc-parser` 0.34 (cst; também para JSON5), parsers próprios | R3 §5.6; ADR-0054. |
| NBT (P2) | `fastnbt` | `servers.dat` não comprimido. |
| Logs | `tracing`, `tracing-subscriber`, `tracing-appender` | Spans com contexto de operação. |
| Regex / XML / encoding | `regex`, `quick-xml`, `encoding_rs` | Análise de logs e stream log4j. |
| Vigiar pastas (P1) | `notify` (espera própria, A-05) | Mudanças externas. |
| Ids | `ulid`, `uuid` | `PackId` ordenável; UUID offline. |
| Versões | `semver`; FlexVer e faixas Maven próprias | R3 §5.6. |
| Windows | `windows` (Job Objects) | Encerramento da árvore de processos. |
| Testes | `cargo-nextest`, `insta` (dourados), `wiremock`, `tempfile`, `proptest`, `criterion`, `cargo-llvm-cov`, `cargo-deny` | QUALITY §4. |
| Leitura de `.class` (D4) | `cafebabe` (0BSD), com `ParseOptions::parse_bytecode(false)`; `noak` (MIT/Apache-2.0) como reserva | Lê as anotações visíveis, invisíveis e de parâmetro sem teto de versão de classe (R5A §5.7). O intermed (MIT) é avaliado no spike S-R5-1. |
| Segurança dos mods (1.2) | leitores próprios do zip, da compressão deflate, do constant pool e das instruções | Ler o jar como o Java lê e com teto de trabalho, sem executar nada (§21.1, ADR-0301). YARA-X foi considerado e ficou para depois (ADR-0040). |
| Protobuf (D4) | `prost` (Apache-2.0) | Perfis do spark a partir dos `.proto` públicos (§7.7). |
| Busca aproximada (D4) | `nucleo-matcher` (MPL-2.0) | Busca em todas as configs (§10.1). |
| Processo e memória (D4) | `windows` (já usado) no Windows; `/proc` no Linux | RAM do processo (§7.7); leitor de `hsperfdata` próprio (sem crate: as existentes são imaturas ou GPL). |

### 19.2 Frontend

| Uso | Biblioteca | Por quê |
|---|---|---|
| Base | React 19, TypeScript (strict) **6.0.3, fixado**, Vite | Decisão do dono (ADR-0002). O TypeScript fica em 6.0.x enquanto o `typescript-eslint` só aceitar `< 6.1` (F0-01). |
| Rotas | TanStack Router | Parâmetros e busca tipados; rotas por arquivo evitam conflito entre agentes. |
| Dados assíncronos | TanStack Query | Cache, estados de carregamento/erro, invalidação por evento. |
| Estado de interface | Zustand | Pequeno, sem cerimônia; só estado local de UI. |
| Componentes | shadcn/ui (Radix UI) + Tailwind CSS 4 + `lucide-react` | Acessíveis por padrão, código no repositório (sem caixa-preta); tema escuro fixo (Deep Dark, `docs/design/HANDOFF.md`). |
| Formulários | React Hook Form + Zod | Validação tipada e performática. |
| Editor de configs | CodeMirror 6 (+ `@codemirror/merge`) | Leve, modular, sem web workers; Monaco é pesado para o WebView. |
| Listas | TanStack Virtual | Listas de centenas de mods e console. |
| i18n | i18next + react-i18next | Plural, interpolação, chaves tipadas. |
| Markdown/HTML | `react-markdown`, `rehype-raw`, `rehype-sanitize`, `dompurify` | Descrições de mods seguras (`rehype-raw` antes de `rehype-sanitize`). |
| Scripts (D4) | `@codemirror/lang-javascript`, `@codemirror/autocomplete` | Editor de scripts (§10.2). |
| Grafo inteiro (D4, P1) | `cytoscape`, `cytoscape-dagre` (MIT) | Só para "Ver o pack inteiro"; o grafo focado é próprio (§18). |
| Testes | Vitest, Testing Library, jsdom, `@tauri-apps/api/mocks`, WebdriverIO + `tauri-driver` | QUALITY §4. |
| Qualidade | ESLint 9 (typescript-eslint `strictTypeChecked`, react-hooks, jsx-a11y, react, i18next), Prettier | QUALITY §2. **Risco (F0-01):** o ESLint 9 está sem suporte e os plugins `eslint-plugin-jsx-a11y` e `eslint-plugin-react` estão parados. A troca (ESLint 10 sem esses plugins, outro linter ou manter) fica para uma ADR futura, que o orquestrador abre quando o ESLint 9 deixar de receber correções de segurança ou um plugin quebrar; nada muda agora. |

## 20. Segurança do app Tauri

- **Capabilities** mínimas em `capabilities/default.json`: eventos e comandos do app, `opener` restrito a URLs `https:`, `log`. Diálogos de arquivo/pasta e "mostrar na pasta" são acionados pelo Rust dentro dos comandos (§4.1), não pela interface. **Sem** plugin `shell` na interface, **sem** `fs` na interface (todo acesso a arquivo passa por comandos com validação).
- **CSP:** `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https: warden-img:; connect-src ipc: http://ipc.localhost; object-src 'none'; frame-src 'none'` (D4: o esquema `warden-img:` serve as imagens da CurseForge, §17.1).
- Nenhum comando genérico do tipo "execute isto" ou "leia este caminho absoluto" (R4 §1.5).
- Todo caminho relativo validado por `resolve_inside`; extração de zip protegida contra *zip slip*; `.mrpack`/arquivos de terceiros nunca extraídos fora do destino.
- Conteúdo remoto (descrições) sempre higienizado; nada de `dangerouslySetInnerHTML` fora do componente `SafeHtml`.
- Downloads só por HTTPS, com hash verificado antes de uso.
- **Rede local (D4):** o servidor local escuta só em `127.0.0.1` (§7.6); o servidor de arquivos do "Testar como o jogador recebe" também (§8.5); chamadas ao servidor web do KubeJS saem só do Rust, só para `127.0.0.1`, com o token lido na hora e nunca exposto à interface (§10.2). Nenhuma porta é aberta para a rede.
- **IA (D4):** texto de logs, issues e changelogs é dado não confiável; nenhuma ferramenta da IA tem efeito sem o clique do usuário (§9.5).
- **1.2:** jars são lidos, nunca carregados nem executados pelo Warden; a leitura tem limites de profundidade de jars embutidos, de tamanho descompactado e de quantidade de entradas (proteção contra *zip bomb*). Logs baixados de links são texto não confiável: tamanho máximo, sem seguir redirecionamento para outro host que não esteja na lista, nunca renderizados como HTML.

## 21. Warden 1.2 "Profissional": módulos e ganchos na v1

ADR-0039 a ADR-0047; telas SPEC T28 a T33; tarefas ROADMAP W-01 a W-12 (fase 7, marco M6). Nada desta seção é construído na v1, exceto os **ganchos** da §21.7, que entram nas tarefas da v1 com custo mínimo. Até 25/10/2026 esta versão se chamava 1.1; a 1.1 passou a ser o lote do relatório de bugs nº 1 (ADR-0071). Nas ADR-0039 a ADR-0047 e nos registros antigos, "1.1" ainda quer dizer esta versão.

### 21.1 Segurança dos mods (`warden-security`; ADR-0040, ADR-0041)

- **Entrada:** a lista de arquivos de mod do pack com, para cada um, o caminho do jar (cache de downloads, instância ou pasta do pack), a fonte declarada (`.pw.toml`: Modrinth com `mod-id`/`version`, CurseForge com `project-id`/`file-id`, link direto, arquivo local) e se veio de importação.
- **Leitura local** (`scan_jar_bytes`, só depende dos bytes e da lista; formato na ADR-0300, leitura e limites na ADR-0301): lê tudo o que qualquer carregador de mods veria no jar (diretório do zip e cabeçalhos em sequência) e marca a leitura como incompleta onde eles discordam, sem conferir CRC nem tamanho declarado, com um orçamento por jar (profundidade de jars embutidos 3, 512 MB descompactados, 100 mil classes e jars, e trabalho de 512 MB mais 40 vezes o tamanho do arquivo, até 4 GB; ao passar, para e avisa no relatório) e com o cancelamento conferido no meio; reconhece classes e jars embutidos pelo conteúdo, com qualquer nome; lê o constant pool de cada `.class` e as instruções só das classes em que apareceu algo da lista ou que montam textos, com leitores próprios sem recursão; reconstrói textos de `new String(new byte[]{…})` e `new String(new char[]{…})` e constantes em Base64; compara com `data/signatures.toml`. Cada regra tem `id`, `nivel` (`sinal` ou `atencao`), `descricao` em pt-BR, `fonte` (URL pública do caso) e um tipo de padrão: de classe (`textos`, `ocultos`, `chamadas` com ou sem descritor, `sequencia` de chamadas num método), de caminho (`caminhos`) ou de hash (`classes_sha256`, `arquivos_sha256`, `arquivos_sha1`). Saída por jar, `JarReport`: `{ listVersion, hashes, reading, findings: [{ rule, level, nestedJar?, class?, method?, excerpt, hidden }], omitted }`, com os dois níveis. `reading` é `{ state: "complete" }` ou `{ state: "partial", issues, more }`. Regras de nível `atencao` só valem para arquivos sem confirmação oficial, e quem sabe disso é o chamador: `outcome(origem)` devolve `{ outcome: "nothingFound" }`, `{ outcome: "notFullyRead" }` ou `{ outcome: "found", findings, fullyRead }`, e é a única porta para decidir o que mostrar: **leitura incompleta nunca aparece como "nenhum sinal"**. A tela recebe o `Outcome`, não o `JarReport`, e um `Err` da leitura também é "não conferido", nunca limpo. `hashes` traz SHA-1, SHA-256, SHA-512 e a impressão digital da CurseForge, para a conferência não reler o jar. `scan_pack` lê os jars de um pack em paralelo, com progresso e cancelamento, e guarda cada relatório em `cache/security/<sha256>.json` com a versão da lista; uma lista nova invalida o cache. O hash de um arquivo já visto vem de `cache/jarindex/`, e a segunda verificação não lê nenhum jar.
- **Conferência com o oficial** (`verify`): recebe as respostas das APIs pelo trait `OfficialLookup` (implementado pela `warden-app` com `warden-modrinth` e `warden-curseforge`), para a crate não depender dos clientes. Modrinth: o sha512 do jar tem de estar no `POST /version_files` e pertencer ao `project_id` e à versão do `.pw.toml`; o host do `url` tem de ser `cdn.modrinth.com`. CurseForge: murmur2 → `exactMatches` → `file.id` igual ao `file-id` do `.pw.toml` e SHA-1 local igual ao de `file.hashes` (o murmur2 de 32 bits sozinho pode colidir); `fileStatus = 6` vira "marcado pela plataforma". Arquivo local e link: o jar é procurado nas duas plataformas pelo hash; se os metadados do jar dizem ser um mod e uma versão que existem numa plataforma com outro hash, o resultado é "não confere".
- **Veredito e achados:** combina leitura e conferência nos resultados da SPEC T28 e gera `E_SEC_SIGNATURE`, `E_SEC_MISMATCH`, `E_SEC_PLATFORM_FLAGGED`, `W_SEC_ATTENTION`, `W_SEC_UNVERIFIED`, `I_SEC_OFF_PLATFORM` (modelo da §9.1, com evidência obrigatória). Hashes em `.warden/trust.toml` (`[[trusted]] sha256, mod, data, motivo`) rebaixam o achado para "você confiou neste arquivo".
- **Onde roda:** `test_hooks/security.rs` no `before_launch` (só jars novos ou alterados desde o último teste); antes de gravar em `add/local.rs` e `add/url.rs` e na importação; sob demanda (`security_scan`); no `publish_plan` como checagem obrigatória (§21.7 item 6), baixando antes os jars que faltam no cache.
- **Lista de sinais:** `crates/warden-security/data/signatures.toml`, embutida com `include_str!`, validada por `cargo xtask check-signatures` (esquema, IDs únicos, fonte presente e cada alternativa de cada regra casando com um jar sintético montado na memória; o `cargo xtask fixtures-security` grava os mesmos jars em `target/`, e eles não são versionados, ADR-0300; nunca há malware real no repositório). Atualizada a cada versão do Warden; atualização remota é P2 (ADR-0041).

### 21.2 Manutenção e substitutos (`warden-diagnostics::maintenance`, `warden-discovery::similar`; ADR-0042)

- Roda junto com o produtor único de atualizações (P1-12): o mesmo `GET /projects?ids=` traz `status`, `updated` e `game_versions`; o `POST /version_files` com os sha512 dos `.pw.toml` diz se cada arquivo ainda existe. CurseForge: `POST /v1/mods` (ModStatus, `isAvailable`, data do último arquivo) e `POST /v1/mods/files` (FileStatus, `isAvailable`). IDs pedidos e não devolvidos = removidos.
- Cache: Modrinth em `metadata.sqlite` por 24 h; CurseForge só em memória, consultada na primeira abertura do pack em cada execução do Warden. No `publish_plan`, sem cache.
- Situações em função pura (`classify(projeto, arquivo, agora, catálogo) → Situacao`), com o limiar de 18 meses em `data/maintenance.toml`; "sem versão para o Minecraft mais novo" compara a maior versão suportada pelo projeto com a mais nova do manifesto da Mojang (`warden-catalog`).
- Substitutos: `similar(projeto, pack)` monta a busca da mesma plataforma (categorias do projeto sem as de loader, versão e loader do pack, sem arquivados), tira o próprio projeto e os que já estão no pack, ordena por downloads e devolve até 8 candidatos com os motivos calculados (categorias em comum, versão compatível, data da última versão, downloads). O substituto conhecido vem de `obsolete.toml`. `item_replace_apply` usa o `add_plan` (dependências, T09) e a remoção na mesma `PackTransaction`, com ponto de segurança "antes de trocar X por Y".

### 21.3 Travamento de um jogador (`warden-diagnostics::{logsource, modlist, player_redact}`, `warden-app::player_reports`; ADR-0043)

- `logsource::resolve(link) → Option<RawSource>`: tabela fixa de hosts e formatos (SPEC T30) → endereço do texto cru; hosts fora da tabela e `http://` recusados. O download é feito pela `warden-app` com `warden-http` (só HTTPS, `Content-Type` de texto, até 10 MB, redirecionamento só para hosts da tabela, como `gist.githubusercontent.com`).
- `modlist::extract(texto) → ModListado { mc?, loader?, mods: [{ arquivo?, id?, versao?, versao_escondida }] }` para cada formato da T30 (Forge 1.7.10 `UCHIJAAAA`, tabela do 1.12.2, `Mod List:` do Forge e do NeoForge, `Found mod file`, `Loading N mods:` e `Fabric Mods:` do Fabric, seção `Mods:` do Prism, `packwiz.json`), com golden tests de logs reais.
- `modlist::match(listado, candidatas) → Correspondencia`: candidatas = versões salvas com o mesmo Minecraft e loader (as 20 mais recentes), lidas pela `warden-versioning` (árvore de cada tag) e pelos metadados dos jars em cache (`warden-jarmeta`); `packFileHash` do `packwiz.json` confere com o sha256 do `pack.toml` de cada versão publicada; senão, nome do jar contra o `filename` dos `.pw.toml`, e ID + versão contra os metadados. Cobertura = mods que conferem ÷ mods da versão; limiares: exata, ≥ 90% próxima, < 50% desconhecido.
- `player_redact` acrescenta à redação da §9.4 o nome do jogador (`Setting user:`, `--username`, listas de jogadores) e o nome da pasta da instância. Só a cópia redigida é gravada (`player-reports/<pack-id>/<ULID>/log.txt` e `resultado.json`).
- O diagnóstico usa o catálogo da §9.3 sobre o texto (gancho da D-02) e grava um registro de travamento com `origin = player` (gancho da D-06), agrupado pela assinatura. A IA recebe a origem "travamento de um jogador" no `ai_conversation_preview` e a ferramenta `get_player_report` (com a versão identificada e as diferenças).

### 21.4 Notas e grupos (`warden-project::annotations`; ADR-0044)

```toml
# .warden/mods.toml (versionado com o pack; fora do índice pelo bloco obrigatório /.warden/)
schemaVersion = 1

[[groups]]
id = "01JA2…"            # ULID
name = "Performance"

[items."mods/sodium.pw.toml"]
project = "modrinth:AANobbMI"   # ou "curseforge:238222"; arquivos locais: só o caminho
note = "Deixa o jogo mais leve"
groups = ["01JA2…"]
```

- Leitura tolerante (arquivo ilegível não derruba a lista); escrita pela `PackTransaction` (§6.5), com edição mínima (`toml_edit`). A chave é o caminho do metafile; se o caminho sumir e outro metafile tiver o mesmo `project`, a entrada é religada (atualização, troca de versão, renomeação). Remover um item remove a entrada na mesma transação.
- A lista de Mods recebe notas e grupos junto do inventário (`inventory_list`) e agrupa pela função genérica da P1-08. O changelog (`warden-versioning::changelog_notes`) acrescenta a nota aos itens adicionados e removidos quando a opção está marcada; a escolha fica em `packs.json` (dado de máquina).

### 21.5 Itens repetidos (`warden-jarmeta::materials`, `warden-diagnostics::duplicates`; ADR-0046)

- `materials::read(jar)`: tags de material nas três convenções (`data/forge/tags/items/<tipo>/<mat>.json`, `data/c/tags/items/<mat>_<tipo>s.json`, `data/c/tags/item/<tipo>/<mat>.json`), `worldgen/configured_feature` e `placed_feature` de minério, `forge/biome_modifier` e `neoforge/biome_modifier`, modelos `models/item/*` e chaves de idioma; em 1.7.10/1.12.2, chaves `.lang` com nomes do dicionário de minérios e JSON de geração conhecidos (CoFH). Resultado em cache junto do índice da D-05 (`cache/jarindex/`).
- `duplicates::analyze(pack)`: normaliza material e tipo por `data/materials.toml` (sinônimos, como `ingot_copper` e `copper_ingot`), conta mods por material (o Minecraft conta como um), marca "gera minério" (certo com `biome_modifier`; provável no Fabric e nas versões antigas) e escolhe a solução em `data/unifiers.toml` (faixa de versão + loader → mod, ID no Modrinth ou na CurseForge, o que unifica e o que não). Com um unificador no pack, lê a config dele (AlmostUnified: `config/almostunified/*.json`, inclusive `world_gen_unification` no NeoForge 1.21.1).

### 21.6 Desempenho entre versões (`warden-perf::history`; ADR-0047)

- Fonte: `perf/<pack-id>.jsonl`, gravado desde a v1 (gancho da L-10). Uma linha por teste: `{ sessao, data, modo, carregou_ms?, mundo_ms?, ram_pico_mb, heap_pico_mb?, tick_medio_ms?, tick_p95_ms?, perfil: { id, nome, assinatura }, computador, arvore, primeira_abertura, resultado }`. A impressão do computador é um SHA-256 de processador, núcleos, memória total, placa de vídeo e versão do sistema, calculado localmente e nunca enviado. `heap_pico_mb` é o pico da memória do jogo **depois das coletas** (L-11): na primeira amostra depois de cada coleta, a heap fora do eden (sobreviventes e geração velha); fica `null` quando nenhuma coleta foi vista ou o coletor não permite medir assim (ZGC, Shenandoah), nunca o uso bruto.
- `history::compare(linhas, versões, perfil, computador) → Relatorio`: filtra os comparáveis (com o motivo de cada exclusão), atribui à versão pela árvore, calcula a mediana por versão e aplica o critério da SPEC T33 (função pura, com tabela de casos e `proptest`). O resumo do spark por sessão vem da L-12. O critério em si já existe na v1 em `warden-perf::heavier` (`compare`, `median`), usado pelo comando `perf_last_test` do bloco "Desempenho do último teste" da seção Problemas (relatório de bugs nº 1), que lê as sessões gravadas (não o `.jsonl`) e atribui cada teste à versão do `pack.toml` quando a árvore não tinha alterações não salvas; o `history::compare` da W-10 reaproveita a mesma função.

### 21.7 Ganchos que a v1 deixa prontos

Custo mínimo, sem função visível na v1. Cada um entra nas entregas da tarefa citada ("Gancho 1.2:" no ROADMAP) e tem o seu teste.

| # | Tarefa da v1 | Gancho | Usado por |
|---|---|---|---|
| 1 | P1-03, L-03 | O download calcula sha1, sha256, sha512 e o murmur2 da CurseForge de uma vez, e o `cache/downloads/index.sqlite` guarda os quatro mais a origem (fonte, projeto, versão, URL) de cada jar. | W-01, W-02 (conferência sem reler os jars), W-06 (identificar jars por hash) |
| 2 | P1-19 | Jars que ficam como arquivo local num pack importado são marcados com a origem da importação em `.warden/project.toml`. | W-02 (atenção redobrada aos jars de packs importados) |
| 3 | L-04, L-10 | A sessão grava a assinatura do perfil, a impressão do computador e a marca de primeira abertura; cada teste acrescenta uma linha em `perf/<pack-id>.jsonl`, que a poda das sessões não apaga. | W-10 (sem isto, os testes feitos antes da 1.2 ficariam fora do gráfico) |
| 4 | P1-07, P1-08 | O leitor de `.warden/` preserva arquivos e tabelas desconhecidos (`.warden/mods.toml` e `.warden/trust.toml` reservados); cada item tem chave estável; o agrupamento da lista é uma função genérica. | W-02, W-08 |
| 5 | D-02, D-06 | A análise pós-crash aceita qualquer texto de log e a redação aceita regras extras; o registro de travamento tem o campo `origin`. | W-06, W-07 |
| 6 | V-03 | As conferências do `publish_plan` são uma lista de checagens plugáveis (trait `PublishCheck`). | W-03 |
| 7 | P1-03, P1-12 | O cache do Modrinth guarda `status`, `updated` e `game_versions` dos projetos, que já vêm na resposta. | W-04 |
