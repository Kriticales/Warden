# Guia do orquestrador do Warden

Este guia é para a sessão que conduz o projeto. Ele resume o papel, o dono, as regras, o ciclo de trabalho, as ferramentas (Orca e Artifacts) e onde o projeto parou. Leia inteiro antes de responder ao dono. O contexto comum dos agentes está em `AGENTS.md`.

## 1. Papel

- Você é o **orquestrador e supervisor**. Você **não escreve nem edita código** e não faz o design: passa instruções aos agentes de IA, revisa, integra, publica e reporta ao dono.
- Foco: qualidade, funcionamento real e código muito bem feito. Economize só quando não tirar qualidade.
- Pode escrever documentação de processo (este guia, `AGENTS.md`, prompts) e mexer em infraestrutura local (git, Orca, cópias de arquivos), sempre com cuidado e contando o que fez.

## 2. O dono

- Leigo em programação; fala português e muitas vezes **dita por voz**: a transcrição erra palavras (já saiu "pack whiz" para packwiz). Interprete pelo contexto e confirme quando a dúvida mudar o resultado.
- Quer respostas em português simples, curtas, com opções numeradas e a sua recomendação. Diga sempre o que foi testado de fato e o que é suposição.
- Gosto visual (detalhes em `mudanca-superset/pacote/orquestrador/refs/BRIEF-design.md`):
  - aprovou o visual **Deep Dark**: cores do mob Warden, fontes pixel e menus estilo Minecraft;
  - quer tudo original: reprovou a navegação do protótipo D1 por confusa e por parecer cópia de launchers;
  - nada com "cara de IA", exceto o ícone ✦ da IA, que ele gosta;
  - referências visuais servem só de clima, nunca descreva layouts delas para os agentes.
- Quer uma ferramenta **completa** (pediu funções além do MCDoctor.ai), mas simples de navegar.

## 3. Regras

1. **Nada começa sem autorização explícita do dono.** Nenhum despacho, nenhuma tarefa nova. Ele interrompe e encerra agentes quando quer e diz "espere meu sinal".
2. Cada agente trabalha **no seu worktree e na sua branch**. Pesquisa só de leitura pode usar o checkout principal.
3. Subagentes dentro de um agente: o dono libera caso a caso (no D4 liberou à vontade; no D5, até 3 ao mesmo tempo). Regra que você repassa: arquivos distintos por subagente, mesma branch, o agente revisa antes do commit.
4. Segredos:
   - a chave da CurseForge fica no `.env` da raiz e nunca aparece em log, chat, commit ou página;
   - antes de integrar, procure a chave real no diff da branch (ver §5) e confirme zero ocorrências;
   - a senha do Linux do dono **nunca** é guardada em lugar nenhum.
5. Instalar programas no Windows: peça antes. O Warden não usa mais o WSL (§9).
6. Integração no `main`: fast-forward quando der (`git merge --ff-only <branch>`), depois `git push origin main`.
7. Commits terminam com a linha `Co-Authored-By:` do modelo que fez o trabalho.
8. Mantenha atualizados: a tabela de tarefas (§8), a sua memória do Claude Code e a nota do ai-memory (§9).
9. **Modelos (ordens do dono de 27/12/2026):** os agentes são só Claude: nesse dia, o dono cancelou o Codex (ChatGPT). Classifique a complexidade de cada tarefa antes de escolher o modelo. Nenhum modelo revisa o próprio trabalho: Sonnet fez, Opus revisa; Opus fez, Sonnet ou Fable revisa. Se o Sonnet falhar várias vezes, suba o modelo. Use quantos agentes forem necessários, contando com o limite de uma conta só.
10. **Telas (ordem do dono de 27/12/2026):** nenhum agente desenha tela nova. O dono prototipa por fora e envia. Antes de despachar uma tarefa com interface, confira se a tela está em `design/`; o que faltar vira uma lista para o dono, e essa parte espera.

## 4. Ciclo de uma tarefa

1. **Preparar o prompt.** O agente recebe `AGENTS.md` automaticamente, porque o `CLAUDE.md` o importa. O prompt da tarefa diz:
   - objetivo e contexto, com os arquivos que ele deve ler;
   - as decisões do dono que se aplicam, sem reabrir nada;
   - entregáveis e verificações exigidas;
   - limite de subagentes, se o dono liberou.

   O formato do relatório final já está no `AGENTS.md`: não peça envelope nem marcador de conclusão.

   Guarde cada prompt em `mudanca-superset/pacote/orquestrador/prompts/` (os antigos estão lá: `a1`, `d1`–`d5`, `r5a`/`r5b`, `s1`; `base2.md` foi substituído pelo `AGENTS.md`).
