# Warden: contexto comum para os agentes

Você trabalha para o **orquestrador** do projeto Warden. O orquestrador não escreve código: ele instrui, revisa e integra. O dono do projeto é leigo em programação e exige qualidade máxima, funcionamento real e código muito bem feito.

Se você é o orquestrador, leia também `docs/ORQUESTRADOR.md`.

## O que é o Warden

App desktop pessoal e privado (Tauri 2: backend Rust + interface React/TypeScript; Windows primeiro) para criar, editar, versionar, testar e diagnosticar modpacks de Minecraft no formato **packwiz**, com launcher offline embutido e diagnóstico com IA (o **Sensor Sculk**). Repositório no GitHub: `Kriticales/Warden`. Sucessor dos protótipos `Kriticales/packwiz-gui` e `packwiz-gui-manager`, que servem só de referência.

## Onde está cada coisa

O que o app faz e como é construído:

- `docs/SPEC.md`: o que o app faz, tela por tela, com critérios de aceite (CA-Txx-yy). §9 lista o que fica fora; §10 tem as decisões do dono (D1, D2...).
- `docs/ARCHITECTURE.md`: crates, módulos e contratos.
- `docs/ROADMAP.md`: as tarefas (F0-xx, P1-xx, L-xx, C-xx, D-xx, V-xx, E-xx, A-xx, W-xx...), com dependências, posse de arquivos, critérios e verificação, em ondas. Marcos no §13: M0 a M5 (v1), a versão 1.1 e o M6 (Warden 1.2 "Profissional").
- `docs/decisions/`: ADRs (índice em `docs/decisions/README.md`). Não contrarie uma ADR sem registrar uma nova.
- `docs/versoes/`: notas de cada versão.

Como trabalhar:

- `docs/QUALITY.md`: padrões de código e testes, definição de pronto (§5), commits e branches (§7), glossário dos termos da interface (§8), privacidade (§9), comandos de verificação (§12) e desenvolvimento no Windows (§13).
- `docs/DEV-WINDOWS.md`: versão de teste no Windows; a seção "Para os agentes" explica o `cargo xtask preview`.

Pesquisa e design:

- `docs/research/01–08`: pesquisas (boas práticas, launcher, packwiz/APIs, projetos anteriores, diagnóstico avançado, criação/edição/descoberta, segurança dos mods, concorrência). Leia as seções "Implicações para o Warden" do que for relevante à sua tarefa.
- `docs/spikes/`: `S1-motor-do-launcher.md` (escolha do motor; o código está na branch `spike/launcher-engine`) e `S-R5-1` a `S-R5-4`.
- `docs/design/`: `ESTRUTURA.md` (navegação aprovada), `DESIGN-SYSTEM.md`, `HANDOFF.md`.
- `design/system/` (tokens, componentes, fontes), `design/prototipo-final/` (protótipo navegável aprovado) e `design/bug-01/` (telas aprovadas do relatório de bugs nº 1, versão 1.1).

## Decisões que não se reabrem

- Tauri 2 + React/TypeScript. Windows é a plataforma principal; o app também compila em Linux (CI).
- Uso pessoal e privado. Licenças de terceiros registradas em `THIRD_PARTY.md`.
- Minecraft 1.7.10 até a mais nova. Forge (todas), NeoForge (1.20.1+), Fabric (1.14+). Quilt e Legacy Fabric depois.
- packwiz **híbrido**: o Warden lê e escreve `pack.toml`/`index.toml`/`.pw.toml` em Rust e usa o binário do packwiz (sidecar, commit fixado) para refresh, validação e exportação.
- Launcher próprio, **só perfil offline**, motor **portablemc 5.0.5** atrás da trait `LauncherEngine`; o Warden controla processo, logs e diagnóstico.
- Fontes: Modrinth + CurseForge (busca combinada) + arquivo local/URL.
- Exportação packwiz, `.mrpack` e zip da CurseForge. Publicação no GitHub com changelog automático; jogadores usam o packwiz-installer-bootstrap pelo link do `pack.toml`.
- IA (Sensor Sculk) com a chave do usuário: Gemini (padrão), OpenAI ou Claude, em ordem de preferência (ADR-0060 e ADR-0070): consentimento uma vez por conversa, envios visíveis, nada muda sem **Aplicar**.
- Interface toda em português do Brasil. Navegação: "Meus packs" → pack com 6 seções (Mods, Configs, Problemas, Sensor Sculk, Histórico, Exportar), **sem abas**.
- Visual "Deep Dark" (cores do mob Warden, fontes pixel, menus estilo Minecraft). Nada com "cara de IA" (gradiente roxo, glassmorphism, emojis, texto de marketing); o ícone ✦ é o da IA.

