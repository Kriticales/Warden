# Desenvolver o Warden

Como preparar o computador, rodar o app a partir do código e conferir uma mudança. O que o app faz está na [SPEC](SPEC.md); como é construído, na [ARCHITECTURE](ARCHITECTURE.md); o padrão de código e de testes, na [QUALITY](QUALITY.md).

## Pré-requisitos no Windows

Detalhes na [QUALITY §13.1](QUALITY.md#131-pré-requisitos).

- Visual Studio Build Tools 2022 com o componente "Desenvolvimento para desktop com C++" (MSVC);
- WebView2 (já vem no Windows 11);
- Rust pelo `rustup` (a versão, 1.98.1, é fixada pelo [`rust-toolchain.toml`](../rust-toolchain.toml) e baixada sozinha);
- Node 24 e pnpm 12;
- git, com `core.autocrlf=false` neste repositório (o fim de linha é garantido pelo [`.gitattributes`](../.gitattributes));
- Go 1.24 ou mais novo (para compilar o sidecar do packwiz) e GitHub CLI (`gh`).

Java não é pré-requisito: o launcher baixa o Java do Minecraft.

## Comandos

Toda a automação passa pelo `xtask`, escrito em Rust: os mesmos comandos funcionam no PowerShell do Windows e no Linux da CI.

```powershell
cargo xtask setup        # ferramentas do cargo (prontas, com versão e SHA-256 fixados), dependências do pnpm e o sidecar do packwiz; só no espaço do usuário
cargo xtask dev          # abre o app no Windows (tauri dev), com pastas e cofre de teste próprios
cargo xtask check        # portão de qualidade completo (QUALITY §12)
cargo xtask check --fast # versão rápida, para cada commit
```

O `check` precisa do sidecar do packwiz compilado: num worktree novo, rode `cargo xtask setup` (ou só `cargo xtask build-packwiz`, que compila o packwiz do commit fixado com os patches de [`third_party/packwiz/`](../third_party/packwiz/README.md) e pula quando nada mudou). A primeira compilação precisa de internet.

Se o `setup` disser que não conseguiu trocar uma ferramenta, ela está em uso: feche o `cargo xtask dev` (ou o outro programa) e rode de novo. Se disser que o SHA-256 não confere, não insista: o arquivo publicado mudou ou o download veio estragado; veja a [ADR-0191](decisions/0191-ferramentas-do-cargo-prontas.md).

Outros: `cargo xtask build-packwiz` (o sidecar, com `--force` para recompilar), `cargo xtask check-deps` (nenhuma crate de domínio depende do Tauri), `cargo xtask check-docs` (links internos dos documentos), `cargo xtask bindings` e `cargo xtask bindings --check` (o `bindings.ts` gerado do Rust), `cargo xtask coverage` (cobertura mínima da [QUALITY §4.2](QUALITY.md#42-cobertura-mínima-linhas)) e `cargo xtask test-network` (testes contra as APIs reais, com o `.env`).

### O app de desenvolvimento não toca nos seus dados

`cargo xtask dev` define, só para o app aberto por ele:

- `WARDEN_DATA_ROOT` em `%LOCALAPPDATA%\Warden-dev\<pasta do worktree>\`, no lugar das pastas do Warden instalado;
- `WARDEN_SECRET_BACKEND=file:<WARDEN_DATA_ROOT>\cofre-de-teste`, no lugar do Gerenciador de Credenciais do Windows;
- as chaves do `.env` da raiz do repositório principal, sem imprimir os valores.

Essas variáveis só valem em build de debug ([ADR-0048](decisions/0048-desenvolvimento-no-windows.md)).

### Caminhos curtos

O `link.exe` da Microsoft falha com caminhos acima de 260 caracteres (`LNK1104`). Por isso a pasta `target` de cada worktree fica com até 100 caracteres de caminho; `setup`, `dev` e `check` avisam quando passa. A solução é uma pasta `target` curta só daquele worktree:

```powershell
$env:CARGO_TARGET_DIR = 'C:\wt\<nome-do-worktree>'
```

Detalhes na [QUALITY §13.3](QUALITY.md#133-caminhos-longos-e-a-pasta-target).

## Estrutura

```
apps/desktop/            interface React + TypeScript (Vite, TanStack Router, i18next)
apps/desktop/src-tauri/  crate warden-app: a única que conhece o Tauri
crates/                  crates de domínio (warden-core, warden-packwiz, ...)
xtask/                   automação do desenvolvimento (cargo xtask)
docs/                    especificação, arquitetura, qualidade, plano, decisões e pesquisas
design/                  design system e protótipo aprovado
```

Dependências de terceiros e licenças: [`THIRD_PARTY.md`](../THIRD_PARTY.md).