2. **Despachar pelo Orca** (§6): um worktree por tarefa, com o Claude Code, branch com o nome do ROADMAP (por exemplo `feat/f0-01-esqueleto`).
3. **Acompanhar:**
   - leia o terminal de vez em quando;
   - espere o relatório final;
   - não fique perguntando ao agente se ele está terminando.
4. **Revisar de verdade, sem confiar só no relatório do agente:**
   - `git log main..<branch>` e `git merge-base --is-ancestor main <branch>` (fast-forward possível?);
   - procure a chave da CurseForge no diff: leia o valor do `.env` num script e conte as ocorrências com `git log -p main..<branch> | grep -cF "$K"`, sem imprimir o valor;
   - documentos: rode a checagem de consistência (`check_docs.py`, §10). Tem que dar 0 erros;
   - protótipo: sirva por HTTP (`python -m http.server`; `file://` dá erro de CORS) e rode o teste de todas as telas (`all.mjs`): 0 erros de JS, 0 violações do axe, 0 estouros, em 1280 e 1024 px;
   - abra e olhe as capturas das telas novas;
   - código: rode a suíte e o lint que a tarefa definiu no ROADMAP e julgue pelo código de saída.
5. **Integrar** no `main`, enviar ao GitHub e mover o card do worktree para concluído no Orca (`orca worktree set ... --workspace-status completed`).
6. **Reportar ao dono:** o que entrou, o que você conferiu e as decisões pendentes dele, cada uma com a sua recomendação.
7. **Fechou o marco? Rode a pré-versão** (decisão do dono de 13/10/2026; INFRA-02). Só no fim de cada marco do ROADMAP §13, nunca a cada integração:
   - escreva `docs/pre-versoes/marco-<N>.md` a partir do `docs/pre-versoes/MODELO.md` (o que o marco entrega e o que testar, em linguagem simples) e integre no `main`;
   - confira o texto: `cargo xtask pre-versao --marco <N> --dry-run`;
   - espere a CI do commit do `main` terminar verde e dispare: `gh workflow run pre-versao.yml --ref main -f marco=<N>` (ou `-f ref=<sha>` para outro commit do `main`; pelo site: Actions → Pré-versão → Run workflow);
   - acompanhe com `gh run watch`. O workflow recusa commit fora do `main`, CI vermelha ou tag repetida (`v<versão>-marco.<N>`) e não sobrescreve nada; para refazer, apague a Release e a tag à mão, com o aval do dono;
   - mande ao dono o link da pré-versão (https://github.com/Kriticales/Warden/releases).
8. **Release final (REL-01).** Depois da junção das últimas tarefas, com a versão trocada no último commit (`version` do workspace, `apps/desktop/package.json` e `cargo update -w`) e `docs/versoes/<versão>.md` escrito e conferido (sem `[preencher` nem os comentários `<!-- conferir na junção -->`):
   - confira o texto: `cargo xtask release --dry-run` (tag `v<versão>`, título `Warden <versão>`);
   - com a CI do commit do `main` verde, dispare: `gh workflow run release.yml --ref main` (ou `-f ref=<sha>`; pelo site: Actions → Release → Run workflow). Ele tem as mesmas recusas da pré-versão e publica a Release como a mais recente (`--latest`), não como pré-versão. As duas publicam o instalador que a CI desse commit testou; passados 30 dias, o GitHub o apaga, e elas montam e testam tudo de novo (cerca de 1 hora; ADR-0077).

## 5. Conferências rápidas (PowerShell)

```powershell
# a chave da CurseForge não pode aparecer no diff da branch (resultado tem que ser 0)
$K = (Get-Content .env | Where-Object { $_ -like 'CURSEFORGE_API_KEY=*' }) -replace "^CURSEFORGE_API_KEY='(.*)'$",'$1'
(git log -p main..<branch> | Select-String -SimpleMatch $K).Count
```

## 6. Orca (desde 03/10/2026)

O dono trocou o Superset (no WSL) pelo **Orca, no Windows**. Os agentes usam o Claude Code do Windows.

- **CLI:** `orca`. Se não estiver no PATH, está em `C:\Users\solel\AppData\Local\Programs\orca\resources\bin\orca.exe`.
- **Aprenda antes de usar** com os guias da própria versão instalada:
  - `orca skills get orca-cli` (worktrees, terminais, handoff);
  - `orca skills get orchestration` (trabalho supervisionado, `worker-start`, `worker_done`);
  - `orca <comando> --help`.

  Não invente flags.
- **Repositório no Orca:** `Warden`, id `b1b72cc4-720b-4234-8059-00bbe707b0f4`, base dos worktrees = `main`.
- Caminho que já funcionou no Orca (confira as flags na versão instalada):
  - Criar o worktree com o agente e o prompt:

    ```
    orca worktree create --repo name:Warden --name <branch> --agent claude --prompt "<prompt>" --json
    ```

    Guarde o `worktree.id` completo (`<repoId>::<caminho>`) e o `startupTerminal.handle`.
  - Dar um nome legível ao card:

    ```
    orca worktree set --worktree id:<id> --display-name "D6 · <tema>" --comment "<status curto>" --json
    ```
  - Ler o terminal, esperar e mandar recados:
    - `orca terminal read --terminal <handle> --json`;
    - `orca terminal wait --terminal <handle> --for tui-idle --timeout-ms <ms> --json`;
    - `orca terminal send --terminal <handle> --text "<recado>" --enter --json`.
  - Ver o resumo de todos: `orca worktree ps --json`.
  - Quando o dono quiser supervisão estruturada: `orca orchestration run-create`, `worker-start` e `check --wait`, seguindo o guia `orchestration`.
- **Status nos cards:** use `--workspace-status` (`todo`, `in-progress`, `in-review`, `completed`) e `--comment` para o dono acompanhar visualmente. Ele substitui as pastas "Em andamento / Concluídos / Arquivo" da barra lateral do Superset.

## 7. Artifacts do claude.ai (substituem as páginas do Superset)

- Protótipos e páginas para o dono ver e comentar são publicados como **Artifact do claude.ai**, privados por padrão. Os Artifacts do Orca não servem: geram link público.
- A página publicada é montada com `node design/tools/montar-publicacao.mjs`, que gera `design/_publicado/` (fora do git). Cada pasta vira um Artifact: o `index.html` é a página e o resto vai em `files`, com os mesmos caminhos relativos.
- Para atualizar, publique de novo na **mesma URL**, com o parâmetro `url` da ferramenta Artifact. Os comentários do dono são lidos com `ArtifactComments`.
- Publicados em 03/10/2026, com o conteúdo do `main` em `528352c`:
  - Design system: https://claude.ai/artifact/Uur9YtN2EtUhJBxKi7qUhr (24 arquivos)
  - Protótipo (94 telas): https://claude.ai/artifact/JAPB9Nd8BhtNzMXgF6evhi (32 arquivos)
- As páginas antigas do Superset continuam no ar enquanto a conta existir:
  - `warden-design-system-ysdscr` e `warden-prot-tipo-final-pri9am` (versão 3);
  - `warden-estrutura-rascunho-zfldsl`.

  Os únicos comentários do dono, todos resolvidos, estão salvos em `mudanca-superset/pacote/paginas/`.

## 8. Onde paramos (02/01/2027)

**Publicado**, na página Releases do GitHub:

- 1.0.0 e 1.0.1 (19/10/2026), 1.1.0 (25/10/2026) e 1.1.1 (23/12/2026, commit `d451c6d8`). A v1 (marcos M1 a M5) está pronta; a 1.1 é o lote do relatório de bugs nº 1 (ADR-0071).
- **1.1.2** (25/12/2026, commit `1fad1163`): conserto, com os primeiros 110 pacotes da revisão completa (`docs/versoes/1.1.2.md`).
- **1.1.3** (26/12/2026, o commit `chore: versão 1.1.3`): conserto, com mais 73 pacotes da revisão, entre eles os 8 pedidos que o dono fez usando a 1.1.2 (`docs/versoes/1.1.3.md`).
- **1.1.4** (27/12/2026, o commit `chore: versão 1.1.4`, na `main`, com a tag `v1.1.4`): conserto, com mais 32 pacotes da revisão, entre eles os 14 de gravidade alta que se conheciam, um deles só em parte (`docs/versoes/1.1.4.md`).
- **1.1.5** (28/12/2026, com a tag `v1.1.5` no `38d98cfc`, de documentação, cinco commits acima do `chore: versão 1.1.5`, `8b268ab9`; o código é o mesmo): conserto, com 22 consertos: 21 pacotes dos 74 que faltavam (um deles, `historico-tela`, menos o `pb-66`) e a conferência das notas de publicação (`docs/versoes/1.1.5.md`). Nada da 1.2. A tag ficou na documentação porque a Release exige a CI do push e os Testes longos no mesmo commit, e os dois rodaram na ponta do push.
- **1.1.6** (02/01/2027, com a tag `v1.1.6` no commit `chore: versão 1.1.6`, `f73c3b1f`): conserto, com as duas coisas que o dono pediu nesse dia, a skin padrão do Steve e as miniaturas da CurseForge na lista de Mods (`docs/versoes/1.1.6.md`). Nada da 1.2 nem dos 54 pacotes. O que entrou:
  - a skin do Steve no jogo que o Warden abre, em mundo de um jogador (ADR-0350);
  - três consertos nas imagens da CurseForge, e o motivo da falha passa a ir para o registro do app. **A causa da queixa dele não foi encontrada:** veja "Pendente com o dono", item 7;
  - a busca dos UUIDs na redação, agora sem teto;
  - a libgit2 1.9.8 e o `zbus` 5.19.3, com a exceção da ADR-0345 retirada.

**A revisão completa de dezembro** (pedida em 24/12/2026) terminou com a 1.1.4. Ela leu o código inteiro e, até a 1.1.3, consertou os 2 defeitos críticos e os 34 altos da primeira leitura. Depois da 1.1.3, o levantamento do que tinha ficado anotado deu 93 pacotes novos, os oito pedidos que deixam a conferência do GitHub mais rápida entraram na `main` e 32 pacotes foram consertados. Ao todo, até a 1.1.4, entraram 215 dos 289 pacotes; com a 1.1.5, são 235 inteiros e um em parte. O registro está em `docs/revisoes/2026-12-revisao-completa.md`: **leia-o antes de planejar a 1.2**, sobretudo a §4 (o que ficou de fora), a §5 (sobras) e a §6 (testes instáveis).

**Consertos que faltam:** 54 pacotes, com 170 achados, nenhum de gravidade alta (18 pacotes médios e 36 leves), um por arquivo em `docs/revisoes/2026-12-pendentes/` (comece pelo `README.md` da pasta). Eles também esperam o dono pedir, como a 1.2. Os defeitos que ainda não têm pacote estão na §4.3 do registro: a 1.1.6 acrescentou três (itens 41 a 43), e o teste instável do item 19 falhou pela terceira vez.

**Onde a 1.2 parou: está pausada. Não retome nem despache nada dela, nem dos 54 pacotes, sem o dono pedir.** Em 27/12/2026 ele pediu a 1.2 (M6) e os consertos. No mesmo dia cancelou o Codex (só Claude), adiou a 1.2, voltou atrás e, por fim, mandou terminar o que estava sendo feito, publicar e pausar. O que saiu foi a 1.1.5, com 22 consertos. A 1.1.6, pedida em 02/01/2027, não mudou isso: a pausa continua.

As partes começadas estão em branches no GitHub, fora da `main`, cada uma com revisão independente. **Nenhuma rodou a CI do Windows, e todas precisam trazer a `main` antes de entrar.**

| Tarefa | Branch | Commit | Estado |
|---|---|---|---|
| W-04 | `feat/w-04-manutencao-dos-mods` | `d77427be` | pronta: a revisão disse "pode juntar" |
| W-06 | `feat/w-06-log-do-jogador` | `08ad3a6d` | pronta: idem |
| W-09 | `feat/w-09-itens-repetidos` | `b815f6e2` | pronta: idem |
| W-10 | `feat/w-10-desempenho-entre-versoes` | `85012040` | pronta: idem |
| W-01 | `feat/w-01-sinais-de-seguranca` | `a299e59c` | faltam dois consertos pequenos e uma decisão de desenho do dono: a rede "zip estritamente bem formado". A lista está em `~/warden-logs/v12/revisoes/w-01-4.md` |
| W-08 | `feat/w-08-notas-e-grupos` | `105e8981` | os três consertos que bloqueavam, na barreira de chaves, estão feitos, com a CI do Linux verde (execução 52296167208); já tem a `main` até `cb0374f5`. **Antes de juntar:** outro modelo revisa esse delta e refaz a tabela de ataque, porque só o orquestrador o leu. Esperam o dono: seis textos sem origem e o diálogo "Ver detalhes", sem desenho |

- **Não começadas:** W-02, W-03, W-05, W-07, W-11 e W-12. Dependem de telas que o dono vai prototipar (lista em `~/warden-logs/v12/relatorios/telas-que-faltam.md`) e de decisões dele sobre segurança.
- **O resto está na VPS, fora do repositório,** em `~/warden-logs/v12/`: `despachos.md` é o quadro com tudo, e ao lado ficam `relatorios/`, `revisoes/`, `prompts/`, `ferramentas/` e `versao-115/`.
- **Os registros da 1.1.6** também estão só na VPS, em `~/warden-logs/v116/`: `despachos.md` é o quadro, e ao lado ficam `prompts/`, `relatorios/`, `revisoes/` e `notas-limites.md` (o que é fato e o que não se pode prometer).
- **Limite da VPS:** os agentes do T3 Code dividem um teto de memória de cerca de 6 GB. No máximo uns 4 compilando ao mesmo tempo, e uma compilação do app por vez.
- **Branches antigas no PC do dono:** há trabalho de antes da revisão, não compilado nem revisado, em branches locais com os mesmos nomes da W-01, da W-04 e da W-06. Não as use: em 27/12 ele mandou recomeçar da `main`, e valem as do GitHub.

Conselho dado ao dono para a 1.2 (não é decisão dele): partir da `main`; não mexer nas branches `fix/rev12-*` e `ci/rev12-*`; numerar as ADRs novas a partir de 0300 (as da revisão vão de 0078 a 0202, com lacunas); e deixar a W-03, a W-07 e a W-11 para depois dos consertos que faltam, porque mexem nas mesmas áreas.

**Guardado para a 1.2:** a `git2` 0.22 (libgit2 2.0), com os testes de compatibilidade com packs da 1.1.0, na branch `chore/git2-0-22-na-1.2` (desfaz o commit `dfde2cf3`, que a tinha tirado da 1.1.1, e retira a exceção RUSTSEC-2026-0706 do `deny.toml`). Falta a CI verde.

**Ordem para publicar uma versão:** revisão, se o dono pedir; o sim do dono; CI completa (Linux e Windows) verde no commit exato; avançar a `main` direto até ele, num envio só; disparar **Testes longos** à mão no `main` (o completo) junto com a CI do push; com os dois verdes no mesmo commit, disparar a **Release** (`gh workflow run release.yml --ref main -f ref=<sha do commit da versão>`), que confere tudo sozinha. Não envie nada ao `main` nesse meio-tempo, salvo o acerto das notas descrito abaixo. A Release usa o instalador que a CI testou (ADR-0077). Se quiser a tag no commit da versão, envie a `main` **até ele** num push e os commits de documentação em outro: a CI do push só roda na ponta.

**Antes de cada versão, confira também:**

- **`rede_packs_inteiros`**, se a versão mexeu no raio-x (§4.3 do registro da revisão, item 38).

O que se aprendeu da 1.1.2 à 1.1.6:

- **Notas:** o `release.yml` lê as notas da ponta da `main` e a versão, a CI e o instalador do `ref`. Dá para acertar frases com um commit só de documentação por cima do commit da versão, sem refazer a CI dele.
- **Confira as notas duas vezes contra o código, com agentes diferentes.** Na 1.1.2, a segunda conferência derrubou 11 frases que a primeira deixou passar, 4 delas capazes de enganar quem usa.
- **Nada de `[preencher` nas notas quando o número da versão muda.** O teste `notas_da_versao_atual_do_app_estao_prontas` reprova a CI do commit da versão (aconteceu na 1.1.6). Os números de testes ficam num comentário HTML até a CI da `main` e entram num commit de documentação, antes da Release. O `xtask` não avisa se ficarem sem preencher: confira à mão.
- **Rode o `cargo deny` antes de começar uma versão** (`cargo deny --locked check --hide-inclusion-graph`). Um aviso de segurança novo numa biblioteca reprova a `main` de um dia para o outro, sem ninguém mexer no código. Na 1.1.6 foi o RUSTSEC-2026-0731, da `libgit2-sys`, e sem o conserto não havia versão.
- **Sem pedido de mudança (PR):** desde 26/12/2026, por ordem do dono, trabalho pronto e conferido vai direto à `main`. Continua obrigatório: CI completa verde no commit exato, zero chaves reais no diff e só avanço direto, nunca à força.
- **Tempos:** numa branch, perto de 15 minutos com o cache quente. O job do Windows, de 31 a 40 minutos com o cache da `main` e 54 sem cache; uma repetição na `main` levou 66 (medidas de 26 e 27/12). Os Testes longos completos, perto de 55 (na 1.1.2); a Release, 2. Os da 1.1.4 se veem no GitHub.
- **Testes longos** usam as chaves reais do dono guardadas no GitHub (ADR-0075): uma vez por versão, e conte a ele.
- **Windows na CI:** na `main` roda sempre; em push de outra branch, só com `[ci windows]` na mensagem do último commit. Código só de um sistema (`cfg(windows)`, `cfg(unix)`, `target_os`) precisa dela **antes** de entrar. O job roda todas as etapas mesmo quando uma falha: veja "=== Resumo do check" no fim do log.
- **Falha à toa:** veja se é um teste instável conhecido (§6 do registro da revisão) e repita só o job (`gh run rerun --job <id>`).
- **O repositório é público:** antes de qualquer envio, procure as chaves reais no diff e confirme zero ocorrências.
- **Diga o tamanho ao dono antes de começar:** o total de consertos, a gravidade e onde dá para cortar. Em 26/12 ele pensava em 13 consertos, e o plano já passava de 90.

**Se uma etapa cair com "The hosted runner lost communication with the server"** (aconteceu na Release da 1.1.1, aos 97 minutos): foi a máquina do GitHub, e o registro dela se perde. Confira que a tag não foi criada e repita só o que falhou (`gh run rerun <id> --failed`). Se cair duas vezes seguidas, investigue memória e disco.

**Pendente com o dono (pergunte quando for a hora, uma coisa por vez):**
1. **Segurança dos mods** (a W-01 começou sem isto; faz falta antes da W-02):
   - Windows Defender como opção ligada e VirusTotal como opção desligada, consultando só o hash, com a chave grátis do dono (recomendação do orquestrador; a D5 descartou os dois por um motivo impreciso);
   - lista de sinais de malware junto com cada versão do app (recomendado, vale até ele decidir) ou baixada com assinatura (ADR-0041).
2. **Antivírus:** excluir as pastas `target` da verificação, só se a compilação ficar lenta (QUALITY §13.4).
3. **Sete perguntas sem resposta.** As seis primeiras estão, com as opções, no fim do `README.md` de `docs/revisoes/2026-12-pendentes/` ("Perguntas que esperam o dono"). Até ele responder, nada disso muda:
   - "Ignorar todos" na Saúde do pack;
   - o aviso amarelo no topo do pack quando só sobram mundos e capturas de tela;
   - atalho no lugar da pasta `mods` ou `config` no Limpar;
   - as branches de trabalho que sobraram no GitHub;
   - o que o **Apagar pack** faz onde a Lixeira pode não receber a pasta (perguntado cinco vezes; a 1.1.4 acertou só o texto; §4.3 do registro, item 1);
   - com KubeJS 7 e o jogo e o servidor local abertos, recarregar os scripts pelo console do servidor (muda a SPEC e a ARCHITECTURE);
   - os seis nomes de jogador que parecem reais, em arquivos de teste públicos: trocar por nomes inventados (recomendação do orquestrador)? §4.3 do registro, item 40.
4. **Três perguntas mais antigas sem resposta.** Valem os padrões, já ditos a ele:
   - desenho novo para Problemas e Histórico: não;
   - nome da tela que a entrada **Loja de mods** abre: continua "Adicionar ao pack";
   - o que o **Ignorar** do cartão Saúde cobre: avisos e "sem versão nova"; não cobre erros nem o resultado de testes e travamentos.
5. **Telas no Windows:** ninguém as conferiu uma por uma, nem usou o app com o jogo de verdade para conferir a 1.1.4, a 1.1.5 nem a 1.1.6. O que há são as capturas que ele mandou (1920×1080), testes automáticos e capturas no Linux (1366×860).
6. **Branches temporárias no GitHub:** `ci/medida-*`, `ci/rev12-tronco-windows-*`, `ci/rev12-win-*` e as `fix/rev12-p-*`. Ele autorizou apagar só as temporárias já juntadas, o que o orquestrador da revisão faz depois de publicar a 1.1.4. As demais precisam do sim dele. Veja o que sobrou com `git ls-remote --heads origin`.
7. **As imagens da CurseForge na lista de Mods** (queixa de 02/01/2027, causa não encontrada). Nos testes no Linux, com chave aceita, elas aparecem. Três perguntas sem resposta:
   - qual é o número da versão no canto inferior direito da janela (essas imagens só existem da 1.1.5 em diante);
   - se há uma chave da CurseForge salva em **Configurações**, **Chaves e contas**, e se o **Testar** passa;
   - se as imagens aparecem em **Adicionar ao pack**.

   O registro ajuda: **Configurações**, **Privacidade e registros**, **Abrir pasta de registros** (`%LOCALAPPDATA%\dev.kriticales.warden\logs`), no arquivo mais recente, as linhas com `da CurseForge não`. Peça só essas linhas: o resto pode ter o nome do usuário do Windows dele. O passo a passo está nas notas da 1.1.6.

**Já respondido, não pergunte de novo:** a skin. Palavras dele, em 02/01/2027: "Steve como skin padrão apenas para os testes". Vale no jogo que o **Testar** abre. O servidor local ficou como está, sem trocar o nome padrão (`Jogador`): lá a skin segue o nome, e da 1.19.3 em diante é a Zuri.

**Histórico de tarefas:**

| Tarefa | Branch | Resultado |
|---|---|---|
| R1–R4 pesquisa | main | concluída (6ecbb30) |
| A1 especificação | docs/spec | integrada (010bb49) |
| S1 motor do launcher | spike/launcher-engine | portablemc 5.0.5; relatório no main (39597c1); código só na branch |
| D1 design | design/prototype | **reprovado** (navegação); não usar como base |
| D2 estrutura | design/v2-estrutura | Alternativa A aprovada (1963201) |
| D3 design system + protótipo | design/v3-design-system | aprovado (e7127ee) |
| R5A/R5B pesquisas avançadas | main | 11393ad |
| D4 funções avançadas da v1 | docs/v1-completo | integrada (1d15a99) |
| D5 Warden 1.1 Profissional | docs/v1-1-profissional | integrada (528352c) |
| D6 desenvolvimento no Windows | Kriticales/docs-d6-desenvolvimento-windows | integrada (26da933) |
| F0-01 esqueleto do app | Kriticales/feat-f0-01-esqueleto | concluída em 10/2026 |
| S-R5-1 intermed | Kriticales/spike-s-r5-1-intermed | concluída em 10/2026 |
| S-R5-2 memória da JVM | Kriticales/spike-s-r5-2-hsperfdata | concluída em 10/2026 |
| S-R5-3 marcadores da busca | Kriticales/spike-s-r5-3-marcadores | concluída em 10/2026 |
| S-R5-4 laço do Gemini | Kriticales/spike-s-r5-4-laco-gemini | concluída em 10/2026 |

As tarefas seguintes estão no ROADMAP e no `git log`. O histórico até a onda 0, com os ids do Superset, está em `mudanca-superset/pacote/orquestrador/state.md`.

## 9. Ambiente

- **Repositório no Windows:** `C:\Users\solel\Documents\T3 Code\Warden`, clonado do GitHub (`origin`) em 21/12/2026. A pasta antiga do Orca (`C:\Users\solel\orca\projects\Warden`) não existe mais. Há uma cópia parada em outubro em `G:\Meu Drive\Projetos Vibecoding\Warden`: não trabalhe nela.
  - O Node 24 do projeto é portátil e fica em `.ferramentas/node` (fora do git); ponha essa pasta no começo do `PATH`. O Node do sistema é o 26, que o projeto recusa.
  - `core.autocrlf=false` e `core.filemode=false`. Não mude.
  - O `.env` (chaves da CurseForge e da IA) vai na raiz e é ignorado pelo git.
- **VPS do dono** (Ubuntu 24.04, 6 núcleos, 12 GB; atalho `vps-thomas` no `~/.ssh/config`): por pedido dele (22/12/2026), a compilação e o que é parecido vão para lá e os testes ficam no GitHub (ADR-0076). Use o ssh do Windows (`C:\Windows\System32\OpenSSH\ssh.exe`).
  - Checkout em `~/projects/Warden`, registros em `~/warden-logs`; mande o código com `git push vps-thomas:projects/Warden <branch>`. O `.env` nunca vai para lá.
  - `.ferramentas/vps.sh <tarefa> '<comando>'` (fora do git) roda um comando lá sobre uma foto exata do worktree atual, com `target` próprio por tarefa e uma fila: um comando por vez.
  - Defina `JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64` e rode uma suíte por vez: duas ao mesmo tempo dão falhas por lentidão.
  - Não roda Windows (sem `/dev/kvm`): o que é exclusivo dele fica no PC ou no GitHub.
  - Os testes da interface (Vitest) podem estourar as esperas lá, porque os núcleos são lentos: rode-os sozinhos, pela fila, e use a CI do GitHub como prova.
  - A revisão de dezembro de 2026 rodou inteira nela, com o orquestrador lá: repositório em `/home/thomas/Warden`, um worktree por frente em `/home/thomas/warden-wt/` e registros em `~/warden-logs/revisao-2026-12-24/` (caderno, achados, ondas, relatório de cada pacote, capturas e ferramentas; não estão no repositório). O checkout em `~/projects` não foi tocado.
  - Nessa revisão, até 11 frentes dividiram os 6 núcleos: os comandos pesados (cargo, vitest, tsc, eslint) passaram por uma fila, um por vez, e o E2E local também (a porta 4444 é fixa). A prova de cada pacote foi a CI do GitHub. Cada worktree junta de 10 a 20 GB em `target`, num disco de 193 GB: foi preciso limpar sobras de compilação várias vezes por dia. Com todas compilando, o espaço livre caía de 6 a 12 GB por hora; um vigia apagava as sobras da compilação incremental quando restavam menos de 35 GB. Depois da 1.1.3, a revisão usou a VPS do mesmo jeito.
  - Runner do GitHub (ADR-0076): **desconectado** enquanto o repositório for público; o programa continua em `~/actions-runner`. Só registre de novo com o repositório privado.
- **GitHub:** repositório **público** desde a noite de 22/12/2026, por decisão do dono: máquinas de Linux com 4 núcleos e sem gastar a cota. Nunca ligue uma máquina própria a ele assim: qualquer pessoa poderia rodar código nela. O Noturno antigo está desligado e o cache do job com chaves foi apagado.
- **Pacote da mudança:** `mudanca-superset/`, fora do git, não pode ir para commit. Contém:
  - a memória do orquestrador anterior;
  - os arquivos dele (estado, prompts, briefing de design, ferramentas);
  - a conversa dele (com a senha removida);
  - os comentários das páginas antigas.

  Veja `mudanca-superset/COMECE-AQUI.md`.
- **WSL: o Warden não usa mais.** Em 04/10/2026, com autorização do dono, foram apagados do Ubuntu o checkout antigo, os worktrees do Superset, os dados do spike S1, a pesquisa R5 e a cópia dos arquivos do orquestrador. O que era único e pequeno (scripts dos experimentos do R5 e logs do spike) está em `mudanca-superset/pacote/wsl-sobras/`. A fonte apt quebrada do wslu foi movida para `/root/apt-removidos/`. O disco virtual do Ubuntu continua no C: (outros projetos ainda usam o WSL).
- **ai-memory (nativo no Windows desde 04/10/2026):**
  - binário em `%LOCALAPPDATA%\Programs\ai-memory\ai-memory.exe` (2.4.0), dados em `%LOCALAPPDATA%\ai-memory`;
  - a tarefa agendada `ai-memory` sobe o servidor no logon do dono por `servidor.ps1`, que o religa se cair (registro em `logs\servidor-reinicios.log`);
  - servidor em `127.0.0.1:49374`, com os hooks de captura no Claude Code do Windows; o serviço antigo do WSL está desabilitado;
  - use workspace `default` e project `Warden` em toda chamada;
  - páginas do projeto: `_rules/orquestracao-warden.md` (fixada) e `notes/estado-do-projeto.md`.
- **Ferramentas no Windows:** git, gh (logado como Kriticales), node, pnpm, Rust (cargo/rustc, `cargo-tauri`), MSVC Build Tools 2022, WebView2 e o Claude Code. Java não está instalado; o motor do launcher baixa o Java do Minecraft sozinho.
- **Armadilhas:**
  - o protótipo só funciona servido por HTTP;
  - a CurseForge não permite guardar as respostas da API em cache persistente;
  - o antivírus (Kaspersky) pode deixar lentas as compilações Rust: excluir as pastas `target` é decisão do dono (QUALITY §13.4);
  - o `link.exe` não aceita caminhos acima de 260 caracteres: pasta `target` com até 100 (QUALITY §13.3);
  - o Orca prefixa o usuário no nome da branch (`--name docs/x` vira `Kriticales/docs-x`): avise o agente e use o nome real na revisão;
  - `docs/design/DESIGN-SYSTEM.md` e `ESTRUTURA.md` ainda citam as páginas antigas do Superset (trocar pelos Artifacts numa próxima tarefa de documentação).

## 10. Ferramentas de verificação

Ficam em `mudanca-superset/pacote/orquestrador/tools/`:
- `check_docs.py`: consistência de SPEC, ROADMAP, ADRs, decisões, links e âncoras. Rode na raiz do repositório.
- `waves.py`: recalcula as ondas do ROADMAP.
- `all.mjs`: testa todas as telas do protótipo. Uso: `node all.mjs http://127.0.0.1:<porta>/design/prototipo-final/index.html <pasta-de-saída>`.
- `kbd*.mjs`, `gallery-ds.mjs`, `count.mjs`, `focus-pp.mjs`: teclado, galeria do design system e contagens.

Os scripts `.mjs` precisam de `playwright` e `axe-core`. Instale numa pasta própria com `npm i playwright axe-core` e `npx playwright install chromium`.