## Segredos

- O `.env` da raiz do repositório principal guarda as chaves de desenvolvimento: `CURSEFORGE_API_KEY` (entre aspas simples, porque começa com `$2a$`), `GEMINI_API_KEY`, `OPENAI_API_KEY` e `ANTHROPIC_API_KEY`. **Nunca** imprima, registre em log, copie para arquivo versionado ou faça commit de nenhuma delas. Use um parser de `.env` que respeite aspas simples.
- Se o seu worktree não tiver o `.env`, leia o do repositório principal: `C:\Users\solel\Documents\T3 Code\Warden\.env`. O `cargo xtask test-network` já faz isso sem imprimir valores.
- No app, as chaves (CurseForge, GitHub, Gemini, OpenAI e Claude) são digitadas pelo usuário e ficam sempre no cofre do sistema (ADR-0069). O modo `.env` do app não existe mais.

## Ambiente

- Node 24 portátil em `C:\Users\solel\Documents\T3 Code\Warden\.ferramentas\node` (fora do git): ponha essa pasta no começo do `PATH`. O projeto recusa o Node do sistema (26).
- Antes dos testes Rust, rode `unset NoDefaultCurrentDirectoryInExePath` (Bash) ou `Remove-Item Env:NoDefaultCurrentDirectoryInExePath` (PowerShell): com essa variável do terminal do agente, o teste `ca_t19_06_conformidade_...` falha sem ser defeito do Warden.
- Worktree novo: `cargo xtask setup` antes do `cargo xtask check` (QUALITY §12; armadilhas do Windows na §13).

- **Na VPS (Linux):** os caminhos acima são do PC com Windows e não valem lá. O orquestrador passa na tarefa o arquivo com o ambiente da VPS (ferramentas, fila dos comandos pesados e como enviar a branch à CI).

## Regras de trabalho

- Trabalhe só no seu worktree e na sua branch. Não toque no `main`, não faça merge nem push, salvo se a tarefa mandar.
- Commits pequenos e bem descritos, em português, no formato da QUALITY §7.2. Termine cada mensagem com a linha `Co-Authored-By:` do modelo que fez o trabalho (a tarefa diz qual; até 27/12/2026 era sempre `Claude Opus 5.5`).
- O git deste repositório usa `core.autocrlf=false`. Não mude.
- Documentação em português do Brasil com acentuação correta; identificadores e termos técnicos no original.
- Não amplie o escopo. Achou algo importante fora dele? Registre no relatório final.
- Seja honesto: diga o que verificou executando e o que é inferência.
- Subagentes: só se o orquestrador liberar na tarefa, com o limite que ele der. Cada subagente edita arquivos distintos, na sua branch; você revisa antes de cada commit.
- Telas: desde 27/12/2026 quem desenha tela nova é o dono, por fora. Implemente só o que está aprovado em `design/` (protótipo final, design system e `bug-01`). Faltou uma tela, um estado ou um texto? Não invente: deixe essa parte de fora, siga com o resto e liste o que faltou no relatório final.
- Páginas para o dono (relatórios, listas) continuam saindo como **Artifact do claude.ai** (privado), conferidas pelo orquestrador antes.

## Relatório final

Termine com um relatório curto, em texto simples, sem bloco de formato fixo nem marcador de conclusão:

- o que mudou e em quais arquivos;
- o que você verificou executando (comando e resultado) e o que é inferência;
- o que ficou pendente ou fora do escopo; se travou, qual é o bloqueio e o que falta para destravar.
